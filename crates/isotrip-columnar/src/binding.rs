// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Translate definitions into physical operands and borrowed events into
//! model values. A nested schema keeps the page reader's account and pin.

use crate::operation::{
    self as op, Budget, Cost, Error as Fault, Physical, Value, Visitor, ipc, parquet,
};
use crate::{Cell, Columns, Epoch, Error, Field, Kind, Meter, Quantity, Result, Row, Table};
use isotrip_core::Interrupt;
use isotrip_format::{Algorithm, Code, Disposition, Feature, Leaf, Scalar, Zone};

impl From<op::Quantity> for Quantity {
    fn from(key: op::Quantity) -> Self {
        match key {
            op::Quantity::Work => Self::Work,
            op::Quantity::Product => Self::Product,
            op::Quantity::Scratch => Self::Scratch,
            op::Quantity::Depth => Self::Depth,
            op::Quantity::Fields => Self::Fields,
            op::Quantity::Cells => Self::Cells,
            op::Quantity::Rows => Self::Rows,
            op::Quantity::Text => Self::Text,
        }
    }
}

impl From<op::Feature> for Feature {
    fn from(feature: op::Feature) -> Self {
        match feature {
            op::Feature::Protected => Self::Protected,
            op::Feature::External => Self::External,
            op::Feature::Index => Self::Index,
            op::Feature::ColumnMetadata => Self::ColumnMetadata,
            op::Feature::Checksum => Self::Checksum,
            op::Feature::Dictionary => Self::Dictionary,
            op::Feature::Compression => Self::Compression,
            op::Feature::Extension => Self::Extension,
            op::Feature::ImplicitEnd => Self::ImplicitEnd,
            op::Feature::EarlierVersion => Self::EarlierVersion,
            op::Feature::BigEndian => Self::BigEndian,
            op::Feature::SchemaFeatures => Self::SchemaFeatures,
            op::Feature::ValueEncoding => Self::ValueEncoding,
            op::Feature::LevelEncoding => Self::LevelEncoding,
            op::Feature::BufferGap => Self::BufferGap,
            op::Feature::OffsetBase => Self::OffsetBase,
            op::Feature::EmptyBatchSchema => Self::EmptyBatchSchema,
            op::Feature::ChunkGap => Self::ChunkGap,
            op::Feature::PagePadding => Self::PagePadding,
            op::Feature::FieldType => Self::FieldType,
            op::Feature::ListChild => Self::ListChild,
            op::Feature::TimeZone => Self::TimeZone,
            op::Feature::TimeResolution => Self::TimeResolution,
            op::Feature::DecimalStorage => Self::DecimalStorage,
            op::Feature::PageKind => Self::PageKind,
            op::Feature::ChunkOrder => Self::ChunkOrder,
            op::Feature::Repeated => Self::Repeated,
            op::Feature::LegacyFrame => Self::LegacyFrame,
            op::Feature::NegativeScale => Self::NegativeScale,
            op::Feature::ExcessScale => Self::ExcessScale,
            op::Feature::FieldIdentity => Self::FieldIdentity,
            op::Feature::EmptyPageSchema => Self::EmptyPageSchema,
        }
    }
}

impl From<Cost> for Error {
    fn from(cost: Cost) -> Self {
        match cost {
            Cost::Cancelled => Self::Cancelled(Interrupt::Cancelled),
            Cost::Limit(key) => Self::Limit(key.into()),
        }
    }
}

impl Meter<'_> {
    pub(super) fn refusal(&self, fault: Fault) -> Error {
        match fault {
            Fault::Invalid(reason) => Error::Invalid(reason),
            Fault::Cost(cost) => cost.into(),
            Fault::Ipc(e) => Error::Ipc(e),
            Fault::Parquet(e) => Error::Parquet(e),
            Fault::Utf8(e) => Error::Utf8(e),
            Fault::Unsupported(f, reason) => self.unavailable(f.into(), reason),
            Fault::Rejected(reason) => self.excluded(reason),
            Fault::Annotation(annotation) => {
                match self.unavailable(Feature::Annotation, "unrecognized schema annotation") {
                    Error::Unsupported(_) => Error::Annotation(annotation),
                    other => other,
                }
            }
            Fault::Overflow => Error::Contract(Code::Type),
            Fault::Conflict => Error::Contract(Code::Conflict),
        }
    }
}

