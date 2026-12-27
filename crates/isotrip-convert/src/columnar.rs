// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed physical files. A host supplies each direction of each codec
//! separately. The engine admits a file once as typed rows, then returns the
//! admitted bytes, projects the rows as readable records, or writes a new file
//! under a declared physical binding. Two typed ends exchange rows without an
//! intermediate CSV or JSON document.

use super::records::Charges;
use super::{
    Asset, Cancellation, Column as Declared, Engine, Error, Format, Ledger, Operation, Preset,
    Product, Read, Refusal, Result, Step, Unit, check_size, portable_limits, records, report,
    units_equal,
};
use isotrip_profile::{Cell, Field as Column, Kind, Row, Table};
pub use isotrip_profile::{Codec, Direction, Pin, Profile, Quantity};
use purrdf_core::RdfDataset;
use std::sync::Arc;

/// The checked content of one physical file.
#[derive(Debug)]
pub struct Typed {
    /// The columns in file order.
    pub fields: Vec<Column>,
    /// The rows in physical order with one cell for each column.
    pub rows: Table,
    /// The RDF projection that a declared binding generates. A file described
    /// by its own schema has none.
    pub dataset: Option<Arc<RdfDataset>>,
}

/// Decode a complete file under a declared binding.
///
/// A reader verifies the physical file, the binding's schema and limits and
/// the logical values before it returns any row. It returns an error and no
/// rows otherwise.
pub type TypedReader = fn(&Profile, &[u8], &Cancellation) -> std::result::Result<Typed, Error>;

/// Decode a complete file that carries its own schema. The schema holds no
/// semantic authority. It refuses any physical type outside the registered
/// subset.
pub type TypedInferer = fn(&[u8], &Cancellation) -> std::result::Result<Typed, Error>;

/// Encode rows as a complete file under a declared binding.
///
/// A writer checks every row against the binding, reopens its output and
/// compares every cell before it returns the bytes. It returns an error and
/// no bytes otherwise. It returns the same bytes for the same binding and
/// rows: [`Engine::recover`] writes the file again and compares the bytes.
pub type TypedWriter = fn(&Profile, &[Row], &Cancellation) -> std::result::Result<Vec<u8>, Error>;

/// The physical functions of a host. Each function serves one codec in one
/// direction, and a host supplies each separately. A direction that no
/// function serves is absent from [`Engine::routes`] and is refused before
/// any physical file is decoded. An archive source is opened first to find
/// its source file.
#[derive(Debug, Clone, Copy, Default)]
pub struct Physical {
    readers: [Option<TypedReader>; 2],
    inferers: [Option<TypedInferer>; 2],
    writers: [Option<TypedWriter>; 2],
}

const fn slot(codec: Codec) -> usize {
    match codec {
        Codec::Parquet => 0,
        Codec::ArrowIpc => 1,
    }
}

impl Physical {
    /// A host without any physical function.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            readers: [None; 2],
            inferers: [None; 2],
            writers: [None; 2],
        }
    }

    /// Supply the read direction of `codec` under a declared binding.
    #[must_use]
    pub const fn reading(mut self, codec: Codec, reader: TypedReader) -> Self {
        self.readers[slot(codec)] = Some(reader);
        self
    }

    /// Let the read direction of `codec` also admit a file without a binding.
    /// It has no effect unless the host supplies the read direction as well.
    #[must_use]
    pub const fn inferring(mut self, codec: Codec, inferer: TypedInferer) -> Self {
        self.inferers[slot(codec)] = Some(inferer);
        self
    }

    /// Supply the write direction of `codec` under a declared binding.
    #[must_use]
    pub const fn writing(mut self, codec: Codec, writer: TypedWriter) -> Self {
        self.writers[slot(codec)] = Some(writer);
        self
    }
}

/// One direction that an engine serves, as discovery reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// [`Format::Parquet`] or [`Format::Arrow`].
    pub format: Format,
    /// The direction the host supplies.
    pub direction: Direction,
    /// Whether a request needs a declared physical binding. A file that
    /// describes its own schema can be read without one.
    pub binding_required: bool,
    /// The pins of the binding the engine holds for the format, in postorder
    /// with the root last. The list is empty while no binding is declared.
    pub pins: Vec<Pin>,
}

