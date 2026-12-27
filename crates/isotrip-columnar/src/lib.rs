// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile language 1 physical bindings and the separate Arrow matrix route.
//! Both directions use uncompressed IPC V5 or PLAIN Parquet data pages.

mod ipc;
mod parquet;

pub use ipc::{Fault as IpcFault, Refusal as IpcRefusal};
pub use parquet::{
    Annotation as ParquetAnnotation, Refusal as ParquetRefusal, RefusalKind as ParquetFault,
    Union as ParquetUnion,
};

use isotrip_core::{Cancellation, Interrupt};
use isotrip_profile::{
    Amounts, Binding, Cell, Code, Codec, Direction, Field, Kind, Location, Phase, Profile,
    Projection, Quantity, Row, Source, Table,
};
use std::borrow::Cow;

/// Directions offered by the uncompressed IPC V5 and Parquet V1 PLAIN
/// adapters. Pass only authorized entries to [`Profile::compile`].
pub const BINDINGS: [Binding; 4] = [
    Binding {
        codec: Codec::ArrowIpc,
        direction: Direction::Read,
    },
    Binding {
        codec: Codec::ArrowIpc,
        direction: Direction::Write,
    },
    Binding {
        codec: Codec::Parquet,
        direction: Direction::Read,
    },
    Binding {
        codec: Codec::Parquet,
        direction: Direction::Write,
    },
];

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
    Annotation(Box<ParquetAnnotation>),
    /// `FlatBuffers` message decoding failure. The offset of the refusal counts
    /// octets from the start of the metadata of the message that was being
    /// read, not from the start of the stream.
    Ipc(ipc::Refusal),
    /// Compact Thrift metadata failure. The offset of the refusal counts
    /// bytes from the start of the footer, or of the page header, that was
    /// being read, or the bytes of it that were written.
    Parquet(ParquetRefusal),
    /// Invalid string in a value buffer.
    Utf8(std::str::Utf8Error),
    /// Binding, source digest or semantic refusal.
    Profile(Box<isotrip_profile::Error>),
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
impl From<ParquetRefusal> for Error {
    fn from(value: ParquetRefusal) -> Self {
        Self::Parquet(value)
    }
}
impl From<std::str::Utf8Error> for Error {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Utf8(value)
    }
}
impl From<Box<isotrip_profile::Error>> for Error {
    fn from(value: Box<isotrip_profile::Error>) -> Self {
        Self::Profile(value)
    }
}

impl From<isotrip_profile::Error> for Error {
    fn from(e: isotrip_profile::Error) -> Self {
        Self::Profile(Box::new(e))
    }
}

type Result<T> = std::result::Result<T, Error>;

fn ensure(valid: bool, reason: &'static str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(Error::Invalid(reason))
    }
}

fn size(value: impl TryInto<usize>) -> Result<usize> {
    value
        .try_into()
        .map_err(|_range| Error::Invalid("negative or oversized count"))
}

fn short(value: usize) -> Result<i32> {
    i32::try_from(value).map_err(|_range| Error::Limit(Quantity::Scratch))
}

fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Result<&'a [u8]> {
    let (head, tail) = bytes
        .split_at_checked(count)
        .ok_or(Error::Invalid("truncated field"))?;
    *bytes = tail;
    Ok(head)
}

fn word<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N]> {
    take(bytes, N)?
        .try_into()
        .map_err(|_length| Error::Invalid("invalid word"))
}

fn number(bytes: &mut &[u8]) -> Result<usize> {
    size(i32::from_le_bytes(word(bytes)?))
}

struct Meter<'a> {
    left: Amounts,
    stop: &'a Cancellation,
    at: Location,
}

impl<'a> Meter<'a> {
    fn new(mut limits: Amounts, stop: &'a Cancellation) -> Result<Self> {
        stop.check()?;
        limits[Quantity::Scratch] = limits[Quantity::Scratch].min(i32::MAX as usize);
        limits[Quantity::Product] = limits[Quantity::Product].min(i32::MAX as usize);
        Ok(Self {
            left: limits,
            stop,
            at: Location::default(),
        })
    }

    fn charge(&mut self, key: Quantity, n: usize) -> Result<()> {
        self.stop.check()?;
        self.left[key] = self.left[key].checked_sub(n).ok_or(Error::Limit(key))?;
        Ok(())
    }

    fn verify(&mut self, limits: &Amounts) {
        self.at = Location::default();
        self.left[Quantity::Scratch] = limits[Quantity::Scratch].min(i32::MAX as usize);
    }