impl Budget for Meter<'_> {
    fn check(&self) -> op::Charge {
        self.stop.check().map_err(|_stop| Cost::Cancelled)
    }

    fn spend(&mut self, key: op::Quantity, n: usize) -> op::Charge {
        self.check()?;
        self.left
            .spend(key.into(), n)
            .map_err(|_exhausted| Cost::Limit(key))
    }

    fn left(&self, key: op::Quantity) -> usize {
        self.left[Quantity::from(key)]
    }

    fn release(&mut self, scratch: usize) {
        self.left
            .set(Quantity::Scratch, self.left[Quantity::Scratch] + scratch);
    }

    fn field(&mut self, index: Option<usize>) {
        self.at.field = index;
    }

    fn row(&mut self, index: Option<usize>) {
        self.at.row = index;
    }
}

impl op::EncodeTime for Meter<'_> {
    fn ticks(&self, millis: i64) -> op::Result<i64> {
        self.binding
            .epoch
            .write(millis)
            .map_err(|_range| Fault::Overflow)
    }
}

impl Meter<'_> {
    fn decimal(&self, precision: i32, scale: i32, bits: i32, array: bool) -> op::Result<Kind> {
        let width = if array {
            if self.binding.pages.is_some()
                && (precision != i32::from(self.binding.precision)
                    || !(0..=precision).contains(&scale))
            {
                return Err(Fault::Invalid(
                    "embedded decimal contradicts the page schema",
                ));
            }
            self.binding.array_decimal
        } else {
            match self.binding.pages.as_ref().map(|p| p.decimal) {
                Some(Leaf::I32) => isotrip_format::Width::I32,
                Some(Leaf::I64) => isotrip_format::Width::I64,
                _ => return Err(Fault::Conflict),
            }
        };
        if scale < 0 {
            return Err(Fault::Unsupported(
                op::Feature::NegativeScale,
                "negative decimal scale",
            ));
        }
        if scale > precision {
            return Err(Fault::Unsupported(
                op::Feature::ExcessScale,
                "decimal scale above coefficient precision",
            ));
        }
        if bits == 256 {
            return Err(Fault::Unsupported(
                op::Feature::DecimalStorage,
                "decimal width",
            ));
        }
        if precision != i32::from(self.binding.precision) || bits != 8 * i32::from(width.bytes()) {
            return Err(Fault::Rejected("decimal layout differs from the binding"));
        }
        self.plan.decimal(scale).map_err(|_invalid| Fault::Conflict)
    }
}

