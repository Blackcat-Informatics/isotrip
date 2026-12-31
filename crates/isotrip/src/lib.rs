// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Portable 0.3 operation boundary. Verify using exact control bytes and
//! independently supplied artifacts. No operation consults a global store.

pub use isotrip_convert as convert;
mod chain;
mod command;
mod compound;
pub use command::execute;
pub use compound::{transcode, transcode_with};
pub use isotrip_exchange::DocumentLimits;
pub use operations::CommandLimits;
mod host;
pub use host::{engine, physical, shared_engine};
pub use isotrip_columnar as table;
pub use isotrip_format as format;
#[cfg(test)]
mod columnar_tests;
mod control;
#[cfg(test)]
mod format_tests;
pub use chain::{Chain, Step};
mod delimited;
mod evidence;
mod ledger;
pub use evidence::{EvidenceDefinitions, ReplyDefinition};
mod operations;
mod routes;
mod transfer;

use control::{Control, ORDER, Observations};
use isotrip_exchange::document::{self, Refusal};
use isotrip_value::{Compound, Encode, Event, ModelError, ModelPath, Scalar, ValueWriter};
use ledger::{Digests, Gap};
use purrdf_lex::allocation::{Memory, Resident};
use purrdf_lex::json::{self, Object, Value};
use std::borrow::Cow;
use thin_rust_hex as hex;

pub use control::Method;
pub use isotrip_model::{Cancellation, ComparisonLimits, Limits};
pub use isotrip_wire::{FileLimits, PriorStore};
pub use transfer::{Artifacts, Exchange, Plan};

/// Diagnostic bound to a malformed control or unsuccessful attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Stable Core or binary refusal code.
    pub code: String,
    /// Enclosing record index or the identifier of a definition that excludes the input.
    pub record: Option<String>,
    /// Absolute byte origin when available.
    pub offset: Option<String>,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code)
    }
}

impl std::error::Error for Failure {}

impl Failure {
    /// The members `code`, `record` and `offset`, in that order.
    fn value(&self) -> Value {
        Object::new()
            .with("code", self.code.as_str())
            .with("record", self.record.as_deref())
            .with("offset", self.offset.as_deref())
            .into()
    }
}

/// The file commitment for the SHA-256 digest `hex`.
fn commitment(hex: &str) -> String {
    format!("file-sha256:{hex}")
}

fn refused(refusal: Refusal, invalid: Code) -> Failure {
    match refusal {
        Refusal::Limit => Code::Limit,
        Refusal::Cancelled => Code::Cancel,
        Refusal::Invalid => invalid,
    }
    .into()
}

#[derive(Debug, Clone, Copy)]
enum Code {
    Profile,
    Table,
    Utf8,
    Evidence,
    Loss,
    Limit,
    Cancel,
    Io,
    Chain,
    Selection,
    Route,
    Bind,
    Prior,
    Context,
    Type,
    Schema,
    Term,
    Ownership,
    Version,
}

impl From<Code> for Failure {
    fn from(code: Code) -> Self {
        Self {
            code: format!("E_{code:?}").to_ascii_uppercase(),
            record: None,
            offset: None,
        }
    }
}

/// The refusal of the operation of lines that a wire error reports. An
/// interrupt is none, because the wire code states it.
fn lines_refusal(error: &isotrip_wire::Error) -> Option<&isotrip_model::LinesError> {
    match error.unit() {
        Some(isotrip_model::UnitError::Lines { source, .. })
            if !matches!(source, isotrip_model::LinesError::Interrupted(_)) =>
        {
            Some(source)
        }
        _ => None,
    }
}

impl From<isotrip_wire::Error> for Failure {
    fn from(error: isotrip_wire::Error) -> Self {
        let record = error.record.map(|n| n.to_string());
        let offset = Some(error.offset.to_string());
        // The wire states a refusal of the operation of lines as a source
        // grammar error. The host gives the code of its kind, as it does when
        // it admits the unit itself, and the definition that excludes the text.
        if let Some(isotrip_model::UnitError::Matrix { source, .. }) = error.unit()
            && *source != isotrip_format::Code::Type
        {
            return Self {
                code: source.to_string(),
                record,
                offset,
            };
        }
        if let Some(isotrip_model::UnitError::Tree { source, .. }) = error.unit()
            && source.code() != isotrip_format::Code::Type
        {
            let refusal = Self::from(source);
            return Self {
                code: refusal.code,
                record: refusal.record.or(record),
                offset,
            };
        }
        match lines_refusal(&error).map(Self::from) {
            Some(refusal) => Self {
                code: refusal.code,
                record: refusal.record.or(record),
                offset,
            },
            None => Self {
                code: error.code.to_string(),
                record,
                offset,
            },
        }
    }
}