    fn input(&mut self, n: usize) -> Result<()> {
        short(n)?;
        self.charge(Quantity::Input, n)?;
        self.charge(Quantity::Decoded, n)
    }

    fn columns(&mut self, n: usize) -> Result<()> {
        short(n)?;
        if n > self.left[Quantity::Fields] {
            return Err(Error::Limit(Quantity::Fields));
        }
        self.charge(Quantity::Scratch, n.saturating_mul(1024))
    }

    fn rows(&mut self, n: usize, width: usize) -> Result<()> {
        short(n)?;
        self.charge(Quantity::Rows, n)?;
        self.charge(Quantity::Scratch, n.saturating_mul(32))?;
        self.cells(
            n.checked_mul(width)
                .ok_or(Error::Limit(Quantity::Scratch))?,
        )
    }

    fn cells(&mut self, n: usize) -> Result<()> {
        short(n)?;
        self.charge(Quantity::Cells, n)?;
        self.charge(Quantity::Scratch, n.saturating_mul(96))
    }

    fn string(&mut self, n: usize) -> Result<()> {
        short(n)?;
        self.charge(Quantity::Text, n)?;
        self.charge(Quantity::Scratch, n.saturating_mul(4))
    }

    fn text(&mut self, bytes: &[u8]) -> Result<String> {
        self.string(bytes.len())?;
        Ok(std::str::from_utf8(bytes)?.to_owned())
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

    fn iter(self) -> impl Iterator<Item = Column<'a>> {
        (0..self.len()).map(move |i| match self {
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
        })
    }
}

