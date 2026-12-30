// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Controlled profile exchange and the logical climate export.
//! Exact documents and independent receiver authority cross one JSON boundary.

mod climate;
mod contract;
pub mod document;
mod exchange;
mod logical;
mod operation;
mod records;
#[cfg(test)]
mod tests;

use document::Refusal;
use isotrip_format::{Alias, Code, Directions, Registry, Tables};

/// Operations implemented by this exchange. Join them with the physical
/// operations before discovery or execution.
#[must_use]
pub fn registry() -> Registry {
    use isotrip_format::Algorithm::{ClosedRecord, WriteRecord};
    Registry::new([ClosedRecord, WriteRecord])
}

/// Physical permissions of a semantic exchange. Only the receiving host sets them.
pub struct Receiver<'a> {
    /// Locally installed algorithms.
    pub tables: &'a dyn Tables,
    /// Capabilities authorized for this invocation.
    pub registry: &'a Registry,
    /// Resource ceilings for each physical and logical operation.
    pub limits: Amounts,
    /// Independent ceilings on the containing documents and intermediate dataset.
    pub documents: DocumentLimits,
    /// Selected readers for local storage aliases. A reversible exchange also
    /// requires the corresponding writer under the current registry.
    pub storage: &'a [(Alias, isotrip_format::Plan)],
}

impl std::fmt::Debug for Receiver<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Receiver")
            .field("registry", self.registry)
            .field("limits", &self.limits)
            .field("documents", &self.documents)
            .field("storage", &self.storage)
            .finish_non_exhaustive()
    }
}

impl Receiver<'_> {
    fn intermediary(&self) -> Result<isotrip_rdf::Binding> {
        let expected = isotrip_rdf::internal(isotrip_format::DatasetUse::Exchange);
        let syntax = isotrip_rdf::bindings(self.registry, self.storage, self.limits)?
            .into_iter()
            .find(|b| b.alias() == expected.alias())
            .ok_or(Code::Bind)?;
        syntax.plan(isotrip_format::Direction::Write)?;
        Ok(syntax)
    }

    fn directions(&self, alias: &Alias) -> Result<Directions> {
        let mut found = self.storage.iter().filter(|(key, _)| key == alias);
        if let Some((_, reader)) = found.next() {
            if found.next().is_some() {
                return Err(Error::Bind);
            }
            reader.require(isotrip_format::Direction::Read)?;
            reader.check_alias(alias)?;
            return Ok(Directions::compile(self.registry, reader.definition())?);
        }
        Ok(Directions::compile(
            self.registry,
            self.registry
                .carriers()
                .find(|(a, _)| *a == alias)
                .map(|(_, spec)| spec.clone())
                .ok_or(Error::Bind)?,
        )?)
    }
}

use isotrip_core::{Cancellation, Interrupt, Limits};
use isotrip_model::{ComparisonError, ComparisonLimits};
use isotrip_profile::{Amounts, Digest, Pin, Profile, Projection, Quantity, Source};
use isotrip_rdf::RdfLimits;
use purrdf_lex::allocation::{Memory, Resident};
use purrdf_lex::json::{self, Limits as ReaderLimits, Object, Value};
use thin_rust_hex as hex;
use thin_rust_sha2::Sha256;

/// Ceilings for the command, contract, residual witness and ledgers.
/// Profile declarations and logical source rows use the separate physical account.
#[derive(Debug, Clone, Copy)]
pub struct DocumentLimits {
    /// Command and successful reply bytes, each counted separately.
    pub bytes: usize,
    /// Maximum nesting in each input document.
    pub depth: usize,
    /// Maximum values in each input document and successful reply.
    pub values: u64,
    /// Intermediate dataset reads, writes and comparisons. Input covers supplied
    /// verification evidence. The writer reopens its own output under the output allowance.
    pub rdf: RdfLimits,
}