impl Visitor for Meter<'_> {
    type Type = Kind;

    fn interpret(&self, physical: Physical<'_>) -> op::Result<Kind> {
        let (scalar, kind) = match physical {
            Physical::Text => (Scalar::Text, Kind::Text),
            Physical::List => (Scalar::TextList, Kind::List),
            Physical::Timestamp { epoch, zone } => {
                match zone {
                    op::Zone::Named(Some(zone)) if zone == self.binding.zone.name() => (),
                    op::Zone::Named(Some(zone)) if Zone::ALL.iter().any(|z| z.name() == zone) => {
                        return Err(Fault::Rejected("UTC spelling differs from the binding"));
                    }
                    op::Zone::Adjusted(adjusted)
                        if self
                            .binding
                            .pages
                            .as_ref()
                            .is_some_and(|p| adjusted == p.adjusted_to_utc) => {}
                    _ => {
                        return Err(Fault::Unsupported(
                            op::Feature::TimeZone,
                            "non-UTC timestamp",
                        ));
                    }
                }
                let epoch = epoch.ok_or(Fault::Unsupported(
                    op::Feature::TimeResolution,
                    "timestamp resolution",
                ))?;
                if epoch != self.binding.epoch.into() {
                    return Err(Fault::Rejected("timestamp unit differs from the binding"));
                }
                (Scalar::Milliseconds, Kind::Utc)
            }
            Physical::Decimal {
                precision,
                scale,
                bits,
                array,
            } => (
                Scalar::Decimal,
                self.decimal(precision, scale, bits, array)?,
            ),
        };
        // A tree is stored as text. The admission of the columns tells them apart.
        let tree = scalar == Scalar::Text && self.plan.require_scalar(Scalar::Tree).is_ok();
        if !tree {
            self.plan
                .require_scalar(scalar)
                .map_err(|_excluded| Fault::Rejected("scalar operation excluded by definition"))?;
        }
        Ok(kind)
    }

    fn list_names(&self, group: Option<&str>, element: Option<&str>) -> op::Result<()> {
        let child = element == Some(&self.binding.element);
        match group {
            Some(name)
                if !child
                    || self
                        .binding
                        .pages
                        .as_ref()
                        .is_none_or(|p| name != p.repeated) =>
            {
                Err(Fault::Rejected("list layout differs from the binding"))
            }
            None if !child => Err(Fault::Rejected(
                "list element name differs from the binding",
            )),
            _ => Ok(()),
        }
    }

    fn metadata(&self) -> op::Result<()> {
        if self.binding.metadata == Disposition::Refuse {
            return Err(Fault::Rejected("undeclared metadata"));
        }
        Ok(())
    }

    fn embedded(&self) -> op::Result<()> {
        match self.binding.embedded {
            Disposition::Read => Ok(()),
            Disposition::Refuse => Err(Fault::Rejected("embedded schema excluded")),
            Disposition::Skip => Err(Fault::Conflict),
        }
    }

    fn implicit_end(&self) -> op::Result<()> {
        match self.plan.feature(Feature::ImplicitEnd) {
            Ok(Algorithm::BoundaryEnd) => Ok(()),
            Err(Code::Excluded) => Err(Fault::Rejected("stream ends without a marker")),
            Err(Code::Capability) => Err(Fault::Unsupported(
                op::Feature::ImplicitEnd,
                "stream ends without a marker",
            )),
            _ => Err(Fault::Conflict),
        }
    }

    fn page(&self, page: op::Page) -> op::Result<()> {
        let levels = match page {
            op::Page::V1 => Algorithm::LevelsV1,
            op::Page::V2 => Algorithm::LevelsV2,
        };
        if !self.binding.read.contains(&levels) {
            return Err(Fault::Rejected("data page version excluded by definition"));
        }
        Ok(())
    }

    fn version(&self, version: u8) -> op::Result<()> {
        if !self
            .binding
            .pages
            .as_ref()
            .is_some_and(|p| p.versions.contains(&version))
        {
            return Err(Fault::Rejected("file metadata version"));
        }
        Ok(())
    }

    fn legacy(&self, present: bool, missing: bool) -> op::Result<()> {
        match self.binding.pages.as_ref().ok_or(Fault::Conflict)?.legacy {
            Disposition::Refuse if present => Err(Fault::Rejected("legacy annotation")),
            Disposition::Read if missing => Err(Fault::Rejected("required legacy annotation")),
            _ => Ok(()),
        }
    }
}

impl From<Epoch> for op::Epoch {
    fn from(epoch: Epoch) -> Self {
        match epoch {
            Epoch::Milliseconds => Self::Milliseconds,
            Epoch::Microseconds => Self::Microseconds,
        }
    }
}

impl From<&Kind> for op::Kind {
    fn from(kind: &Kind) -> Self {
        match kind {
            Kind::Text | Kind::Enum(_) | Kind::Tree(_) => Self::Text,
            Kind::List => Self::List,
            Kind::Utc | Kind::Instant => Self::Utc,
            Kind::Scaled { scale, .. } => Self::Scaled { scale: *scale },
        }
    }
}

