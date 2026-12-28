// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded text matrices with a separate spelling for named records.
use frame::{Dialect, End, Endings, Mark, Null, Quote, Reader, Width, Writer};
pub use isotrip_format::Code;
use isotrip_format::{
    Algorithm, Alias, Amounts, Cancellation, Direction, Feature, FormatSpec, MatrixBinding, Plan,
    Quantity, Registry, Storage,
};
use std::sync::{Arc, LazyLock};
use thin_rust_delimited as frame;

/// The operations of a rectangular text receiver.
#[must_use]
pub fn registry() -> Registry {
    Registry::new([
        Algorithm::TextRecords,
        Algorithm::MixedEndings,
        Algorithm::LastRecord,
    ])
}

/// The document size of the portable receiver.
pub const DOCUMENT_BYTES: usize = 8 * 1024 * 1024;

/// Portable text and matrix ceilings before a caller lowers them.
#[must_use]
pub fn ceilings() -> Amounts {
    let mut limits = Amounts::PORTABLE;
    // A batch writer charges text once for the rows and again when
    // reopening the serialized stream, including its column names.
    limits.set(Quantity::Text, 2 * DOCUMENT_BYTES);
    for q in [Quantity::Input, Quantity::Decoded, Quantity::Product] {
        limits.set(q, DOCUMENT_BYTES);
    }
    limits
}

/// Ordered rows of text cells, including a header when one is present.
pub type Matrix = Vec<Vec<String>>;

/// The original ending of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A carriage return and line feed.
    CrLf,
    /// A line feed.
    Lf,
    /// A final record without an ending.
    None,
}

impl Ending {
    fn end(self) -> End {
        match self {
            Self::CrLf => End::CrLf,
            Self::Lf => End::Lf,
            Self::None => End::Eof,
        }
    }
}

/// The quoted flags and original ending of one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spelling {
    /// A bit for each quoted field, in source order.
    pub quoted: Vec<bool>,
    /// The row separator after its last field.
    pub ending: Ending,
}

/// Choose the canonical projection or replay the original spelling.
#[derive(Clone, Copy, Debug)]
pub enum Render<'a> {
    /// Named records, with the declared empty-field rule.
    Records,
    /// Typed file companion with the installed asset spelling.
    Companion,
    /// The canonical text of an ordered matrix.
    Matrix,
    /// Exactly one set of quoting choices for each source row.
    Recover(&'a [Spelling]),
}

/// One borrowed cell during traversal. The final cell carries the row ending.
#[derive(Debug)]
pub struct Cell<'a> {
    /// Zero-based record number.
    pub row: usize,
    /// Zero-based field number.
    pub column: usize,
    /// Decoded text, including an empty string for an empty field.
    pub value: &'a str,
    /// Whether the original field used quotes.
    pub quoted: bool,
    /// The ending after a final field, or no ending between fields.
    pub ending: Option<Ending>,
}

/// The selected reader, optional writer and receiver ceilings.
#[derive(Debug, Clone)]
pub struct Binding {
    selected: Arc<Selection>,
    limits: Amounts,
}

#[derive(Debug)]
struct Selection {
    traversals: isotrip_format::Traversals,
    controls: MatrixBinding,
}

fn failure(error: frame::Error) -> Code {
    use frame::Kind;
    match error.kind {
        Kind::Cancelled => Code::Cancel,
        Kind::Records
        | Kind::Fields
        | Kind::RecordBytes
        | Kind::FieldBytes
        | Kind::Space { .. } => Code::Limit,
        Kind::Dialect => Code::Schema,
        Kind::Spelling | Kind::Finished => Code::Evidence,
        _ => Code::Type,
    }
}

/// A failed traversal, with byte positions relative to the submitted text.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Problem {
    /// Inconsistent numbers of fields.
    Width,
    /// Invalid syntax or text, including an open quote at the end of input.
    Syntax(usize),
    /// Another refusal, such as an unavailable operation or an exhausted ceiling.
    Refusal(Code),
}

impl Problem {
    /// The portable refusal for a document reader.
    #[must_use]
    pub fn code(self) -> Code {
        match self {
            Self::Width | Self::Syntax(_) => Code::Type,
            Self::Refusal(code) => code,
        }
    }
}

impl From<frame::Error> for Problem {
    fn from(error: frame::Error) -> Self {
        match error.kind {
            frame::Kind::Width => Self::Width,
            _ if failure(error) == Code::Type => Self::Syntax(error.offset),
            _ => Self::Refusal(failure(error)),
        }
    }
}