/// A bounded operation result. No products accompany an error.
pub type Result<T> = std::result::Result<T, Failure>;

/// Receiver-selected authority. Only listed methods and losses are available.
/// These permissions are intersected with each request, never extended by it.
#[derive(Debug)]
pub struct Context<'a> {
    /// Per-document logical limits including item counts and encoded bytes.
    pub limits: Limits,
    /// Byte ceiling for each command and its successful reply.
    pub command_bytes: usize,
    /// Maximum open containers per command, control or evidence document.
    pub depth: usize,
    /// Additional profile exchange ceilings.
    pub exchange: DocumentLimits,
    /// Complete reader and writer ceilings. Require schema pins independently.
    pub file: FileLimits<'a>,
    /// Registration that supplies explicit file endpoints, asset rules and
    /// permissions. Its asset rules take precedence over `file.unit.profiles`.
    pub unit_file: &'a isotrip_wire::UnitFile,
    /// Reader for line assets when `file.unit.lines` supplies no operation,
    /// or the reason the reader is unavailable.
    pub lines: std::result::Result<&'a isotrip_format::Plan, isotrip_format::Code>,
    /// Selected batch traversals, or the reason they are unavailable.
    pub batches: std::result::Result<&'a isotrip_columnar::Matrices, isotrip_format::Code>,
    /// Selected evidence definitions, or the reason they are unavailable.
    pub evidence: std::result::Result<&'a EvidenceDefinitions, isotrip_format::Code>,
    /// The selected definition of command and discovery replies.
    pub replies: &'a ReplyDefinition,
    /// Authorized native dataset readers and writers.
    pub datasets: &'a [isotrip_rdf::Binding],
    /// Native parser, dataset and output ceilings.
    pub rdf: isotrip_rdf::RdfLimits,
    /// Independently available prior packages.
    pub store: &'a PriorStore,
    /// Methods allowed by the caller.
    pub methods: &'a [Method],
    /// Exact features allowed to remain lost.
    pub waivers: &'a [&'a str],
    /// Cooperative cancellation for every stage.
    pub stop: &'a Cancellation,
}

struct Request<'a> {
    bytes: &'a [u8],
    source: &'a [u8],
    control: Control,
    /// The file commitment of `source`.
    input: String,
}

struct Witness<'a> {
    role: &'static str,
    format: String,
    bytes: Cow<'a, [u8]>,
}

impl<'a> Witness<'a> {
    fn residual(format: &str, bytes: Vec<u8>) -> Self {
        Self {
            role: "residual",
            format: format.to_owned(),
            bytes: bytes.into(),
        }
    }
    fn archive(format: &str, bytes: &'a [u8]) -> Self {
        Self {
            role: "archive",
            format: format.to_owned(),
            bytes: bytes.into(),
        }
    }
}

struct Delivery<'a> {
    method: Method,
    primary: &'a [u8],
    witness: Option<&'a Witness<'a>>,
}

/// Products and facts of one evaluation. A product equal to a caller's bytes
/// borrows them.
struct Recipe<'a> {
    primary: Cow<'a, [u8]>,
    witness: Option<Witness<'a>>,
    method: Option<Method>,
    gaps: Vec<Gap>,
    facts: Observations,
    failure: Option<Failure>,
}

impl<'a> Recipe<'a> {
    fn new(primary: Cow<'a, [u8]>, method: Option<Method>) -> Self {
        Self {
            primary,
            witness: None,
            method,
            gaps: Vec::new(),
            failure: None,
            facts: Observations::default(),
        }
    }
}