/// A request that the engine refuses before it produces any bytes. It carries
/// no report. A loss that a conversion refuses is a
/// [`Refusal`](super::Refusal), which holds the evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedRefusal {
    /// The host supplies no function for this direction.
    Unsupplied {
        /// The requested format.
        format: Format,
        /// The requested direction.
        direction: Direction,
    },
    /// The direction needs a declared physical binding and none is declared.
    Unbound {
        /// The requested format.
        format: Format,
        /// The requested direction.
        direction: Direction,
    },
    /// The declared binding does not authorize the direction.
    Incompatible {
        /// The requested format.
        format: Format,
        /// The requested direction.
        direction: Direction,
    },
    /// A binding for the format's codec is already declared.
    Duplicate {
        /// The format whose binding is declared twice.
        format: Format,
    },
    /// The mapping's fields disagree with the declared binding.
    Fields {
        /// The target format.
        format: Format,
        /// The first disagreement.
        reason: &'static str,
    },
    /// A source column that the target binding does not hold exactly.
    Schema {
        /// The target format.
        format: Format,
        /// The source column, or the first target column without a source.
        field: String,
        /// The difference.
        reason: &'static str,
    },
    /// A value that the declared field type does not hold.
    Value {
        /// The binding's column name.
        column: String,
        /// The zero-based record.
        row: usize,
        /// Why the type refuses it.
        reason: &'static str,
    },
    /// The rows of a field mapping exceed a ceiling of the target binding. No
    /// value beyond the ceiling is copied, and the writer does not run.
    Ceiling {
        /// The target format.
        format: Format,
        /// The exhausted quantity: rows, cells or text bytes.
        quantity: Quantity,
    },
    /// The unit carries no typed source file.
    Cover {
        /// The requested format.
        format: Format,
    },
}

const fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Read => "read",
        Direction::Write => "write",
    }
}

impl std::fmt::Display for TypedRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupplied { format, direction } => write!(
                f,
                "this host supplies no {} {} function; list the supported directions with Engine::routes",
                format.name(),
                direction_name(*direction)
            ),
            Self::Unbound { format, direction } => write!(
                f,
                "{} {} needs a declared physical binding; supply a compiled profile with Engine::with_binding",
                format.name(),
                direction_name(*direction)
            ),
            Self::Incompatible { format, direction } => write!(
                f,
                "the declared {} binding does not authorize {}; compile it with that direction",
                format.name(),
                direction_name(*direction)
            ),
            Self::Duplicate { format } => {
                write!(f, "a {} binding is already declared", format.name())
            }
            Self::Fields { format, reason } => write!(
                f,
                "the mapping fields disagree with the declared {} binding: {reason}",
                format.name()
            ),
            Self::Schema {
                format,
                field,
                reason,
            } => write!(
                f,
                "the {} binding does not hold column {field} exactly: {reason}",
                format.name()
            ),
            Self::Value {
                column,
                row,
                reason,
            } => write!(f, "column {column}, record {row}: {reason}"),
            Self::Ceiling { format, quantity } => write!(
                f,
                "the mapped rows exceed the {quantity:?} ceiling of the declared {} binding",
                format.name()
            ),
            Self::Cover { format } => write!(
                f,
                "the unit has no {} source file; write a new typed file with Engine::mapped",
                format.name()
            ),
        }
    }
}

impl std::error::Error for TypedRefusal {}

impl Format {
    /// The physical codec of a typed file format.
    pub(super) const fn codec(self) -> Option<Codec> {
        match self {
            Self::Parquet => Some(Codec::Parquet),
            Self::Arrow => Some(Codec::ArrowIpc),
            _ => None,
        }
    }
}

const TYPED: [Format; 2] = [Format::Parquet, Format::Arrow];

/// The assets of a typed unit: the source file and its readable records.
const UNIT_ASSETS: usize = 2;