impl op::Columns for Columns<'_> {
    fn len(&self) -> usize {
        (*self).len()
    }

    fn column(&self, i: usize) -> op::Column<'_> {
        let col = (*self).column(i);
        op::Column {
            name: col.name,
            nullable: col.nullable,
            kind: col.kind.into(),
        }
    }

    fn shape(&self, i: usize) -> (op::Kind, bool) {
        match *self {
            Columns::Profile(fields) => ((&fields[i].kind).into(), fields[i].nullable),
            Columns::Matrix(_) => (op::Kind::Text, false),
        }
    }
}

impl op::Source for Row {
    fn value(&self, index: usize) -> Value<'_, &[Option<String>]> {
        match &self[index] {
            Cell::Null => Value::Null,
            Cell::Text(s) => Value::Text(s),
            Cell::Utc(n) => Value::Instant(*n),
            Cell::Scaled(n) => Value::Scaled(*n),
            Cell::List(items) => Value::List(items),
        }
    }
}

impl op::Source for Vec<String> {
    fn value(&self, index: usize) -> Value<'_, &[Option<String>]> {
        Value::Text(&self[index])
    }
}

/// How one stored value becomes one cell of a table.
trait Cells {
    type Cell;
    fn cell(&self, value: Value<'_, usize>) -> op::Result<Self::Cell>;
    fn element(&self, cell: &mut Self::Cell, text: Option<&str>) -> op::Result<()>;
}

impl Cells for Epoch {
    type Cell = Cell;

    #[inline]
    fn cell(&self, value: Value<'_, usize>) -> op::Result<Cell> {
        Ok(match value {
            Value::Null => Cell::Null,
            Value::Text(text) => Cell::Text(text.to_owned()),
            Value::Scaled(v) => Cell::Scaled(v),
            Value::Instant(ticks) => Cell::Utc(self.read(ticks).map_err(|_remainder| {
                Fault::Unsupported(op::Feature::TimeResolution, "instant between milliseconds")
            })?),
            Value::List(capacity) => Cell::List(Vec::with_capacity(capacity)),
        })
    }

    fn element(&self, cell: &mut Cell, text: Option<&str>) -> op::Result<()> {
        let Cell::List(values) = cell else {
            return Err(Fault::Invalid("orphan repeated element"));
        };
        values.push(text.map(str::to_owned));
        Ok(())
    }
}

/// The cells of a matrix, which holds text alone.
struct Texts;

impl Cells for Texts {
    type Cell = String;

    fn cell(&self, value: Value<'_, usize>) -> op::Result<String> {
        match value {
            Value::Text(text) => Ok(text.to_owned()),
            _ => Err(Fault::Invalid("non-string matrix element")),
        }
    }

    fn element(&self, _cell: &mut String, _text: Option<&str>) -> op::Result<()> {
        Err(Fault::Invalid("orphan repeated element"))
    }
}

struct Rows<C: Cells> {
    table: Vec<Vec<C::Cell>>,
    cells: C,
}

impl<C: Cells> op::Sink for Rows<C> {
    fn reserve_rows(&mut self, n: usize) {
        self.table.reserve(n);
    }

    fn grow(&mut self, end: usize, width: usize) {
        if self.table.len() < end {
            self.table
                .extend((self.table.len()..end).map(|_| Vec::with_capacity(width)));
        }
    }

    fn push(&mut self, row: usize, field: usize, value: Value<'_, usize>) -> op::Result<()> {
        let row = &mut self.table[row];
        if row.len() != field {
            return Err(Fault::Invalid("column order"));
        }
        row.push(self.cells.cell(value)?);
        Ok(())
    }

