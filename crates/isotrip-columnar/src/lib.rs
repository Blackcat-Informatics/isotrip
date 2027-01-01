// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structural readers and writers for uncompressed IPC V5, PLAIN Parquet
//! data pages and delimited records. An optional interpretation supplies
//! semantic checks. The Arrow matrix route has its own comparison rules.

mod binding;
mod delimited;
mod exchange;
mod operation;
pub use exchange::{Delivery, convert, recover, verify};
use operation::{Budget, ipc, parquet};

pub use ipc::{Fault as ArrayFault, Refusal as ArrayRefusal};
pub use parquet::{
    Annotation as PageAnnotation, Refusal as PageRefusal, RefusalKind as PageFault,
    Union as PageUnion,
};

use isotrip_core::{Cancellation, Interrupt};
use isotrip_format::{
    Algorithm, Alias, Amounts, Binding, Cell, Code, Column as Field, Direction, Epoch,
    Interpretation, Kind, Location, Phase, Plan, Quantity, Registry, Row, Source, StorageBinding,
    Table, TableBinding,
};
use std::borrow::Cow;

pub use isotrip_format::BINDINGS;

/// A failed physical or logical operation never returns partial rows or bytes.
#[derive(Debug)]
pub enum Error {
    /// Cancelled by the caller.
    Cancelled(Interrupt),
    /// A resource ceiling or a carrier's integer range was exceeded.
    Limit(Quantity),
    /// Protocol structure or value violates the named requirement.
    Invalid(&'static str),
    /// The requested direction or physical variant is unavailable.
    Unsupported(&'static str),
    /// The Parquet file annotates a column by a member of a union that the
    /// reader does not know.
    Annotation(Box<PageAnnotation>),
    /// `FlatBuffers` message decoding failure. The offset of the refusal counts
    /// octets from the start of the metadata of the message that was being
    /// read, not from the start of the stream.
    Ipc(ipc::Refusal),
    /// Compact Thrift metadata failure. The offset of the refusal counts
    /// bytes from the start of the footer, or of the page header, that was
    /// being read, or the bytes of it that were written.
    Parquet(PageRefusal),
    /// Invalid string in a value buffer.
    Utf8(std::str::Utf8Error),
    /// The supplied definition explicitly excludes a feature of this input.
    Excluded(Box<isotrip_format::Pin>, &'static str),
    /// An invalid definition or a failed comparison.
    Contract(Code),
    /// Binding, source digest or semantic refusal.
    Profile(Box<isotrip_format::Error>),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled(_) => f.write_str("E_CANCEL"),
            Self::Limit(value) => write!(f, "E_LIMIT: {value:?}"),
            Self::Invalid(value) => write!(f, "E_TABLE: {value}"),
            Self::Unsupported(value) => write!(f, "E_CODEC: {value}"),
            Self::Annotation(value) => write!(f, "E_CODEC: {value}"),
            Self::Ipc(value) => write!(f, "E_TABLE: {value}"),
            Self::Parquet(value) => write!(f, "E_TABLE: {value}"),
            Self::Utf8(value) => write!(f, "E_UTF8: {value}"),
            Self::Excluded(pin, reason) => write!(
                f,
                "E_EXCLUDED: {} revision {}: {reason}",
                pin.id, pin.revision
            ),
            Self::Contract(e) => std::fmt::Display::fmt(e, f),
            Self::Profile(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cancelled(e) => Some(e),
            Self::Ipc(e) => Some(e),
            Self::Parquet(e) => Some(e),
            Self::Utf8(e) => Some(e),
            Self::Profile(e) => std::error::Error::source(e.as_ref()),
            _ => None,
        }
    }
}
impl From<Code> for Error {
    fn from(code: Code) -> Self {
        Self::Contract(code)
    }
}
impl From<Interrupt> for Error {
    fn from(value: Interrupt) -> Self {
        Self::Cancelled(value)
    }
}
impl From<ipc::Refusal> for Error {
    fn from(value: ipc::Refusal) -> Self {
        Self::Ipc(value)
    }
}
impl From<PageRefusal> for Error {
    fn from(value: PageRefusal) -> Self {
        Self::Parquet(value)
    }
}
impl From<std::str::Utf8Error> for Error {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Utf8(value)
    }
}
impl From<Box<isotrip_format::Error>> for Error {
    fn from(value: Box<isotrip_format::Error>) -> Self {
        Self::Profile(value)
    }
}

impl From<isotrip_format::Error> for Error {
    fn from(e: isotrip_format::Error) -> Self {
        Self::Profile(Box::new(e))
    }
}

type Result<T> = std::result::Result<T, Error>;

struct Meter<'a> {
    /// The plan in use. Change it only through [`Meter::use_plan`], which keeps
    /// `binding` the binding of this plan.
    plan: &'a Plan,
    /// The binding of the plan, which only a plan of the rows model has.
    binding: &'a StorageBinding,
    origin: usize,
    left: Amounts,
    stop: &'a Cancellation,
    at: Location,
}