/// The receiver installed for the document asset grammar.
/// # Panics
/// Panics if the embedded catalog lacks a valid text matrix registration.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "Publication checks the embedded matrix declaration."
)]
pub fn installed() -> &'static Binding {
    static BINDING: LazyLock<Binding> = LazyLock::new(|| {
        let (alias, spec) = isotrip_format::catalog()
            .carriers()
            .find(|(_, s)| matches!(s.storage, Storage::Matrix(_)))
            .expect("the catalog contains the matrix registration");
        Binding::compile(&registry(), alias.clone(), spec, ceilings())
            .expect("the installed matrix compiles")
    });
    &BINDING
}

impl Binding {
    /// Select the registered grammar, checking the reader and its optional inverse.
    /// # Errors
    /// Refuse a different model, incompatible registration or malformed traversal.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: &Arc<FormatSpec>,
        limits: Amounts,
    ) -> Result<Self, Code> {
        let Storage::Matrix(controls) = &spec.storage else {
            return Err(Code::Bind);
        };
        Ok(Self {
            selected: Arc::new(Selection {
                traversals: isotrip_format::Traversals::compile(registry, alias, Arc::clone(spec))?,
                controls: controls.clone(),
            }),
            limits,
        })
    }

    /// Registration used for discovery and retained media.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        self.selected.traversals.alias()
    }

    /// The traversal in one admitted direction.
    /// # Errors
    /// Refuse a direction withdrawn by the receiver or its declaration.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        self.selected.traversals.plan(direction)
    }

    /// Intersect all quantities with the ceilings of the enclosing receiver.
    pub fn restrict(&mut self, ceilings: Amounts) {
        for q in Quantity::ALL {
            self.limits.set(q, self.limits[q].min(ceilings[q]));
        }
    }

    /// Restrict unescaping to the scratch bytes left by the enclosing reader.
    #[must_use]
    pub fn with_scratch(&self, bytes: usize) -> Self {
        let mut binding = self.clone();
        binding
            .limits
            .set(Quantity::Scratch, bytes.min(self.limits[Quantity::Scratch]));
        binding
    }

    /// Restrict the traversal to the document and cell ceilings of a caller.
    #[must_use]
    pub fn within(&self, bytes: usize, items: usize) -> Self {
        Self {
            selected: Arc::clone(&self.selected),
            limits: self.limits(bytes, items),
        }
    }

    /// Bound any representation of this matrix by the caller's document and cell ceilings.
    #[must_use]
    pub fn limits(&self, bytes: usize, items: usize) -> Amounts {
        let mut limits = self.limits;
        for q in [Quantity::Input, Quantity::Decoded, Quantity::Product] {
            limits.set(q, bytes.min(limits[q]));
        }
        for q in [Quantity::Rows, Quantity::Cells] {
            limits.set(q, items.min(limits[q]));
        }
        limits
    }

    /// Check a retained source before copying it to the target.
    /// # Errors
    /// Refuse an absent writer or a copy over its product ceiling.
    pub fn check_product(&self, bytes: &[u8]) -> Result<(), Code> {
        self.selected.traversals.check_product(bytes, &self.limits)
    }

    /// Check the byte and work costs of reproducing an already admitted source.
    /// The cells and the quoting choices must be those of this exact source.
    /// # Errors
    /// Refuse a missing writer, a product beyond its allowance or work that
    /// cannot cover both rendering and verification.
    pub fn check_replay(&self, source: &[u8], cells: usize) -> Result<(), Code> {
        self.check_product(source)?;
        if cells > self.limits[Quantity::Work] / 2 {
            return Err(Code::Limit);
        }
        Ok(())
    }

    /// The grammar of this registration.
    #[must_use]
    pub fn controls(&self) -> &MatrixBinding {
        &self.selected.controls
    }

    /// Check that the source uses the registration and grammar of the document asset.
    /// # Errors
    /// Refuse changes to the meaning of an existing asset.
    pub fn asset(&self) -> Result<&Self, Code> {
        let candidate = self.controls();
        let fixed = installed().controls();
        if self.alias() != installed().alias()
            || (candidate.delimiter, candidate.quote, candidate.crlf)
                != (fixed.delimiter, fixed.quote, fixed.crlf)
        {
            return Err(Code::Bind);
        }
        Ok(self)
    }

    fn grammar(&self, mark: Mark) -> Dialect {
        let controls = self.controls();
        Dialect {
            delimiter: controls.delimiter,
            quote: controls.quote,
            endings: Endings::Either,
            mark,
            null: Null::Never,
        }
    }

    /// The line ending of a canonical record.
    #[must_use]
    pub fn canonical_ending(&self) -> Ending {
        if self.controls().crlf {
            Ending::CrLf
        } else {
            Ending::Lf
        }
    }

    /// Does canonical matrix output enclose this cell in quotes?
    /// The first field can require quoting to protect an initial byte order mark.
    /// # Errors
    /// Refuse an absent writer, an excessive cell or cancellation.
    pub fn canonical_quote(
        &self,
        text: &str,
        first: bool,
        stop: &Cancellation,
    ) -> Result<bool, Code> {
        self.plan(Direction::Write)?;
        stop.check().map_err(|_cancelled| Code::Cancel)?;
        if self.controls().quote_all {
            return Ok(true);
        }
        self.requires_quotes(text, first, stop)
    }

    /// Test whether the source grammar permits a bare cell inside a record.
    /// Set `first` at the start of the source to protect an initial byte order mark.
    /// # Errors
    /// Refuse an invalid dialect, an excessive cell or cancellation.
    pub fn requires_quotes(
        &self,
        text: &str,
        first: bool,
        stop: &Cancellation,
    ) -> Result<bool, Code> {
        let mark = if first { Mark::Reject } else { Mark::Keep };
        let mut writer = Writer::new(self.grammar(mark)).map_err(failure)?;
        // The hypothetical delimiter always occupies one byte. Any additional
        // bytes protect the content of the cell.
        let prepared = writer
            .prepare(Some(text), Quote::Minimal, End::Delimiter, || {
                stop.requested()
            })
            .map_err(failure)?;
        Ok(prepared.needed() > text.len() + 1)
    }

    /// Visit each field once. Discard provisional results if the traversal fails.
    /// A record-aligned continuation can start with a literal byte order mark.
    /// # Errors
    /// Refuse malformed text, unequal widths, unavailable or excluded features,
    /// exhausted ceilings and cancellation. Propagate a visitor refusal.
    pub fn visit<E>(
        &self,
        source: &[u8],
        continuation: bool,
        stop: &Cancellation,
        refuse: impl Fn(Problem) -> E,
        accept: impl FnMut(Cell<'_>) -> Result<(), E>,
    ) -> Result<frame::Summary, E> {
        let mut left = self.limits;
        self.traverse(source, continuation, stop, &mut left, refuse, accept)
    }

    fn traverse<E>(
        &self,
        source: &[u8],
        continuation: bool,
        stop: &Cancellation,
        left: &mut Amounts,
        refuse: impl Fn(Problem) -> E,
        mut accept: impl FnMut(Cell<'_>) -> Result<(), E>,
    ) -> Result<frame::Summary, E> {
        use Quantity::{Cells, Decoded, Fields, Input, Rows, Scratch, Work};
        let policy = |code| refuse(Problem::Refusal(code));
        let plan = self.plan(Direction::Read).map_err(policy)?;
        stop.check().map_err(|_cancelled| policy(Code::Cancel))?;
        left.spend(Input, source.len())
            .map_err(|_quantity| policy(Code::Limit))?;
        let limits = frame::Limits {
            records: left[Rows],
            fields: left[Fields],
            record_bytes: source.len(),
            field_bytes: source.len(),
        };
        let mark = if continuation {
            Mark::Keep
        } else {
            Mark::Reject
        };
        let mut reader = Reader::new(source, self.grammar(mark), limits, Width::First)
            .map_err(|e| refuse(e.into()))?;
        let mut scratch = Vec::new();
        let mut row = 0;
        let mut column = 0;
        while let Some(field) = reader
            .next_with(|| stop.requested())
            .map_err(|e| refuse(e.into()))?
        {
            left.spend(Cells, 1)
                .map_err(|_quantity| policy(Code::Limit))?;
            left.spend(Work, 1)
                .map_err(|_quantity| policy(Code::Limit))?;
            for q in [Decoded, Quantity::Text] {
                left.spend(q, field.len())
                    .map_err(|_quantity| policy(Code::Limit))?;
            }
            let ending = match field.end() {
                End::Lf => Some(Ending::Lf),
                End::CrLf => Some(Ending::CrLf),
                End::Eof => Some(Ending::None),
                End::Delimiter => None,
                End::Cr => return Err(policy(Code::Type)),
            };
            if let Some(end) = ending {
                if end == Ending::None {
                    plan.feature(Feature::FinalRecord).map_err(policy)?;
                } else if end != self.canonical_ending() {
                    plan.feature(Feature::AlternateEnding).map_err(policy)?;
                }
            }
            let needed = field.scratch_len();
            if needed > scratch.len() {
                left.spend(Scratch, needed - scratch.len())
                    .map_err(|_quantity| policy(Code::Limit))?;
                scratch
                    .try_reserve_exact(needed - scratch.len())
                    .map_err(|_reserve| policy(Code::Limit))?;
                scratch.resize(needed, 0);
            }
            let value = field
                .decode(&mut scratch)
                .map_err(|e| refuse(e.into()))?
                .ok_or_else(|| policy(Code::Type))?;
            accept(Cell {
                row,
                column,
                value,
                quoted: field.quoted(),
                ending,
            })?;
            if ending.is_some() {
                row += 1;
                column = 0;
            } else {
                column += 1;
            }
        }
        reader.summary().ok_or_else(|| policy(Code::Type))
    }

    /// Decode ordered cells, recording the original field and row spellings on request.
    /// # Errors
    /// Return traversal errors and allocation refusals. No partial rows escape.
    pub fn read(
        &self,
        source: &[u8],
        spelling: bool,
        stop: &Cancellation,
    ) -> Result<(Matrix, Vec<Spelling>), Code> {
        let mut table = Matrix::new();
        let mut shapes = Vec::new();
        let mut row = Vec::new();
        let mut quoted = Vec::new();
        self.visit::<Code>(source, false, stop, Problem::code, |cell| {
            row.try_reserve(1).map_err(|_reserve| Code::Limit)?;
            row.push(cell.value.to_owned());
            if spelling {
                quoted.try_reserve(1).map_err(|_reserve| Code::Limit)?;
                quoted.push(cell.quoted);
            }
            if let Some(ending) = cell.ending {
                table.try_reserve(1).map_err(|_reserve| Code::Limit)?;
                table.push(std::mem::take(&mut row));
                if spelling {
                    shapes.try_reserve(1).map_err(|_reserve| Code::Limit)?;
                    shapes.push(Spelling {
                        quoted: std::mem::take(&mut quoted),
                        ending,
                    });
                }
            }
            Ok(())
        })?;
        Ok((table, shapes))
    }

    /// Restore an independently described sequence of fields into a bounded buffer.
    /// Use the reader for the source grammar. The caller must reparse the entire
    /// buffer and compare it with the supplied fields before releasing it.
    /// # Errors
    /// Refuse an absent reader or an invalid grammar.
    pub fn restore<'a>(
        &self,
        out: &'a mut [u8],
        stop: &'a Cancellation,
    ) -> Result<Restorer<'a>, Code> {
        self.plan(Direction::Read)?;
        if out.len() > self.limits[Quantity::Input] {
            return Err(Code::Limit);
        }
        Ok(Restorer {
            writer: Writer::new(self.grammar(Mark::Reject)).map_err(failure)?,
            out,
            at: 0,
            stop,
            left: self.limits,
        })
    }

    /// Write named records or a text matrix and verify each field on reopen.
    /// # Errors
    /// Refuse a missing writer, inconsistent shape, invalid witness, failed
    /// comparison, exhausted ceiling or cancellation.
    pub fn write(
        &self,
        matrix: &[Vec<impl AsRef<str>>],
        render: Render<'_>,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Code> {
        let mut left = self.limits;
        let out = self.render(matrix, render, stop, &mut left)?;
        self.reopen(matrix, render, stop, &out, left)?;
        Ok(out)
    }

    fn render(
        &self,
        matrix: &[Vec<impl AsRef<str>>],
        render: Render<'_>,
        stop: &Cancellation,
        left: &mut Amounts,
    ) -> Result<Vec<u8>, Code> {
        use Quantity::{Cells, Fields, Product, Rows, Work};
        self.plan(Direction::Write)?;
        stop.check().map_err(|_cancelled| Code::Cancel)?;
        left.spend(Rows, matrix.len())
            .map_err(|_quantity| Code::Limit)?;
        let width = matrix.first().map_or(0, Vec::len);
        let quote_empty = match render {
            Render::Companion => {
                self.asset()?;
                installed().controls().quote_empty
            }
            Render::Records => self.controls().quote_empty,
            Render::Matrix | Render::Recover(_) => false,
        };
        if width > left[Fields] {
            return Err(Code::Limit);
        }
        let shapes = match render {
            Render::Recover(rows) if rows.len() == matrix.len() => Some(rows),
            Render::Recover(_) => return Err(Code::Evidence),
            _ => None,
        };
        let mut writer = Writer::new(self.grammar(Mark::Reject)).map_err(failure)?;
        let mut out = Vec::new();
        for (i, row) in matrix.iter().enumerate() {
            if row.is_empty() || row.len() != width {
                return Err(Code::Type);
            }
            left.spend(Cells, width).map_err(|_quantity| Code::Limit)?;
            left.spend(Work, width).map_err(|_quantity| Code::Limit)?;
            let pattern = shapes.map(|shapes| &shapes[i]);
            if pattern.is_some_and(|shape| {
                shape.quoted.len() != width
                    || (shape.ending == Ending::None && i + 1 != matrix.len())
            }) {
                return Err(Code::Evidence);
            }
            for (j, cell) in row.iter().enumerate() {
                let text = cell.as_ref();
                let quote = match pattern {
                    Some(shape) if shape.quoted[j] => Quote::Always,
                    Some(_) => Quote::Bare,
                    None if quote_empty && text.is_empty() => Quote::Always,
                    None if matches!(render, Render::Matrix) && self.controls().quote_all => {
                        Quote::Always
                    }
                    None => Quote::Minimal,
                };
                let end = if j + 1 < width {
                    End::Delimiter
                } else {
                    pattern
                        .map_or_else(|| self.canonical_ending(), |p| p.ending)
                        .end()
                };
                let prepared = writer
                    .prepare(Some(text), quote, end, || stop.requested())
                    .map_err(failure)?;
                let size = prepared.needed();
                left.spend(Product, size).map_err(|_quantity| Code::Limit)?;
                out.try_reserve(size).map_err(|_reserve| Code::Limit)?;
                prepared.emit(|part| out.extend_from_slice(part));
            }
        }
        Ok(out)
    }

    fn reopen(
        &self,
        matrix: &[Vec<impl AsRef<str>>],
        render: Render<'_>,
        stop: &Cancellation,
        out: &[u8],
        mut left: Amounts,
    ) -> Result<(), Code> {
        use Quantity::{Cells, Rows};
        let width = matrix.first().map_or(0, Vec::len);
        // A reopened row is the same logical row. The second traversal
        // spends the remaining work and admits the output as fresh input.
        left.set(Cells, self.limits[Cells]);
        left.set(Rows, self.limits[Rows]);
        let summary =
            self.traverse::<Code>(out, false, stop, &mut left, Problem::code, |cell| {
                if matrix
                    .get(cell.row)
                    .and_then(|row| row.get(cell.column))
                    .map(AsRef::as_ref)
                    != Some(cell.value)
                {
                    return Err(Code::Evidence);
                }
                if let Render::Recover(shapes) = render {
                    let shape = &shapes[cell.row];
                    if shape.quoted[cell.column] != cell.quoted
                        || cell.ending.is_some_and(|end| end != shape.ending)
                    {
                        return Err(Code::Evidence);
                    }
                }
                Ok(())
            })?;
        if summary.records != matrix.len() || summary.width.unwrap_or(0) != width {
            return Err(Code::Evidence);
        }
        Ok(())
    }
}