impl DocumentLimits {
    /// Portable receiver preset. Adjust individual ceilings before execution.
    #[must_use]
    pub fn portable() -> Self {
        let document = Amounts::EXCHANGE_DOCUMENT;
        let limits = Amounts::PORTABLE;
        let model = Limits {
            items: limits[Quantity::Values],
            bytes: document.bytes,
        };
        Self {
            bytes: document.bytes,
            depth: limits[Quantity::Depth],
            values: document.items as u64,
            rdf: RdfLimits {
                input: usize::MAX,
                output: usize::MAX,
                parser_memory: limits[Quantity::Scratch],
                parser_work: limits[Quantity::Work] as u64,
                model,
                comparison: ComparisonLimits {
                    input: model,
                    label_bytes: document.bytes as u64,
                    credit: limits[Quantity::Work] as u64,
                },
            },
        }
    }
}

impl Receiver<'_> {
    fn budget(&self) -> DocumentLimits {
        let mut documents = self.documents;
        documents.depth = documents.depth.min(self.limits[Quantity::Depth]);
        documents.values = documents.values.min(self.limits[Quantity::Values] as u64);
        let rdf = &mut documents.rdf;
        let file = self.limits[Quantity::Product];
        let scratch = self.limits[Quantity::Scratch];
        let work = self.limits[Quantity::Work] as u64;
        rdf.input = rdf.input.min(file);
        rdf.output = rdf.output.min(file);
        rdf.parser_memory = rdf.parser_memory.min(scratch);
        rdf.parser_work = rdf.parser_work.min(work);
        rdf.comparison.credit = rdf.comparison.credit.min(work);
        rdf.comparison.label_bytes = rdf.comparison.label_bytes.min(scratch as u64);
        for model in [&mut rdf.model, &mut rdf.comparison.input] {
            model.items = model.items.min(self.limits[Quantity::Values]);
            model.bytes = model.bytes.min(scratch);
        }
        documents
    }
}

#[derive(Debug)]
enum Error {
    Schema,

    Bind,

    Evidence,

    Limit,

    Interrupted(Interrupt),

    Profile(Box<isotrip_profile::Error>),

    Columnar(Code),

    Excluded(Box<Pin>),

    Comparison(ComparisonError),