/// Refuse a source schema that the target binding does not hold exactly: the
/// same columns in the same order, each with the same kind and scale. The
/// writer checks each value against the target's nullability, labels and
/// interval.
fn fits(format: Format, source: &[Column], target: &[Column]) -> Result<()> {
    let refuse = |field: &str, reason| TypedRefusal::Schema {
        format,
        field: field.to_owned(),
        reason,
    };
    for (index, column) in source.iter().enumerate() {
        let Some(bound) = target.get(index) else {
            return Err(refuse(&column.name, "the target binding has fewer columns").into());
        };
        if bound.name != column.name {
            return Err(refuse(&column.name, "the names or their order differ").into());
        }
        let same = match (&column.kind, &bound.kind) {
            (Kind::Scaled { scale, .. }, Kind::Scaled { scale: bound, .. }) => scale == bound,
            (Kind::Enum(_), Kind::Enum(_))
            | (Kind::Text, Kind::Text)
            | (Kind::Utc, Kind::Utc)
            | (Kind::List, Kind::List) => true,
            _ => false,
        };
        if !same {
            return Err(refuse(&column.name, "the kind or the scale differs").into());
        }
    }
    match target.get(source.len()) {
        Some(extra) => Err(refuse(&extra.name, "the target binding has more columns").into()),
        None => Ok(()),
    }
}

/// The typed format whose original file carries `media`.
pub(super) fn typed_format(media: &str) -> Option<Format> {
    TYPED.into_iter().find(|format| format.media() == media)
}

/// How an engine reads one format.
enum Decoder<'a> {
    Declared(&'a Profile, TypedReader),
    Inferred(TypedInferer),
}

impl<'a> Engine<'a> {
    /// Use the physical functions of a host.
    #[must_use]
    pub const fn with_physical(mut self, physical: Physical) -> Self {
        self.physical = physical;
        self
    }

    /// Declare the physical binding of one codec. The binding fixes the file
    /// schema for reads and writes of that codec. An engine holds at most one
    /// binding for each codec.
    ///
    /// # Errors
    /// Returns [`TypedRefusal::Duplicate`] when the codec already has a binding.
    pub fn with_binding(mut self, profile: &'a Profile) -> Result<Self> {
        if self.binding(profile.codec()).is_some() {
            let format = match profile.codec() {
                Codec::Parquet => Format::Parquet,
                Codec::ArrowIpc => Format::Arrow,
            };
            return Err(TypedRefusal::Duplicate { format }.into());
        }
        self.bindings.push(profile);
        Ok(self)
    }

