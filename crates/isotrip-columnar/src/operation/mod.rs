// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Byte operations and their borrowed inputs and outputs. The caller owns
//! the account, the stop request, the schema interpretation and the rows.

pub(crate) mod ipc;
pub(crate) mod parquet;
pub(crate) mod records;

use std::borrow::Cow;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Quantity {
    Work,
    Product,
    Scratch,
    Depth,
    Fields,
    Cells,
    Rows,
    Text,
}

#[derive(Debug)]
pub(crate) enum Cost {
    Limit(Quantity),
    Cancelled,
}

pub(crate) type Charge = std::result::Result<(), Cost>;

/// The account is shared with the caller, including nested schema reads.
pub(crate) trait Budget {
    fn check(&self) -> Charge;
    fn spend(&mut self, key: Quantity, n: usize) -> Charge;
    fn left(&self, key: Quantity) -> usize;
    fn release(&mut self, scratch: usize);
    fn field(&mut self, index: Option<usize>);
    fn row(&mut self, index: Option<usize>);

    fn reserve(&mut self, count: usize, size: usize) -> Charge {
        let bytes = count
            .checked_mul(size)
            .ok_or(Cost::Limit(Quantity::Scratch))?;
        self.spend(Quantity::Scratch, bytes)
    }

    fn columns(&mut self, n: usize) -> Charge {
        short(n)?;
        if n > self.left(Quantity::Fields) {
            return Err(Cost::Limit(Quantity::Fields));
        }
        self.reserve(n, 1024)
    }

    fn rows(&mut self, n: usize, width: usize) -> Charge {
        short(n)?;
        self.spend(Quantity::Rows, n)?;
        self.reserve(n, 32)?;
        self.cells(n.checked_mul(width).ok_or(Cost::Limit(Quantity::Scratch))?)
    }

    fn cells(&mut self, n: usize) -> Charge {
        short(n)?;
        self.spend(Quantity::Cells, n)?;
        self.reserve(n, 96)
    }

    fn string(&mut self, n: usize) -> Charge {
        short(n)?;
        self.spend(Quantity::Text, n)?;
        self.reserve(n, 4)
    }

    fn text<'a>(&mut self, bytes: &'a [u8]) -> Result<&'a str> {
        self.string(bytes.len())?;
        Ok(std::str::from_utf8(bytes)?)
    }
}

/// A well-formed construct for which this traversal has no implementation.
/// The caller decides whether it excluded that construct.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Feature {
    Protected,
    External,
    Index,
    ColumnMetadata,
    Checksum,
    Dictionary,
    Compression,
    Extension,
    EarlierVersion,
    ImplicitEnd,
    BigEndian,
    SchemaFeatures,
    ValueEncoding,
    LevelEncoding,
    BufferGap,
    OffsetBase,
    EmptyBatchSchema,
    ChunkGap,
    PagePadding,
    FieldType,
    ListChild,
    TimeZone,
    TimeResolution,
    DecimalStorage,
    PageKind,
    ChunkOrder,
    Repeated,
    LegacyFrame,
    NegativeScale,
    ExcessScale,
    FieldIdentity,
    EmptyPageSchema,
    FinalRecord,
}

#[derive(Debug)]
pub(crate) enum Error {
    Cost(Cost),
    Invalid(&'static str),
    Unsupported(Feature, &'static str),
    Rejected(&'static str),
    Annotation(Box<parquet::Annotation>),
    Ipc(ipc::Refusal),
    Parquet(parquet::Refusal),
    Utf8(std::str::Utf8Error),
    Overflow,
    Conflict,
}

impl From<Cost> for Error {
    fn from(value: Cost) -> Self {
        Self::Cost(value)
    }
}

impl From<ipc::Refusal> for Error {
    fn from(value: ipc::Refusal) -> Self {
        Self::Ipc(value)
    }
}

impl From<parquet::Refusal> for Error {
    fn from(value: parquet::Refusal) -> Self {
        Self::Parquet(value)
    }
}

impl From<std::str::Utf8Error> for Error {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Utf8(value)
    }
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Epoch {
    Milliseconds,
    Microseconds,
}

#[derive(Clone, Copy)]
pub(crate) enum Zone<'a> {
    Named(Option<&'a str>),
    Adjusted(bool),
}

/// Physical facts, before interpretation by the caller.
pub(crate) enum Physical<'a> {
    Text,
    Decimal {
        precision: i32,
        scale: i32,
        bits: i32,
        array: bool,
    },
    Timestamp {
        epoch: Option<Epoch>,
        zone: Zone<'a>,
    },
    List,
}

#[derive(Clone, Copy)]
pub(crate) enum Page {
    V1,
    V2,
}

/// Admission callbacks run at the first observation of each construct.
pub(crate) trait Visitor: Budget {
    type Type;
    fn interpret(&self, physical: Physical<'_>) -> Result<Self::Type>;
    fn list_names(&self, group: Option<&str>, element: Option<&str>) -> Result<()>;
    fn metadata(&self) -> Result<()>;
    fn embedded(&self) -> Result<()>;
    fn implicit_end(&self) -> Result<()>;
    fn page(&self, page: Page) -> Result<()>;
    fn version(&self, version: u8) -> Result<()>;
    fn legacy(&self, present: bool, missing: bool) -> Result<()>;
}

/// Shape used to read and write columns after admission.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Scaled { scale: u8 },
    Utc,
    List,
}

pub(crate) struct Column<'a> {
    pub(crate) name: Cow<'a, str>,
    pub(crate) nullable: bool,
    pub(crate) kind: Kind,
}

pub(crate) trait Columns {
    fn len(&self) -> usize;
    fn column(&self, index: usize) -> Column<'_>;
    fn shape(&self, index: usize) -> (Kind, bool);
    fn iter(&self) -> impl Iterator<Item = Column<'_>> {
        (0..self.len()).map(|i| self.column(i))
    }
}

/// For a list the reader supplies a capacity hint followed by its elements.
/// The writer borrows the entire list. The reader reports ticks,
/// and the writer accepts milliseconds and requests their exact encoding.
pub(crate) enum Value<'a, L> {
    Null,
    Text(&'a str),
    Scaled(i32),
    Instant(i64),
    List(L),
}

pub(crate) trait Source {
    fn value(&self, index: usize) -> Value<'_, &[Option<String>]>;
}

pub(crate) trait Sink {
    fn reserve_rows(&mut self, n: usize);
    fn grow(&mut self, end: usize, width: usize);
    fn push(&mut self, row: usize, field: usize, value: Value<'_, usize>) -> Result<()>;
    fn element(&mut self, row: usize, field: usize, text: Option<&str>) -> Result<()>;
}

/// The writer converts instants only when it reaches the value.
pub(crate) trait EncodeTime: Budget {
    fn ticks(&self, millis: i64) -> Result<i64>;
}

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

pub(crate) fn short(value: usize) -> std::result::Result<i32, Cost> {
    i32::try_from(value).map_err(|_range| Cost::Limit(Quantity::Scratch))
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

pub(crate) fn number(bytes: &mut &[u8]) -> Result<usize> {
    size(i32::from_le_bytes(word(bytes)?))
}

fn check_precision(precision: i32, bits: i32) -> Result<()> {
    ensure(precision > 0, "invalid decimal precision")?;
    let max = match bits {
        32 => 9,
        64 => 18,
        128 => 38,
        256 => 76,
        _ => return Err(Error::Invalid("decimal width")),
    };
    ensure(precision <= max, "decimal precision exceeds its width")
}