impl<'a> Meter<'a> {
    fn new(limits: Amounts, stop: &'a Cancellation, plan: &'a Plan) -> Result<Self> {
        stop.check()?;
        Ok(Self {
            plan,
            binding: plan.binding()?,
            origin: 0,
            left: limits,
            stop,
            at: Location::default(),
        })
    }

    /// Continue under another plan, which must also be of the rows model.
    fn use_plan(&mut self, plan: &'a Plan) -> Result<()> {
        self.binding = plan.binding()?;
        self.plan = plan;
        Ok(())
    }

    fn excluded(&self, reason: &'static str) -> Error {
        Error::Excluded(Box::new(self.plan.pin().clone()), reason)
    }

    fn feature(&self, feature: isotrip_format::Feature, reason: &'static str) -> Result<Algorithm> {
        self.plan.feature(feature).map_err(|code| match code {
            Code::Excluded => self.excluded(reason),
            Code::Capability => Error::Unsupported(reason),
            other => Error::Contract(other),
        })
    }

    fn unavailable(&self, feature: isotrip_format::Feature, reason: &'static str) -> Error {
        // An operation advertised for a feature must have a handler at its use site.
        match self.feature(feature, reason) {
            Err(error) => error,
            Ok(_) => Error::Contract(Code::Conflict),
        }
    }

    fn pages(&self) -> Result<&'a isotrip_format::PageLayout> {
        self.binding
            .pages
            .as_ref()
            .ok_or(Error::Contract(Code::Schema))
    }

    fn matrix_width(&self, width: usize) -> Result<()> {
        if !self.plan.columns().is_empty() && self.plan.columns().len() != width {
            return Err(self.excluded("matrix width differs from declared columns"));
        }
        Ok(())
    }

    fn admit(&mut self, fields: &[Field]) -> Result<()> {
        if !self.plan.columns().is_empty() && fields != self.plan.columns() {
            return Err(self.excluded("declared columns differ"));
        }
        for (i, field) in fields.iter().enumerate() {
            self.at.field = Some(i);
            self.plan
                .admit(field)
                .map_err(|_reason| self.excluded("column excluded by definition"))?;
        }
        self.at.field = None;
        Ok(())
    }

    fn envelope<'b>(&mut self, mut bytes: &'b [u8]) -> Result<&'b [u8]> {
        self.origin = 0;
        if let Some(pages) = &self.binding.pages {
            let marker = pages.protected_marker.as_slice();
            if let Some(inner) = bytes
                .strip_prefix(marker)
                .and_then(|rest| rest.strip_suffix(marker))
            {
                parquet::protected(inner).map_err(|e| self.refusal(e))?;
            }
        }
        for (op, literal) in self.plan.envelope() {
            self.charge(Quantity::Work, 1)?;
            bytes = match op {
                Algorithm::Prefix => {
                    self.origin += literal.len();
                    bytes.strip_prefix(literal)
                }
                Algorithm::Suffix => bytes.strip_suffix(literal),
                _ => None,
            }
            .ok_or(Error::Invalid("envelope mismatch"))?;
        }
        Ok(bytes)
    }

    fn charge(&mut self, key: Quantity, n: usize) -> Result<()> {
        self.stop.check()?;
        self.left.spend(key, n).map_err(Error::Limit)
    }

    /// Require the canonical tree of a value of the declared type. Charge the
    /// octets and every visit to `Work`, and each value inside it to `Cells`.
    /// `Scratch` bounds the check, which releases what it held.
    fn tree(&mut self, text: &str, expression: &isotrip_format::Expression) -> Result<()> {
        use isotrip_format::Refusal;
        self.charge(Quantity::Work, text.len())?;
        let limits = isotrip_core::Limits {
            items: self.left[Quantity::Work],
            bytes: self.left[Quantity::Scratch],
        };
        let mut budget = limits.start(self.stop);
        let result = expression.check(text, self.left[Quantity::Digits], &mut budget);
        self.charge(Quantity::Work, limits.items - budget.remaining().items)?;
        match result {
            Ok(value) => self.charge(Quantity::Cells, value.inside()),
            Err(Refusal::Interrupted(Interrupt::Cancelled)) => {
                Err(Error::Cancelled(Interrupt::Cancelled))
            }
            Err(Refusal::Interrupted(Interrupt::Items)) => Err(Error::Limit(Quantity::Work)),
            Err(Refusal::Limit("numeric digits")) => Err(Error::Limit(Quantity::Digits)),
            Err(Refusal::Interrupted(Interrupt::Bytes) | Refusal::Limit(_)) => {
                Err(Error::Limit(Quantity::Scratch))
            }
            Err(_) => Err(Error::Invalid("value outside the declared type")),
        }
    }

    fn verify(&mut self, limits: &Amounts) {
        self.at = Location::default();
        self.left.set(Quantity::Scratch, limits[Quantity::Scratch]);
    }

    fn verified_table(
        &mut self,
        reader: &'a Plan,
        fields: &[Field],
        rows: &[Row],
    ) -> Result<(Vec<u8>, Table)> {
        let initial = self.left;
        let bytes = emit(fields, rows, self)?;
        self.verify(&initial);
        self.use_plan(reader)?;
        let (_, check) = decode(Some(fields), &bytes, self)?;
        if check != rows {
            return Err(Error::Invalid("physical round trip changed a value"));
        }
        Ok((bytes, check))
    }

    fn input(&mut self, n: usize) -> Result<()> {
        self.charge(Quantity::Input, n)?;
        self.charge(Quantity::Decoded, n)
    }
}