    Rdf(isotrip_rdf::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema => f.write_str("E_SCHEMA"),
            Self::Bind => f.write_str("E_BIND"),
            Self::Evidence => f.write_str("E_EVIDENCE"),
            Self::Limit => f.write_str("E_LIMIT"),
            Self::Interrupted(e) => std::fmt::Display::fmt(e, f),
            Self::Profile(e) => std::fmt::Display::fmt(e, f),
            Self::Columnar(e) => std::fmt::Display::fmt(e, f),
            Self::Excluded(pin) => write!(f, "E_EXCLUDED by {} revision {}", pin.id, pin.revision),
            Self::Comparison(e) => std::fmt::Display::fmt(e, f),
            Self::Rdf(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interrupted(e) => std::error::Error::source(e),
            Self::Profile(e) => std::error::Error::source(e.as_ref()),
            Self::Columnar(e) => std::error::Error::source(e),
            Self::Comparison(e) => std::error::Error::source(e),
            Self::Rdf(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}
impl From<Interrupt> for Error {
    fn from(value: Interrupt) -> Self {
        Self::Interrupted(value)
    }
}
impl From<Box<isotrip_profile::Error>> for Error {
    fn from(value: Box<isotrip_profile::Error>) -> Self {
        Self::Profile(value)
    }
}
impl From<Code> for Error {
    fn from(value: Code) -> Self {
        Self::Columnar(value)
    }
}
impl From<ComparisonError> for Error {
    fn from(value: ComparisonError) -> Self {
        Self::Comparison(value)
    }
}
impl From<isotrip_rdf::Error> for Error {
    fn from(value: isotrip_rdf::Error) -> Self {
        match value {
            isotrip_rdf::Error::Excluded(pin, _) => Self::Excluded(pin),
            isotrip_rdf::Error::Registration(code) => Self::Columnar(code),
            other => Self::Rdf(other),
        }
    }
}

impl From<isotrip_profile::Error> for Error {
    fn from(e: isotrip_profile::Error) -> Self {
        Self::Profile(Box::new(e))
    }
}

type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    fn physical(plans: &Directions, code: Code) -> Self {
        if code == Code::Excluded {
            Self::Excluded(Box::new(plans.reader().pin().clone()))
        } else {
            Self::Columnar(code)
        }
    }

    fn code(&self) -> String {
        use isotrip_rdf::Error as Native;
        match self {
            Self::Interrupted(Interrupt::Cancelled)
            | Self::Rdf(Native::Interrupted(Interrupt::Cancelled))
            | Self::Comparison(ComparisonError::Interrupted(Interrupt::Cancelled)) => {
                "E_CANCEL".into()
            }
            Self::Profile(e) => e.code.to_string(),
            Self::Columnar(code) => code.to_string(),
            Self::Excluded(_) => Code::Excluded.to_string(),
            Self::Comparison(_)
            | Self::Interrupted(_)
            | Self::Rdf(
                Native::Interrupted(_)
                | Native::Storage(_)
                | Native::Allocation(_)
                | Native::Comparison(_),
            ) => "E_LIMIT".into(),
            Self::Rdf(Native::Read { .. }) => "E_IO".into(),
            Self::Rdf(_) => "E_EVIDENCE".into(),
            _ => self.to_string(),
        }
    }

    /// The code a reply reports: `E_CANCEL` once cancellation is requested,
    /// otherwise [`Error::code`].
    fn reported(&self, stop: &Cancellation) -> String {
        if stop.requested() {
            "E_CANCEL".into()
        } else {
            self.code()
        }
    }
}

/// A refused declaration of physical bindings, reported as the profile
/// command reports the same failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingRefusal {
    /// The code of the failure, such as `E_SCHEMA`, `E_BIND`, `E_LIMIT` or
    /// `E_CANCEL`.
    pub code: String,
    /// The diagnostic that accompanies the code.
    pub detail: String,
}

fn ensure(valid: bool) -> Result<()> {
    if valid { Ok(()) } else { Err(Error::Evidence) }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}

fn decode(text: &str, limit: usize) -> Result<Vec<u8>> {
    if text.len() > limit.saturating_mul(2) {
        return Err(Error::Limit);
    }
    hex::decode_canonical(text).map_err(|_bad| Error::Evidence)
}

fn encode(value: Value, limit: usize) -> Result<Vec<u8>> {
    canonical(value, limit).map(String::into_bytes)
}

/// The compact text of `value` with every object's members in name order.
fn canonical(mut value: Value, limit: usize) -> Result<String> {
    value.sort_keys();
    let mut text = String::with_capacity(extent(&value).min(limit));
    let mut resident = Resident;
    let mut memory = Memory::resume(&mut resident, text.capacity());
    json::write_into_bounded_with_memory(
        &mut text,
        &value,
        json::Format::COMPACT,
        limit as u64,
        &mut memory,
    )
    .map_err(|_bound| Error::Limit)?;
    Ok(text)
}

/// The compact length of `value` when it is a string, `null` or a non-empty
/// object of such members with nothing to escape, as every reply is; less
/// than the length of any other value.
fn extent(value: &Value) -> usize {
    let scalar = |value: &Value| match value {
        Value::Null => 4,
        Value::String(text) => text.len() + 2,
        _ => 0,
    };
    match value {
        Value::Object(object) => {
            let members = object
                .iter()
                .map(|(name, member)| name.len() + 4 + scalar(member));
            members.sum::<usize>() + 1
        }
        other => scalar(other),
    }
}

struct Progress<'a>(&'a Cancellation);