/// Field reconstruction for an independent representation of a text source.
#[derive(Debug)]
pub struct Restorer<'a> {
    writer: Writer,
    out: &'a mut [u8],
    at: usize,
    stop: &'a Cancellation,
    left: Amounts,
}

impl Restorer<'_> {
    /// Restore one field with the supplied quoting choice and optional record ending.
    /// # Errors
    /// Refuse an impossible spelling, cancellation, a work or cell limit, or
    /// evidence that needs more than the declared source length.
    pub fn field(&mut self, text: &str, quoted: bool, ending: Option<Ending>) -> Result<(), Code> {
        self.left
            .spend(Quantity::Cells, 1)
            .map_err(|_quantity| Code::Limit)?;
        self.left
            .spend(Quantity::Work, 1)
            .map_err(|_quantity| Code::Limit)?;
        let quote = if quoted { Quote::Always } else { Quote::Bare };
        let end = ending.map_or(End::Delimiter, Ending::end);
        let prepared = self
            .writer
            .prepare(Some(text), quote, end, || self.stop.requested())
            .map_err(|error| {
                if error.kind == frame::Kind::Spelling {
                    Code::Type
                } else {
                    failure(error)
                }
            })?;
        if prepared.needed() > self.out.len() - self.at {
            return Err(Code::Evidence);
        }
        self.at += prepared.write(&mut self.out[self.at..]).map_err(failure)?;
        Ok(())
    }

    /// Finish a source with the expected byte count.
    /// # Errors
    /// Refuse unused bytes at the end of the destination.
    pub fn finish(self) -> Result<(), Code> {
        if self.at != self.out.len() {
            return Err(Code::Evidence);
        }
        Ok(())
    }
}