#[derive(Clone, Copy)]
enum Columns<'a> {
    Profile(&'a [Field]),
    Matrix(usize),
}

struct Column<'a> {
    name: Cow<'a, str>,
    nullable: bool,
    kind: &'a Kind,
}

impl<'a> Columns<'a> {
    fn len(self) -> usize {
        match self {
            Self::Profile(fields) => fields.len(),
            Self::Matrix(n) => n,
        }
    }

    fn column(self, i: usize) -> Column<'a> {
        match self {
            Self::Profile(fields) => Column {
                name: Cow::Borrowed(&fields[i].name),
                nullable: fields[i].nullable,
                kind: &fields[i].kind,
            },
            Self::Matrix(_) => Column {
                name: Cow::Owned(format!("c{i}")),
                nullable: false,
                kind: &Kind::Text,
            },
        }
    }
    fn iter(self) -> impl Iterator<Item = Column<'a>> {
        (0..self.len()).map(move |i| self.column(i))
    }
}

fn domain(cell: &Cell, kind: &Kind, meter: &mut Meter<'_>) -> Result<()> {
    match (cell, kind) {
        (Cell::Scaled(n), Kind::Scaled { low, high, .. })
            if n < low
                || n > high
                || n.unsigned_abs() >= 10u32.pow(u32::from(meter.binding.precision)) =>
        {
            Err(Error::Invalid("decimal coefficient outside declaration"))
        }
        (Cell::Text(label), Kind::Enum(labels)) => {
            meter.charge(Quantity::Work, labels.len())?;
            labels
                .contains(label)
                .then_some(())
                .ok_or(Error::Invalid("label outside enumeration"))
        }
        (Cell::Text(text), Kind::Tree(expression)) => meter.tree(text, expression),
        _ => Ok(()),
    }
}

fn validate(columns: Columns<'_>, table: &[Row], meter: &mut Meter<'_>) -> Result<()> {
    meter.columns(columns.len())?;
    meter.rows(table.len(), columns.len())?;
    for (i, row) in table.iter().enumerate() {
        meter.at.row = Some(i);
        meter.stop.check()?;
        if row.len() != columns.len() {
            return Err(Error::Invalid("wrong row width"));
        }
    }
    for (i, column) in columns.iter().enumerate() {
        meter.at.field = Some(i);
        meter.at.row = None;
        meter.string(column.name.len())?;
        for (r, row) in table.iter().enumerate() {
            meter.at.row = Some(r);
            meter.stop.check()?;
            domain(&row[i], column.kind, meter)?;
            match (&row[i], column.kind) {
                (Cell::Null, _) if column.nullable => (),
                (Cell::Text(s), Kind::Text | Kind::Enum(_) | Kind::Tree(_)) => {
                    meter.string(s.len())?;
                }
                (Cell::Utc(_), Kind::Utc | Kind::Instant)
                | (Cell::Scaled(_), Kind::Scaled { .. }) => (),
                (Cell::List(values), Kind::List) => {
                    meter.cells(values.len())?;
                    for value in values {
                        meter.stop.check()?;
                        if let Some(text) = value {
                            meter.string(text.len())?;
                        }
                    }
                }
                _ => return Err(Error::Invalid("cell kind or nullability")),
            }
        }
    }
    Ok(())
}