impl json::ReadObserver for Progress<'_> {
    fn advance(&mut self, _bytes: usize) -> bool {
        !self.0.requested()
    }
}

impl DocumentLimits {
    // The command and ledger grammars require JSON objects with explicit member
    // names, never positional arrays.
    fn object(&self, bytes: &[u8], stop: &Cancellation) -> Result<Value> {
        stop.check()?;
        if bytes.len() > self.bytes {
            return Err(Error::Limit);
        }
        if !operation::object_start(bytes) {
            return Err(Error::Schema);
        }
        self.parse(bytes, stop)
    }

    fn parse(&self, bytes: &[u8], stop: &Cancellation) -> Result<Value> {
        stop.check()?;
        if bytes.len() > self.bytes {
            return Err(Error::Limit);
        }
        let text = str::from_utf8(bytes).map_err(|_utf8| Error::Schema)?;
        document::read(text, self.reading(), stop).map_err(Error::from)
    }

    fn reading(&self) -> ReaderLimits {
        ReaderLimits {
            max_depth: self.depth,
            max_values: self.values,
            max_string_bytes: self.bytes,
            unique_members: true,
        }
    }

    fn evidence(&self, bytes: Vec<u8>, stop: &Cancellation) -> Result<Vec<u8>> {
        self.admit(&bytes, stop)?;
        Ok(bytes)
    }

    /// Hold a document to the ceilings before it is delivered or decoded.
    fn admit(&self, bytes: &[u8], stop: &Cancellation) -> Result<()> {
        if bytes.len() > self.bytes {
            return Err(Error::Limit);
        }
        let text = str::from_utf8(bytes).map_err(|_utf8| Error::Schema)?;
        Ok(document::check(text, self.reading(), stop)?)
    }
}

impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Limit => Self::Limit,
            Refusal::Cancelled => Self::Interrupted(Interrupt::Cancelled),
            Refusal::Invalid => Self::Schema,
        }
    }
}
impl Receiver<'_> {
    /// List the directions executable under the selected physical permissions.
    #[must_use]
    pub fn discover(&self) -> Value {
        discovery(self)
    }
}

fn advertised_limits(limits: Amounts) -> Object {
    let mut amounts = Object::new();
    for key in Quantity::ALL {
        amounts.insert(format!("{key:?}"), limits[key]);
    }
    amounts
}

fn discovery(host: &Receiver<'_>) -> Value {
    use Quantity::Input;
    let documents = host.budget();
    let rdf = documents.rdf;
    let limits = host.limits;
    let mut directions = Object::new();
    let amounts = advertised_limits(limits);
    let intermediate = host
        .intermediary()
        .and_then(|syntax| Ok(syntax.restrict(rdf)?));
    let protocol = host.registry.exchange_protocol();
    let contract = host.registry.row_contract();
    let records = host.records();
    for (import, _) in host.registry.imports() {
        let (Ok(plan), Ok(_), Ok(_)) = (contract, protocol, &records) else {
            break;
        };
        let mut methods = import
            .methods
            .iter()
            .copied()
            .filter(|m| plan.rules.methods.contains(m))
            .map(isotrip_format::Method::name)
            .peekable();
        let available = if let Some(spec) = &import.projection {
            host.registry
                .projection(&spec.target)
                .is_some_and(|layout| Directions::compile(host.registry, layout).is_ok())
        } else {
            intermediate.is_ok()
                && import.roots.iter().all(|name| {
                    host.registry
                        .carriers()
                        .find(|(a, _)| a.name == *name)
                        .is_some_and(|(alias, _)| host.directions(alias).is_ok())
                })
        };
        if available && methods.peek().is_some() {
            directions.insert(import.name.as_str(), Value::array(methods));
        }
    }
    let rdf = intermediate.unwrap_or(rdf);
    let bounds = Object::new()
        .with("file", limits[Input])
        .with("command", documents.bytes)
        .with("profile", amounts)
        .with("jsonDepth", documents.depth)
        .with("jsonValues", documents.values)
        .with("modelBytes", rdf.model.bytes)
        .with("modelItems", rdf.model.items)
        .with("labelBytes", rdf.comparison.label_bytes)
        .with("credit", rdf.comparison.credit)
        .with("parserMemory", rdf.parser_memory)
        .with("parserWork", rdf.parser_work);
    let mut record = Object::new();
    if let Ok(plan) = contract {
        contract::identify(&mut record, "contractDefinition", &plan.pin);
    }
    let actions = if let Ok(plan) = protocol {
        contract::identify(&mut record, "protocolDefinition", &plan.pin);
        Value::array(plan.rules.actions.iter().map(|(name, _)| name.as_str()))
    } else {
        Value::array(Vec::<String>::new())
    };
    let mut reply = Value::from(
        record
            .with("op", "profile")
            .with("actions", actions)
            .with("directions", directions)
            .with("limits", bounds),
    );
    reply.sort_keys();
    reply
}