/// A member value of a reply.
enum Field<'a> {
    Null,
    Text(&'a str),
    /// Bytes as a lowercase hexadecimal string.
    Hex(&'a [u8]),
    /// An open value, members as built.
    Value(&'a Value),
    /// A nested object with its members in the given order.
    Record(&'a [(&'a str, Field<'a>)]),
    /// A typed value.
    Model(&'a dyn Encode),
}

impl<'a> From<Option<&'a str>> for Field<'a> {
    fn from(text: Option<&'a str>) -> Self {
        text.map_or(Self::Null, Self::Text)
    }
}

/// The members of a reply object, in the given order.
struct Members<'a>(&'a [(&'a str, Field<'a>)]);

type Encoded = std::result::Result<(), ModelError>;

fn scalar(path: &ModelPath<'_>, writer: &mut dyn ValueWriter, value: Scalar<'_>) -> Encoded {
    writer.write(path, Event::Scalar(value))
}

fn begin(
    path: &ModelPath<'_>,
    writer: &mut dyn ValueWriter,
    kind: Compound<'static>,
    members: usize,
) -> Encoded {
    writer.write(
        path,
        Event::Begin {
            kind,
            members: Some(members),
        },
    )
}

impl Encode for Members<'_> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Encoded {
        begin(path, writer, Compound::Record, self.0.len())?;
        for (index, (name, field)) in self.0.iter().enumerate() {
            writer.write(path, Event::Field(Cow::Borrowed(name)))?;
            field.encode(&path.index(index), writer)?;
        }
        writer.write(path, Event::End)
    }
}

impl Encode for Field<'_> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Encoded {
        match self {
            Self::Null => scalar(path, writer, Scalar::Unit),
            Self::Text(text) => scalar(path, writer, Scalar::Text(Cow::Borrowed(text))),
            Self::Hex(bytes) => scalar(path, writer, Scalar::Text(hex::encode(bytes).into())),
            Self::Value(value) => Open(value).encode(path, writer),
            Self::Record(members) => Members(members).encode(path, writer),
            Self::Model(value) => value.encode(path, writer),
        }
    }
}

/// A value whose members the reply does not declare.
struct Open<'a>(&'a Value);

impl Encode for Open<'_> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Encoded {
        let value = self.0;
        if let Some(members) = value.as_object() {
            begin(path, writer, Compound::Record, members.len())?;
            for (index, (name, value)) in members.iter().enumerate() {
                writer.write(path, Event::Field(Cow::Borrowed(name)))?;
                Open(value).encode(&path.index(index), writer)?;
            }
        } else if let Some(items) = value.as_array() {
            begin(path, writer, Compound::Sequence, items.len())?;
            for (index, value) in items.iter().enumerate() {
                Open(value).encode(&path.index(index), writer)?;
            }
        } else {
            let value = if value.is_null() {
                Scalar::Unit
            } else if let Some(text) = value.as_str() {
                Scalar::Text(Cow::Borrowed(text))
            } else if let Some(flag) = value.as_bool() {
                Scalar::Bool(flag)
            } else if let Some(number) = value.as_u64() {
                Scalar::Unsigned(number.into())
            } else if let Some(number) = value.as_i64() {
                Scalar::Signed(number.into())
            } else {
                return Err(ModelError::mismatch(path, "an integer"));
            };
            return scalar(path, writer, value);
        }
        writer.write(path, Event::End)
    }
}

/// The value in `slot`, made on first use.
fn once<T>(slot: &mut Option<T>, make: impl FnOnce() -> Result<T>) -> Result<&T> {
    let value = match slot.take() {
        Some(value) => value,
        None => make()?,
    };
    Ok(slot.insert(value))
}