    fn element(&mut self, row: usize, field: usize, text: Option<&str>) -> op::Result<()> {
        let cell = self.table[row]
            .get_mut(field)
            .ok_or(Fault::Invalid("orphan repeated element"))?;
        self.cells.element(cell, text)
    }
}

fn compare(columns: Columns<'_>, field: &ipc::Field<'_, Kind>) -> op::Result<()> {
    let col = columns.column(field.index);
    if field.name != Some(col.name.as_ref()) || field.nullable != col.nullable {
        return Err(Fault::Invalid("IPC field name or nullability"));
    }
    let agrees = match (&field.kind, col.kind) {
        (Kind::Text, Kind::Enum(_) | Kind::Tree(_)) | (Kind::Utc, Kind::Instant) => true,
        (
            Kind::Scaled { scale, .. },
            Kind::Scaled {
                scale: expected, ..
            },
        ) => scale == expected,
        (actual, expected) => actual == expected,
    };
    if !agrees {
        return Err(Fault::Invalid("column contradicts the declared schema"));
    }
    Ok(())
}

impl<'a> Meter<'a> {
    fn output(&self) -> Rows<Epoch> {
        Rows {
            table: Vec::new(),
            cells: self.binding.epoch,
        }
    }

    fn page_layout(&self, rows: usize) -> Result<parquet::Layout<'a>> {
        let pages = self.pages()?;
        let decimal = match pages.decimal {
            Leaf::I32 => parquet::Coefficient::I32,
            Leaf::I64 => parquet::Coefficient::I64,
            Leaf::ByteArray => return Err(Error::Contract(Code::Schema)),
        };
        Ok(parquet::Layout {
            root: &pages.root,
            repeated: &pages.repeated,
            element: &self.binding.element,
            precision: self.binding.precision,
            decimal,
            epoch: self.binding.epoch.into(),
            adjusted_to_utc: pages.adjusted_to_utc,
            annotate: pages.annotate,
            version: pages.version,
            origin: self.origin,
            chunk_size: self.plan.chunk_size(rows),
        })
    }

    pub(super) fn write_pages(&mut self, columns: Columns<'_>, rows: &[Row]) -> Result<Vec<u8>> {
        parquet::write(&columns, rows, self.page_layout(rows.len())?, self)
            .map_err(|e| self.refusal(e))
    }

    pub(super) fn write_arrays(
        &mut self,
        columns: Columns<'_>,
        rows: &[impl op::Source],
    ) -> Result<Vec<u8>> {
        let layout = ipc::Layout {
            precision: self.binding.precision,
            decimal_bytes: self.binding.array_decimal.bytes(),
            epoch: self.binding.epoch.into(),
            zone: self.binding.zone.name(),
            element: &self.binding.element,
            chunk_size: self.plan.chunk_size(rows.len()),
        };
        ipc::write(&columns, rows, layout, self).map_err(|e| self.refusal(e))
    }

    pub(super) fn read_pages(
        &mut self,
        bytes: &[u8],
        declared: Option<&[Field]>,
    ) -> Result<(Vec<Field>, Table)> {
        let mut inferred = Vec::new();
        let file = parquet::read(
            bytes,
            declared.map(<[Field]>::len),
            self,
            |name, nullable, kind| {
                inferred.push(Field {
                    name: name.to_owned(),
                    nullable,
                    kind,
                });
            },
        )
        .map_err(|e| self.refusal(e))?;
        let fields = declared.unwrap_or(&inferred);
        self.columns(fields.len())?;
        self.admit(fields)?;
        let columns = Columns::Profile(fields);
        let mut rows = self.output();
        parquet::rows(
            file,
            &columns,
            self.page_layout(0)?,
            self,
            &mut rows,
            |meter, schema| {
                ipc::overlay(schema, columns.len(), meter, |_, field| {
                    compare(columns, &field)
                })
            },
        )
        .map_err(|e| self.refusal(e))?;
        Ok((inferred, rows.table))
    }

    pub(super) fn read_arrays(
        &mut self,
        bytes: &[u8],
        declared: Option<&[Field]>,
        matrix: bool,
    ) -> Result<(Vec<Field>, Table)> {
        let mut rows = self.output();
        let inferred = self.read_into(bytes, declared, matrix, &mut rows)?;
        Ok((inferred, rows.table))
    }

    /// Read one matrix stream as text, without the cell table of [`Self::read_arrays`].
    pub(super) fn read_text(&mut self, bytes: &[u8]) -> Result<Vec<Vec<String>>> {
        let mut rows = Rows {
            table: Vec::new(),
            cells: Texts,
        };
        self.read_into(bytes, None, true, &mut rows)?;
        Ok(rows.table)
    }