    fn binding(&self, codec: Codec) -> Option<&'a Profile> {
        self.bindings.iter().copied().find(|p| p.codec() == codec)
    }

    /// The directions this engine serves. A direction appears only when the
    /// host supplies it. Each entry reports whether it needs a declared
    /// binding and the pins of the binding the engine holds.
    #[must_use]
    pub fn routes(&self) -> Vec<Route> {
        let mut routes = Vec::new();
        for format in TYPED {
            let Some(codec) = format.codec() else {
                continue;
            };
            let pins = self.pins(format).unwrap_or_default();
            if self.physical.readers[slot(codec)].is_some() {
                routes.push(Route {
                    format,
                    direction: Direction::Read,
                    binding_required: self.physical.inferers[slot(codec)].is_none(),
                    pins: pins.clone(),
                });
            }
            if self.physical.writers[slot(codec)].is_some() {
                routes.push(Route {
                    format,
                    direction: Direction::Write,
                    binding_required: true,
                    pins,
                });
            }
        }
        routes
    }

    fn decoder(&self, format: Format) -> Result<Decoder<'a>> {
        let codec = format.codec().ok_or(TypedRefusal::Cover { format })?;
        let read = self.physical.readers[slot(codec)].ok_or(TypedRefusal::Unsupplied {
            format,
            direction: Direction::Read,
        })?;
        if let Some(profile) = self.binding(codec) {
            if !profile.directions().contains(&Direction::Read) {
                return Err(TypedRefusal::Incompatible {
                    format,
                    direction: Direction::Read,
                }
                .into());
            }
            return Ok(Decoder::Declared(profile, read));
        }
        let infer = self.physical.inferers[slot(codec)].ok_or(TypedRefusal::Unbound {
            format,
            direction: Direction::Read,
        })?;
        Ok(Decoder::Inferred(infer))
    }

    /// The write function and binding of a typed target.
    pub(super) fn writer(&self, format: Format) -> Result<(TypedWriter, &'a Profile)> {
        let codec = format.codec().ok_or(TypedRefusal::Cover { format })?;
        let direction = Direction::Write;
        let write = self.physical.writers[slot(codec)]
            .ok_or(TypedRefusal::Unsupplied { format, direction })?;
        let profile = self
            .binding(codec)
            .ok_or(TypedRefusal::Unbound { format, direction })?;
        if !profile.directions().contains(&direction) {
            return Err(TypedRefusal::Incompatible { format, direction }.into());
        }
        Ok((write, profile))
    }

    /// Refuse an unavailable direction of a typed source before any bytes are
    /// decoded. A typed source written to the other typed format also needs
    /// the target's write direction. Another source, such as an archive,
    /// decides its needs once its source asset is known.
    pub(super) fn preflight(&self, source: Format, target: Format) -> Result<()> {
        if source.codec().is_none() {
            return Ok(());
        }
        self.decoder(source)?;
        if target.codec().is_some() && target != source {
            self.writer(target)?;
        }
        Ok(())
    }

    /// Decode a complete file once.
    pub(super) fn decode(&self, format: Format, bytes: &[u8]) -> Result<Typed> {
        self.stop.check()?;
        check_size(bytes)?;
        let typed = match self.decoder(format)? {
            Decoder::Declared(profile, read) => read(profile, bytes, self.stop)?,
            Decoder::Inferred(infer) => infer(bytes, self.stop)?,
        };
        self.stop.check()?;
        Ok(typed)
    }

    /// Admit a typed file as a unit. The unit carries the file's own bytes as
    /// its first asset and a readable CSV of its rows as its second.
    pub(super) fn admit_file(&self, format: Format, bytes: &[u8]) -> Result<Unit> {
        let typed = self.decode(format, bytes)?;
        self.typed_unit(format, bytes, typed)
    }

    /// Hold the source file and its readable records, [`UNIT_ASSETS`] assets.
    fn typed_unit(&self, format: Format, bytes: &[u8], typed: Typed) -> Result<Unit> {
        let rows = readable(&typed.fields, &typed.rows, None, self.stop)?;
        let assets = vec![
            Asset {
                profile: 0,
                media: format.media().to_owned(),
                source: bytes.to_vec(),
            },
            Asset {
                profile: 2,
                media: Format::Csv.media().to_owned(),
                source: records::csv(&rows)?.exact()?,
            },
        ];
        let data = match typed.dataset {
            Some(data) => data,
            None => purrdf_core::RdfDatasetBuilder::new().freeze()?,
        };
        Ok(Unit::attach(
            data,
            assets,
            portable_limits().2.unit,
            self.stop,
        )?)
    }

    /// Reopen the original file of a typed unit and spell its rows. Charge each
    /// null and list occurrence at its one-based cell number.
    pub(super) fn reread(
        &self,
        original: &Asset,
        charges: &mut Charges,
    ) -> Result<Vec<Vec<String>>> {
        let format = typed_format(&original.media).ok_or(TypedRefusal::Cover {
            format: Format::Parquet,
        })?;
        let typed = self.decode(format, &original.source)?;
        readable(&typed.fields, &typed.rows, Some(charges), self.stop)
    }

    /// Deliver a typed file from the unit's source file. The same format
    /// returns the source file after reopening it and comparing it with the
    /// unit. Another format checks the unit's cached records against the
    /// source file and writes a new file from the source file's rows.
    pub(super) fn typed_export(
        &self,
        unit: &Unit,
        target: Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        let (original, records, source) = match unit.assets() {
            [original, records] if original.profile == 0 && records.profile == 2 => {
                typed_format(&original.media).map(|source| (original, records, source))
            }
            _ => None,
        }
        .ok_or(TypedRefusal::Cover { format: target })?;
        self.preflight(source, target)?;
        if source == target {
            step.operation = Operation::Original;
            let admitted = self.admit_file(source, &original.source)?;
            if !units_equal(unit, &admitted, portable_limits().2.comparison, self.stop)? {
                return Err(format!(
                    "{} source file does not reproduce the unit; reopen the unit under the binding it was read with",
                    target.name()
                )
                .into());
            }
            step.exact();
            return Ok(original.source.clone());
        }
        let typed = self.decode(source, &original.source)?;
        let spelled = readable(&typed.fields, &typed.rows, None, self.stop)?;
        if records::csv(&spelled)?.exact()? != records.source {
            return Err("typed record projection does not match the source file".into());
        }
        drop(spelled);
        let explicit = Some(unit.explicit().as_ref());
        self.typed_step(&typed, explicit, unit.assets().len(), target, step)
    }

    /// Write a new typed file from decoded rows. Charge the omitted dataset,
    /// its empty graphs and the omitted assets, and refuse a source schema
    /// that the target binding does not hold exactly.
    fn typed_step(
        &self,
        typed: &Typed,
        explicit: Option<&RdfDataset>,
        assets: usize,
        target: Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        step.operation = Operation::Typed;
        step.permit(report::TYPED_FILE);
        let mut charges = Charges::default();
        if let Some(explicit) = explicit {
            self.overlay_losses(explicit, &mut charges)?;
        }
        charges.assets(assets);
        let (write, profile) = self.writer(target)?;
        fits(target, &typed.fields, profile.fields())?;
        charges.predict(step);
        let bytes = self.write_rows(write, profile, &typed.rows)?;
        charges.observe_reopened(step);
        Ok(bytes)
    }

    fn write_rows(&self, write: TypedWriter, profile: &Profile, rows: &[Row]) -> Result<Vec<u8>> {
        self.stop.check()?;
        let bytes = write(profile, rows, self.stop)?;
        check_size(&bytes)?;
        self.stop.check()?;
        Ok(bytes)
    }

    /// Convert between two typed files by their rows alone. The input is
    /// decoded once and no CSV or JSON document stands between the two
    /// files. The step equals the export of the unit admitted from the
    /// input, so recovery replays it. Build the recovery archive, which holds
    /// the readable records, only when the preset needs one. A direction or a
    /// schema that cannot be served returns a [`TypedRefusal`], and a loss that
    /// the preset refuses returns a [`Refusal`] with its evidence.
    pub(super) fn transfer(
        &self,
        mut ledger: Ledger,
        bytes: &[u8],
        source: Format,
        target: &super::Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        let typed = self.decode(source, bytes)?;
        // The admitted unit carries the input bytes as its source asset.
        ledger.exact(source.name(), "unit", bytes, true)?;
        let mut step = Step::new("unit", target.format.name(), preset);
        let explicit = typed.dataset.as_deref();
        let primary = self.typed_step(&typed, explicit, UNIT_ASSETS, target.format, &mut step)?;
        let archive = || self.archive(&self.typed_unit(source, bytes, typed)?);
        let mut result = self
            .publish_with(archive, target, preset, step, primary)
            .map_err(|error| match error.downcast::<Refusal>() {
                Ok(refusal) => (*refusal).after(&ledger).into(),
                Err(error) => error,
            })?;
        result.admission.clone_from(&ledger.steps);
        ledger.steps.append(&mut result.ledger.steps);
        result.ledger = ledger;
        Ok(result)
    }

    /// The pins of the binding that a typed target of a mapping writes under,
    /// in postorder, after the checks that do not depend on an input: the host
    /// supplies the write direction, the binding authorizes it, and the
    /// declared columns equal the binding's columns in names and order. A
    /// declared conversion equals the type of its column, and a fixed value is
    /// a value that its column holds.
    pub(super) fn typed_target(&self, target: Format, columns: &[Declared]) -> Result<Vec<Pin>> {
        let (_, profile) = self.writer(target)?;
        let bound = profile.fields();
        let refuse = |reason| TypedRefusal::Fields {
            format: target,
            reason,
        };
        if bound.len() != columns.len() {
            return Err(refuse("the field counts differ").into());
        }
        for (declared, column) in columns.iter().zip(bound) {
            if declared.name != column.name {
                return Err(refuse("the names or their order differ").into());
            }
            if declared
                .convert
                .as_ref()
                .is_some_and(|kind| *kind != column.kind)
            {
                return Err(refuse("a declared conversion differs from the column type").into());
            }
            if let Read::Fixed { value } = &declared.read
                && column.parse_cell(value).is_err()
            {
                return Err(refuse("a fixed value that the column type cannot hold").into());
            }
        }
        Ok(closure_pins(profile))
    }

    /// The pins of the binding that the engine holds for a typed format, in
    /// postorder, or `None` for another format.
    pub(super) fn pins(&self, format: Format) -> Option<Vec<Pin>> {
        self.binding(format.codec()?).map(closure_pins)
    }

    /// Write the grouped values of a field mapping as a new typed file. Each
    /// value is read as the declared type of its column. A value that the type
    /// cannot hold exactly refuses the file, and a spelling that the cell does
    /// not keep is charged as a loss at its cell number. The columns equal the
    /// binding's columns, as [`Engine::typed_target`] checked. The rows, the
    /// cells and the text bytes are charged to the ceilings of the target
    /// binding as the rows are built, and no value beyond a ceiling is copied.
    /// The writer then applies the same ceilings to its own work. A file
    /// longer than `limit` bytes is refused.
    pub(super) fn mapped_file(
        &self,
        target: Format,
        groups: &[Vec<Option<&str>>],
        mut charges: Charges,
        step: &mut Step,
        limit: usize,
    ) -> Result<Vec<u8>> {
        let (write, profile) = self.writer(target)?;
        let columns = profile.fields();
        step.operation = Operation::Typed;
        let limits = profile.limits();
        let beyond = |quantity| TypedRefusal::Ceiling {
            format: target,
            quantity,
        };
        if groups.len() > limits[Quantity::Rows] {
            return Err(beyond(Quantity::Rows).into());
        }
        let (mut cells, mut text_bytes) = (0_usize, 0_usize);
        let mut rows = Vec::with_capacity(groups.len());
        for (r, group) in groups.iter().enumerate() {
            self.stop.check()?;
            cells = cells.saturating_add(columns.len());
            if cells > limits[Quantity::Cells] {
                return Err(beyond(Quantity::Cells).into());
            }
            let mut row = Vec::with_capacity(columns.len());
            for (c, (column, value)) in columns.iter().zip(group).enumerate() {
                let refuse = |reason: &'static str| TypedRefusal::Value {
                    column: column.name.clone(),
                    row: r,
                    reason,
                };
                row.push(match value {
                    None if column.nullable => Cell::Null,
                    None => {
                        return Err(
                            refuse("a missing value in a column that is not nullable").into()
                        );
                    }
                    Some(text) => {
                        if matches!(column.kind, Kind::Text | Kind::Enum(_)) {
                            text_bytes = text_bytes.saturating_add(text.len());
                            if text_bytes > limits[Quantity::Text] {
                                return Err(beyond(Quantity::Text).into());
                            }
                        }
                        let cell = column.parse_cell(text).map_err(refuse)?;
                        if column.display_cell(&cell).as_deref() != Ok(*text) {
                            charges.charge(report::SCALE, "cell", r * columns.len() + c + 1, None);
                        }
                        cell
                    }
                });
            }
            rows.push(row);
        }
        charges.predict(step);
        let bytes = self.write_rows(write, profile, &rows)?;
        if bytes.len() > limit {
            return Err(format!(
                "byte limit exceeded: the {} file has {} bytes and the plan allows {limit}",
                target.name(),
                bytes.len()
            )
            .into());
        }
        charges.observe_reopened(step);
        Ok(bytes)
    }
}