fn contextual(root: &isotrip_format::Pin, mut at: Location, error: Error) -> Error {
    let (code, reason) = match &error {
        Error::Profile(_) => return error,
        Error::Contract(code) => (*code, "definition or evidence"),
        Error::Invalid(reason) => (Code::Type, *reason),
        Error::Excluded(_, reason) => (Code::Excluded, *reason),
        Error::Unsupported(reason) => (Code::Capability, *reason),
        Error::Annotation(_) => (Code::Capability, "unknown Parquet annotation"),
        Error::Limit(key) => {
            at.limit = Some(*key);
            (Code::Limit, "physical limit")
        }
        Error::Cancelled(_) => (Code::Cancel, "cancelled"),
        Error::Ipc(ipc::Refusal {
            kind: ArrayFault::Depth,
            ..
        })
        | Error::Parquet(PageRefusal {
            kind: PageFault::Depth,
            ..
        }) => {
            at.limit = Some(Quantity::Depth);
            (Code::Limit, "metadata depth")
        }
        Error::Parquet(e) if e.kind == PageFault::Allowance => {
            at.limit = Some(Quantity::Scratch);
            (Code::Limit, "Thrift allocation limit")
        }
        Error::Ipc(_) | Error::Utf8(_) | Error::Parquet(_) => {
            (Code::Type, "malformed physical payload")
        }
    };
    let root = match &error {
        Error::Excluded(pin, _) => pin.as_ref(),
        _ => root,
    };
    isotrip_format::Error {
        code,
        phase: if code == Code::Capability {
            Phase::Capability
        } else {
            Phase::Admission
        },
        pin: std::sync::Arc::new(root.clone()),
        location: Box::new(at),
        reason,
        source: Some(Box::new(error)),
    }
    .into()
}

/// Contracts provided by the local byte operations.
#[must_use]
pub fn registry() -> Registry {
    use Algorithm::{
        Arrays, Batches, CompactFooter, Delimited, FlatSchema, LevelsV1, LevelsV2, Plain, Prefix,
        Suffix, UncompressedChunks,
    };
    Registry::new([
        Prefix,
        Suffix,
        CompactFooter,
        UncompressedChunks,
        LevelsV1,
        LevelsV2,
        Plain,
        FlatSchema,
        Batches,
        Arrays,
        Delimited,
        Algorithm::BoundaryEnd,
        Algorithm::Text,
        Algorithm::Instant,
        Algorithm::Decimal,
        Algorithm::TextList,
        Algorithm::ValueTree,
    ])
}

/// Compile a shipped definition in the same registry as a supplied artifact.
/// # Errors
/// Refuse unknown bindings or a missing required capability.
pub fn shipped(codec: &Alias, direction: Direction) -> Result<&'static Plan> {
    use std::sync::OnceLock;
    static PLANS: OnceLock<Vec<(Binding, std::result::Result<Plan, Code>)>> = OnceLock::new();
    let plans = PLANS.get_or_init(|| {
        let host = registry();
        BINDINGS
            .iter()
            .cloned()
            .map(|binding| {
                let plan = isotrip_format::definition(&binding.codec)
                    .ok_or(Code::Capability)
                    .and_then(|spec| host.compile(spec, binding.direction));
                (binding, plan)
            })
            .collect()
    });
    let (_, plan) = plans
        .iter()
        .find(|(binding, _)| &binding.codec == codec && binding.direction == direction)
        .ok_or(Error::Unsupported("no compiled binding for direction"))?;
    plan.as_ref().map_err(|code| Error::Contract(*code))
}