impl Context<'_> {
    fn check(&self) -> Result<()> {
        self.stop.check().map_err(|_cancel| Code::Cancel.into())
    }

    fn input(&self, bytes: &[u8]) -> Result<()> {
        self.check()?;
        if bytes.len() > self.limits.bytes {
            return Err(Code::Limit.into());
        }
        Ok(())
    }

    fn reading(&self) -> json::Limits {
        json::Limits {
            unique_members: true,
            max_depth: self.depth,
            max_values: self.limits.items as u64,
            ..json::Limits::DEFAULT
        }
    }

    fn text<'b>(&self, bytes: &'b [u8]) -> Result<&'b str> {
        self.input(bytes)?;
        std::str::from_utf8(bytes).map_err(|_utf8| Code::Utf8.into())
    }

    /// Hold a document to the ceilings of this context without building it. Text
    /// outside its grammar is `invalid`.
    fn hold_document(&self, bytes: &[u8], invalid: Code) -> Result<()> {
        let text = self.text(bytes)?;
        document::check(text, self.reading(), self.stop)
            .map_err(|refusal| refused(refusal, invalid))
    }

    /// Hold a document to the ceilings, read it through `owner` and decode it
    /// with `decode`; `None` is `invalid`.
    fn parse<T>(
        &self,
        owner: &isotrip_tree::events::Binding,
        bytes: &[u8],
        invalid: Code,
        decode: impl FnOnce(Value) -> Option<T>,
    ) -> Result<T> {
        self.hold_document(bytes, invalid)?;
        let value = document::read(owner, bytes, self.stop)
            .map_err(|error| evidence::unread(&error, invalid))?;
        let decoded = decode(value).ok_or(invalid)?;
        self.check()?;
        Ok(decoded)
    }

    /// `value` in the given layout, members as built, under the byte limit of
    /// a document. The text reads back.
    fn written(&self, value: &Value, pretty: bool) -> Result<Vec<u8>> {
        let format = if pretty {
            json::Format::PRETTY
        } else {
            json::Format::COMPACT
        };
        self.check()?;
        let mut out = String::new();
        let mut resident = Resident;
        let written = json::write_into_bounded_with_memory(
            &mut out,
            value,
            format,
            self.limits.bytes as u64,
            &mut Memory::new(&mut resident),
        );
        self.check()?;
        written.map_err(|_refused| Code::Limit)?;
        if pretty {
            if self.stop.requested() || out.len() >= self.limits.bytes {
                return Err(Code::Limit.into());
            }
            out.push('\n');
        }
        self.hold_document(out.as_bytes(), Code::Evidence)?;
        Ok(out.into_bytes())
    }

    /// Compact `value` with every object in name order.
    #[cfg(test)]
    fn json(&self, mut value: Value) -> Result<Vec<u8>> {
        value.sort_keys();
        self.written(&value, false)
    }

    fn hash(&self, bytes: &[u8]) -> Result<String> {
        self.input(bytes)?;
        Ok(isotrip_wire::Hex(&isotrip_wire::hash(&[bytes], self.stop)?).to_string())
    }

    fn commit(&self, bytes: &[u8]) -> Result<String> {
        self.hash(bytes).map(|hex| commitment(&hex))
    }

    fn control(&self, bytes: &[u8]) -> Result<Control> {
        self.input(bytes)?;
        if !bytes.trim_ascii_start().starts_with(b"{") {
            return Err(Code::Route.into());
        }
        let owner = self.evidence_binding(evidence::Document::Control)?;
        let control = self.parse(&owner, bytes, Code::Route, Control::read)?;
        control.validate(owner.alias())?;
        Ok(control)
    }

    /// The SHA-256 of a product. A product equal to the source has the digest
    /// its commitment states.
    fn seal(&self, request: &Request<'_>, product: &[u8]) -> Result<String> {
        match request.input.strip_prefix("file-sha256:") {
            Some(hex) if product == request.source => Ok(hex.to_owned()),
            _ => self.hash(product),
        }
    }

    fn request<'a>(&self, bytes: &'a [u8], source: &'a [u8]) -> Result<Request<'a>> {
        let control = self.control(bytes)?;
        let input = self.commit(source)?;
        Ok(Request {
            bytes,
            source,
            control,
            input,
        })
    }

    fn select(&self, control: &Control, feasible: impl Fn(Method) -> bool) -> Option<Method> {
        ORDER
            .into_iter()
            .find(|m| control.methods.contains(m) && self.methods.contains(m) && feasible(*m))
    }

    fn permits_loss(&self, control: &Control, feature: &str) -> bool {
        self.waivers.contains(&feature) && control.allow_loss.iter().any(|s| s == feature)
    }
}

#[cfg(test)]
mod tests;