    /// Whether one matrix stream reads back as exactly `expected`, without
    /// building the reopened rows.
    pub(super) fn matches_text(&mut self, bytes: &[u8], expected: &[Vec<String>]) -> Result<bool> {
        let mut matches = Matches {
            expected,
            width: expected.first().map_or(0, Vec::len),
            start: 0,
            end: 0,
            row: 0,
            field: 0,
            ok: true,
        };
        self.read_into(bytes, None, true, &mut matches)?;
        Ok(matches.ok && matches.complete() && matches.end == expected.len())
    }

    fn read_into<S: op::Sink>(
        &mut self,
        mut bytes: &[u8],
        declared: Option<&[Field]>,
        matrix: bool,
        rows: &mut S,
    ) -> Result<Vec<Field>> {
        let mut inferred = Vec::new();
        let mut names = std::collections::BTreeSet::new();
        let width = ipc::read(
            &mut bytes,
            declared.map(<[Field]>::len),
            self,
            |meter, field| {
                if let Some(fields) = declared {
                    return compare(Columns::Profile(fields), &field);
                }
                if matrix {
                    return compare(Columns::Matrix(field.width), &field);
                }
                if field.index == 0 {
                    inferred.reserve_exact(field.width);
                }
                let name = field.name.unwrap_or_default();
                meter.string(name.len())?;
                if name.is_empty() || !names.insert(name) {
                    return Err(Fault::Unsupported(
                        op::Feature::FieldIdentity,
                        "missing or ambiguous column name",
                    ));
                }
                inferred.push(Field {
                    name: name.to_owned(),
                    nullable: field.nullable,
                    kind: field.kind,
                });
                Ok(())
            },
        )
        .map_err(|e| self.refusal(e))?;
        drop(names);
        let columns = if matrix {
            self.matrix_width(width)?;
            Columns::Matrix(width)
        } else {
            if declared.is_none() {
                self.admit(&inferred)?;
            }
            Columns::Profile(declared.unwrap_or(&inferred))
        };
        let count = ipc::batches(
            bytes,
            &columns,
            self.binding.array_decimal.bytes(),
            rows,
            self,
        )
        .map_err(|e| self.refusal(e))?;
        if matrix && count == 0 && width != 0 {
            return Err(Error::Invalid("empty matrix schema"));
        }
        Ok(inferred)
    }
}

/// Compares a matrix stream with the strings it should hold, cell by cell,
/// without retaining the stream's values. The batch reader gives the cells of
/// one batch column by column, and `row` and `field` name the next one, so an
/// omitted or repeated cell cannot pass.
struct Matches<'a> {
    expected: &'a [Vec<String>],
    width: usize,
    /// The rows of the current batch.
    start: usize,
    end: usize,
    row: usize,
    field: usize,
    ok: bool,
}

impl Matches<'_> {
    /// Whether every cell of the current batch arrived.
    fn complete(&self) -> bool {
        self.start == self.end || self.field == self.width
    }
}

impl op::Sink for Matches<'_> {
    fn reserve_rows(&mut self, _n: usize) {}

    fn grow(&mut self, end: usize, width: usize) {
        self.ok &= width == self.width && self.complete();
        self.start = self.end;
        self.end = end;
        self.row = self.start;
        self.field = 0;
    }

    fn push(&mut self, row: usize, field: usize, value: Value<'_, usize>) -> op::Result<()> {
        if row != self.row || field != self.field {
            return Err(Fault::Invalid("column order"));
        }
        self.row += 1;
        if self.row == self.end {
            self.row = self.start;
            self.field += 1;
        }
        let expected = self.expected.get(row).and_then(|cells| cells.get(field));
        self.ok &= matches!((value, expected), (Value::Text(text), Some(s)) if text == s);
        Ok(())
    }

    fn element(&mut self, _row: usize, _field: usize, _text: Option<&str>) -> op::Result<()> {
        self.ok = false;
        Ok(())
    }
}