fn physical<'a, T>(
    binding: &TableBinding<'_>,
    stop: &'a Cancellation,
    plan: &'a Plan,
    limits: Amounts,
    f: impl FnOnce(&mut Meter<'a>) -> Result<T>,
) -> Result<T> {
    let mut effective = limits;
    for key in Quantity::ALL {
        effective.set(key, effective[key].min(binding.limits[key]));
    }
    let mut meter = Meter::new(effective, stop, plan)
        .map_err(|e| contextual(binding.root, Location::default(), e))?;
    f(&mut meter).map_err(|e| contextual(binding.root, meter.at, e))
}

fn decode(
    fields: Option<&[Field]>,
    bytes: &[u8],
    meter: &mut Meter<'_>,
) -> Result<(Vec<Field>, Table)> {
    meter.plan.require(Direction::Read)?;
    meter.input(bytes.len())?;
    let body = meter.envelope(bytes)?;
    let declared = meter.plan.columns();
    let fields = fields.or_else(|| (!declared.is_empty()).then_some(declared));
    let (mut inferred, rows) = match meter.plan.terminal() {
        Algorithm::Arrays => {
            if let Some(fields) = fields {
                meter.admit(fields)?;
            }
            meter.read_arrays(body, fields, false)?
        }
        Algorithm::Plain => meter.read_pages(body, fields)?,
        Algorithm::Delimited => {
            let fields = fields.ok_or(Error::Unsupported("missing declared columns"))?;
            meter.admit(fields)?;
            (Vec::new(), delimited::read(body, fields, meter)?)
        }
        _ => return Err(Error::Unsupported("expected a typed source")),
    };
    if !declared.is_empty() {
        inferred = declared.to_vec();
    }
    let schema = fields.unwrap_or(&inferred);
    for (i, row) in rows.iter().enumerate() {
        meter.stop.check()?;
        for (j, (cell, field)) in row.iter().zip(schema).enumerate() {
            // Only these kinds declare more than their representation holds.
            if matches!(
                field.kind,
                Kind::Scaled { .. } | Kind::Enum(_) | Kind::Tree(_)
            ) && let Err(error) = domain(cell, &field.kind, meter)
            {
                meter.at.row = Some(i);
                meter.at.field = Some(j);
                return Err(error);
            }
        }
    }
    Ok((inferred, rows))
}

fn emit(fields: &[Field], rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    meter.plan.require(Direction::Write)?;
    meter.admit(fields)?;
    let columns = Columns::Profile(fields);
    validate(columns, rows, meter)?;
    meter.at = Location::default();
    meter.origin = 0;
    let mut size = 0;
    for (op, literal) in meter.plan.envelope() {
        meter.charge(Quantity::Product, literal.len())?;
        size += literal.len();
        if op == Algorithm::Prefix {
            meter.origin += literal.len();
        }
    }
    let body = match meter.plan.terminal() {
        Algorithm::Arrays => meter.write_arrays(columns, rows)?,
        Algorithm::Plain => meter.write_pages(columns, rows)?,
        Algorithm::Delimited => delimited::write(fields, rows, meter)?,
        _ => return Err(Error::Unsupported("expected a typed target")),
    };
    if size == 0 {
        return Ok(body);
    }
    let mut out = Vec::with_capacity(body.len() + size);
    for (op, literal) in meter.plan.envelope() {
        if op == Algorithm::Prefix {
            out.extend_from_slice(literal);
        }
    }
    out.extend_from_slice(&body);
    for (op, literal) in meter.plan.envelope().rev() {
        if op == Algorithm::Suffix {
            out.extend_from_slice(literal);
        }
    }
    Ok(out)
}

/// Authenticate the source, decode all rows and evaluate the complete profile.
/// Each operation uses the compiled profile's resource limits.
///
/// # Errors
/// Refuses an unauthorized source or direction, invalid physical file, logical
/// violation, unsupported variant, exhausted budget or cancellation.
pub fn read<P: Interpretation>(
    profile: &P,
    source: Source<'_>,
    require_support: bool,
    stop: &Cancellation,
) -> Result<P::View> {
    let binding = profile.binding();
    read_with(
        shipped(&binding.codec, Direction::Read)?,
        profile,
        source,
        *binding.limits,
        require_support,
        stop,
    )
}

/// Apply an interpretation using the reader selected by the host.
/// # Errors
/// Refuse a mismatched schema, invalid file, failed projection or exhausted budget.
pub fn read_with<P: Interpretation>(
    plan: &Plan,
    profile: &P,
    source: Source<'_>,
    limits: Amounts,
    require_support: bool,
    stop: &Cancellation,
) -> Result<P::View> {
    let binding = profile.binding();
    plan.check_alias(&binding.codec)?;
    let bytes = source.bytes;
    let project = profile.authorize(source, require_support, stop)?;
    let (_, rows) = physical(&binding, stop, plan, limits, |m| {
        decode(Some(binding.columns), bytes, m)
    })?;
    Ok(project(rows)?)
}