/// Spell a header and the rows as text. Charge each null and list occurrence
/// at its one-based cell number in row order, excluding the header, and the
/// omitted schema once.
pub(super) fn readable(
    fields: &[Column],
    rows: &[Row],
    mut evidence: Option<&mut Charges>,
    stop: &Cancellation,
) -> Result<Vec<Vec<String>>> {
    if fields.is_empty() {
        return Err("empty columnar schema".into());
    }
    if let Some(charges) = evidence.as_deref_mut() {
        charges.charge(report::SCHEMA, "schema", 1, None);
    }
    let mut spelled = Vec::with_capacity(rows.len() + 1);
    spelled.push(fields.iter().map(|f| f.name.clone()).collect());
    let mut index = 0;
    for row in rows {
        stop.check()?;
        if row.len() != fields.len() {
            return Err("columnar row width mismatch".into());
        }
        let mut cells = Vec::with_capacity(fields.len());
        for (field, cell) in fields.iter().zip(row) {
            index += 1;
            let loss = match cell {
                Cell::Null => Some(report::NULL),
                Cell::List(_) => Some(report::LIST),
                _ => None,
            };
            if let (Some(definition), Some(charges)) = (loss, evidence.as_deref_mut()) {
                charges.charge(definition, "cell", index, None);
            }
            cells.push(field.display_cell(cell)?);
        }
        spelled.push(cells);
    }
    Ok(spelled)
}

/// The pins of a binding and of every profile that it depends on, in postorder.
fn closure_pins(profile: &Profile) -> Vec<Pin> {
    profile.closure().iter().map(|d| d.pin.clone()).collect()
}