fn validate(columns: Columns<'_>, table: &[Row], meter: &mut Meter<'_>) -> Result<()> {
    meter.columns(columns.len())?;
    meter.rows(table.len(), columns.len())?;
    for (i, row) in table.iter().enumerate() {
        meter.at.row = Some(i);
        meter.stop.check()?;
        ensure(row.len() == columns.len(), "wrong row width")?;
    }
    for (i, column) in columns.iter().enumerate() {
        meter.at.field = Some(i);
        meter.at.row = None;
        meter.string(column.name.len())?;
        for (r, row) in table.iter().enumerate() {
            meter.at.row = Some(r);
            meter.stop.check()?;
            match (&row[i], column.kind) {
                (Cell::Null, _) if column.nullable => (),
                (Cell::Text(s), Kind::Text | Kind::Enum(_)) => meter.string(s.len())?,
                (Cell::Utc(_), Kind::Utc) | (Cell::Scaled(_), Kind::Scaled { .. }) => (),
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

fn contextual(profile: &Profile, mut at: Location, error: Error) -> Error {
    let (code, reason) = match &error {
        Error::Profile(_) => return error,
        Error::Invalid(reason) => (Code::Type, *reason),
        Error::Unsupported(reason) => (Code::Capability, *reason),
        Error::Annotation(_) => (Code::Capability, "unknown Parquet annotation"),
        Error::Limit(key) => {
            at.limit = Some(*key);
            (Code::Limit, "physical limit")
        }
        Error::Cancelled(_) => (Code::Cancel, "cancelled"),
        Error::Parquet(e) if e.kind == ParquetFault::Allowance => {
            at.limit = Some(Quantity::Scratch);
            (Code::Limit, "Thrift allocation limit")
        }
        Error::Ipc(_) | Error::Utf8(_) | Error::Parquet(_) => {
            (Code::Type, "malformed physical payload")
        }
    };
    let Some(root) = profile.closure().last() else {
        return error;
    };
    isotrip_profile::Error {
        code,
        phase: if code == Code::Capability {
            Phase::Capability
        } else {
            Phase::Admission
        },
        pin: std::sync::Arc::new(root.pin.clone()),
        location: Box::new(at),
        reason,
        source: Some(Box::new(error)),
    }
    .into()
}

fn physical<T>(
    profile: &Profile,
    stop: &Cancellation,
    f: impl FnOnce(&mut Meter<'_>) -> Result<T>,
) -> Result<T> {
    let mut meter = Meter::new(*profile.limits(), stop)
        .map_err(|e| contextual(profile, Location::default(), e))?;
    f(&mut meter).map_err(|e| contextual(profile, meter.at, e))
}

fn decode(profile: &Profile, bytes: &[u8], meter: &mut Meter<'_>) -> Result<Table> {
    meter.input(bytes.len())?;
    let fields = profile.fields();
    match profile.codec() {
        Codec::ArrowIpc => ipc::read(bytes, Some(fields), meter),
        Codec::Parquet => parquet::read(bytes, fields, meter),
    }
}

/// Authenticate the source, decode all rows and evaluate the complete profile.
/// Each operation uses the compiled profile's resource limits.
///
/// # Errors
/// Refuses an unauthorized source or direction, invalid physical file, logical
/// violation, unsupported variant, exhausted budget or cancellation.
pub fn read(
    profile: &Profile,
    source: Source<'_>,
    require_support: bool,
    stop: &Cancellation,
) -> Result<Projection> {
    let opened = profile.open(source, stop)?;
    let bytes = opened.bytes();
    let rows = physical(profile, stop, |m| decode(profile, bytes, m))?;
    let n = bytes.len();
    Ok(opened.project(rows, n, require_support)?)
}

/// Emit a self-contained file for the selected profile. Reopen the entire
/// candidate, check exact row identity and evaluate the target contract.
///
/// # Errors
/// Returns an error on unauthorized writes, invalid rows, unsupported features,
/// failed verification, limits or cancellation.
pub fn write(
    profile: &Profile,
    rows: &[Row],
    require_support: bool,
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    physical(profile, stop, |meter| {
        if !profile.directions().contains(&Direction::Write) {
            return Err(Error::Unsupported("write capability required"));
        }
        let columns = Columns::Profile(profile.fields());
        validate(columns, rows, meter)?;
        meter.at = Location::default();
        let bytes = match profile.codec() {
            Codec::ArrowIpc => ipc::write(columns, rows, meter)?,
            Codec::Parquet => parquet::write(columns, rows, meter)?,
        };
        meter.verify(profile.limits());
        let check = decode(profile, &bytes, meter)?;
        ensure(check == rows, "physical round trip changed a value")?;
        profile.validate_output(check, bytes.len(), require_support, stop)?;
        stop.check()?;
        Ok(bytes)
    })
}

/// Read one complete uncompressed Arrow matrix stream under fidelity §N.2.
///
/// # Errors
/// Rejects malformed streams, mismatched schema, nulls, exceeded limits or cancellation.
pub fn read_matrix(bytes: &[u8], limits: Amounts, stop: &Cancellation) -> Result<Vec<Vec<String>>> {
    let mut meter = Meter::new(limits, stop)?;
    meter.input(bytes.len())?;
    let result = ipc::read(bytes, None, &mut meter)?
        .into_iter()
        .map(|row| {
            stop.check()?;
            row.into_iter()
                .map(|cell| match cell {
                    Cell::Text(s) => Ok(s),
                    _ => Err(Error::Invalid("non-string matrix element")),
                })
                .collect()
        })
        .collect::<Result<Vec<_>>>()?;
    stop.check()?;
    Ok(result)
}

/// Emit and reopen an Arrow matrix stream. An empty matrix has an empty
/// schema and zero batches.
///
/// # Errors
/// Rejects ragged or zero-width nonempty input, verification failure,
/// exceeded limits or cancellation.
pub fn write_matrix(
    matrix: &[Vec<String>],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    stop.check()?;
    let width = matrix.first().map_or(0, Vec::len);
    ensure(matrix.is_empty() || width > 0, "empty matrix row")?;
    let mut meter = Meter::new(limits, stop)?;
    meter.columns(width)?;
    meter.rows(matrix.len(), width)?;
    for row in matrix {
        ensure(row.len() == width, "ragged matrix")?;
        for s in row {
            meter.string(s.len())?;
        }
    }
    let bytes = ipc::write_matrix(width, matrix, &mut meter)?;
    meter.verify(&limits);
    meter.input(bytes.len())?;
    let reopened = ipc::read(&bytes, None, &mut meter)?;
    ensure(
        reopened.len() == matrix.len()
            && reopened.iter().zip(matrix).all(|(cells, row)| {
                cells.len() == row.len()
                    && cells
                        .iter()
                        .zip(row)
                        .all(|(cell, s)| matches!(cell, Cell::Text(text) if text==s))
            }),
        "matrix comparison failed",
    )?;
    stop.check()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;

/// Read a self-describing Parquet file using the supported physical types.
/// The inferred bindings carry no externally asserted semantic authority.
/// # Errors
/// Reject invalid schemas, unsupported types, invalid pages and exhausted budgets.
pub fn read_parquet(
    bytes: &[u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<(Vec<Field>, Table)> {
    let mut meter = Meter::new(limits, stop)?;
    meter.input(bytes.len())?;
    let fields = parquet::infer(bytes, &mut meter)?;
    let table = parquet::read(bytes, &fields, &mut meter)?;
    stop.check()?;
    Ok((fields, table))
}