/// Emit a self-contained file for the selected profile. Reopen the entire
/// candidate, check exact row identity and evaluate the target contract.
///
/// # Errors
/// Returns an error on unauthorized writes, invalid rows, unsupported features,
/// failed verification, limits or cancellation.
pub fn write(
    profile: &impl Interpretation,
    rows: &[Row],
    require_support: bool,
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    let binding = profile.binding();
    let writer = shipped(&binding.codec, Direction::Write)?;
    let reader = shipped(&binding.codec, Direction::Read)?;
    write_with(
        writer,
        reader,
        profile,
        rows,
        *binding.limits,
        require_support,
        stop,
    )
}

/// Write and reopen an interpreted file with the host's checked directions.
/// # Errors
/// Refuse incompatible plans, invalid cells, changed values or interrupted work.
pub fn write_with(
    writer: &Plan,
    reader: &Plan,
    profile: &impl Interpretation,
    rows: &[Row],
    limits: Amounts,
    require_support: bool,
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    writer.check_reopen(reader)?;
    let binding = profile.binding();
    writer.check_alias(&binding.codec)?;
    physical(&binding, stop, writer, limits, |meter| {
        if !binding.directions.contains(&Direction::Write) {
            return Err(Error::Unsupported("write capability required"));
        }
        let (bytes, check) = meter.verified_table(reader, binding.columns, rows)?;
        profile.verify_rows(check, bytes.len(), require_support, stop)?;
        stop.check()?;
        Ok(bytes)
    })
}

/// Compiled directions for matrices of non-null text columns.
#[derive(Clone, Debug)]
pub struct Matrices(isotrip_format::Directions);

impl Matrices {
    /// Check both traversals of the registered batch stream before an exchange.
    /// # Errors
    /// Refuse another carrier or operation, a non-text schema, or a missing inverse.
    pub fn compile(
        registry: &Registry,
        alias: &Alias,
        spec: std::sync::Arc<isotrip_format::FormatSpec>,
    ) -> std::result::Result<Self, Code> {
        let pair = isotrip_format::Directions::compile(registry, spec)?;
        let reader = pair.reader();
        reader.check_alias(alias)?;
        if reader.terminal() != Algorithm::Arrays || reader.envelope().next().is_some() {
            return Err(Code::Capability);
        }
        reader.require_scalar(isotrip_format::Scalar::Text)?;
        if reader.columns().iter().enumerate().any(|(i, field)| {
            field.nullable || field.kind != Kind::Text || field.name != format!("c{i}")
        }) {
            return Err(Code::Excluded);
        }
        Ok(Self(pair))
    }

    /// The matrix directions of the installed distribution.
    /// # Panics
    /// Panics if the embedded matrix registration is invalid.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "Publication checks the installed directions."
    )]
    pub fn installed() -> &'static Self {
        static PAIR: std::sync::LazyLock<Matrices> = std::sync::LazyLock::new(|| {
            let alias = isotrip_format::matrix_binding();
            let spec = isotrip_format::definition(&alias).expect("the matrix registration exists");
            Matrices::compile(&registry(), &alias, spec.into())
                .expect("the matrix directions compile")
        });
        &PAIR
    }

    /// Read one complete uncompressed Arrow matrix stream under fidelity §N.2.
    ///
    /// # Errors
    /// Rejects malformed streams, mismatched schema, nulls, exceeded limits or cancellation.
    pub fn read(
        &self,
        bytes: &[u8],
        limits: Amounts,
        stop: &Cancellation,
    ) -> Result<Vec<Vec<String>>> {
        let mut meter = Meter::new(limits, stop, self.0.reader())?;
        meter.input(bytes.len())?;
        let result = meter.read_text(bytes)?;
        stop.check()?;
        Ok(result)
    }

    /// Emit and reopen an Arrow matrix stream. An empty matrix has an empty
    /// schema and zero batches.
    ///
    /// # Errors
    /// Rejects ragged or zero-width nonempty input, verification failure,
    /// exceeded limits or cancellation.
    pub fn write(
        &self,
        matrix: &[Vec<String>],
        limits: Amounts,
        stop: &Cancellation,
    ) -> Result<Vec<u8>> {
        stop.check()?;
        let width = matrix.first().map_or(0, Vec::len);
        if !matrix.is_empty() && width == 0 {
            return Err(Error::Invalid("empty matrix row"));
        }
        let mut meter = Meter::new(limits, stop, self.0.writer())?;
        meter.matrix_width(width)?;
        meter.columns(width)?;
        meter.rows(matrix.len(), width)?;
        for row in matrix {
            if row.len() != width {
                return Err(Error::Invalid("ragged matrix"));
            }
            for s in row {
                meter.string(s.len())?;
            }
        }
        let bytes = meter.write_arrays(Columns::Matrix(width), matrix)?;
        meter.verify(&limits);
        meter.use_plan(self.0.reader())?;
        meter.input(bytes.len())?;
        if !meter.matches_text(&bytes, matrix)? {
            return Err(Error::Invalid("matrix comparison failed"));
        }
        stop.check()?;
        Ok(bytes)
    }
}