/// Compile declared physical bindings from the `roots` and `store` members
/// of a command, in the shapes of the profile command. `roots` is an array of
/// `[id, revision, digest]` pins and `store` an array of
/// `[[id, revision, digest], declaration]` entries with each declaration in
/// lowercase hexadecimal. Each root compiles with every registered binding
/// direction and the supplied limits, and the profiles follow root order.
///
/// # Errors
/// Returns a [`BindingRefusal`] with the code of the profile command for a
/// malformed member, a repeated store pin, a declaration whose digest differs
/// from its pin, an oversized declaration, a cancellation and every failure
/// of [`Profile::compile`].
pub fn bindings(
    roots: Value,
    store: Value,
    limits: Amounts,
    stop: &Cancellation,
) -> std::result::Result<Vec<Profile>, BindingRefusal> {
    bindings_in(roots, store, &Registry::default(), limits, stop)
}

/// Compile declarations using the physical names registered by the receiver.
/// # Errors
/// Reject an unknown name or any binding failure reported by [`bindings`].
pub fn bindings_in(
    roots: Value,
    store: Value,
    registry: &Registry,
    limits: Amounts,
    stop: &Cancellation,
) -> std::result::Result<Vec<Profile>, BindingRefusal> {
    declared(roots, store, registry, limits, stop).map_err(|error| BindingRefusal {
        code: error.reported(stop),
        detail: error.to_string(),
    })
}

fn declared(
    roots: Value,
    store: Value,
    registry: &Registry,
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Vec<Profile>> {
    let roots = document::items(roots, contract::triple).ok_or(Error::Schema)?;
    let store = document::items(store, exchange::entry).ok_or(Error::Schema)?;
    contract::compile(roots, store, &registry.bindings(), limits, stop)
}

/// Evaluate one portable profile command. Supply receiver-selected roots,
/// trusted declarations and method permissions independently of the ledger.
/// An error returns only a diagnostic. A refused plan has no delivered files.
#[must_use]
pub fn execute(command: &[u8], receiver: &Receiver<'_>, stop: &Cancellation) -> Vec<u8> {
    let selected = Receiver {
        documents: receiver.budget(),
        ..*receiver
    };
    let response = exchange::run(command, &selected, stop).and_then(|reply| {
        // Each successful reply is a record of scalars. Count the object too.
        if reply.len() as u64 >= selected.documents.values {
            return Err(Error::Limit);
        }
        let bytes = encode(reply.into(), selected.documents.bytes)?;
        stop.check()?;
        Ok(bytes)
    });
    match response {
        Ok(bytes) => bytes,
        Err(e) => {
            let mut error = Object::new()
                .with("code", e.reported(stop))
                .with("detail", e.to_string());
            if let Error::Excluded(pin) = &e {
                error.insert("record", pin.id.as_str());
            }
            let reply = Object::new().with("error", error).with("status", "error");
            json::write_compact(&reply.into()).into_bytes()
        }
    }
}