/// Derive structural columns and decode the input in one bounded pass.
/// # Errors
/// Reject a wrong direction, unsupported storage, corruption or interrupted work.
pub fn describe(
    plan: &Plan,
    bytes: &[u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<(Vec<Field>, Table)> {
    let mut meter = Meter::new(limits, stop, plan)?;
    let table = decode(None, bytes, &mut meter)?;
    stop.check()?;
    Ok(table)
}

/// Read a table under an independently selected schema and a checked reader.
/// # Errors
/// Refuse a mismatched schema, invalid input, exhausted resources or cancellation.
pub fn read_table(
    reader: &Plan,
    fields: &[Field],
    bytes: &[u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Table> {
    let mut meter = Meter::new(limits, stop, reader)?;
    let (_, rows) = decode(Some(fields), bytes, &mut meter)?;
    stop.check()?;
    Ok(rows)
}

/// Emit a typed file and independently reopen it under the same definition.
/// # Errors
/// Refuse incompatible plans, invalid cells, changed values or interrupted work.
pub fn write_table(
    writer: &Plan,
    reader: &Plan,
    fields: &[Field],
    rows: &[Row],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    writer.check_reopen(reader)?;
    let mut meter = Meter::new(limits, stop, writer)?;
    let (bytes, _) = meter.verified_table(reader, fields, rows)?;
    stop.check()?;
    Ok(bytes)
}

/// Byte operations for a host that also installs semantic interpretations.
#[derive(Debug, Clone, Copy)]
pub struct Operations;

impl Error {
    /// Byte position within a malformed metadata block, when the decoder provides one.
    #[must_use]
    pub const fn offset(&self) -> Option<usize> {
        match self {
            Self::Ipc(error) => Some(error.at),
            Self::Parquet(error) => Some(error.offset),
            _ => None,
        }
    }

    /// Report the reason to a host independent of the underlying binary codec.
    #[must_use]
    pub fn code(&self) -> Code {
        match self {
            Self::Cancelled(Interrupt::Cancelled) => Code::Cancel,
            Self::Cancelled(_) | Self::Limit(_) => Code::Limit,
            Self::Contract(code) => *code,
            Self::Profile(error) => error.code,
            Self::Excluded(..) => Code::Excluded,
            Self::Unsupported(_) | Self::Annotation(_) => Code::Capability,
            Self::Parquet(e) if matches!(e.kind, PageFault::Allowance | PageFault::Depth) => {
                Code::Limit
            }
            Self::Ipc(e) if e.kind == ArrayFault::Depth => Code::Limit,
            _ => Code::Type,
        }
    }
}

impl isotrip_format::Tables for Operations {
    fn read(
        &self,
        reader: &Plan,
        columns: &[Field],
        bytes: &[u8],
        limits: Amounts,
        stop: &Cancellation,
    ) -> std::result::Result<Table, Code> {
        read_table(reader, columns, bytes, limits, stop).map_err(|e| e.code())
    }

    fn write(
        &self,
        pair: &isotrip_format::Directions,
        columns: &[Field],
        rows: &[Row],
        limits: Amounts,
        stop: &Cancellation,
    ) -> std::result::Result<Vec<u8>, Code> {
        write_table(pair.writer(), pair.reader(), columns, rows, limits, stop).map_err(|e| e.code())
    }
}

#[cfg(test)]
mod tests;
