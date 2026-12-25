// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stage absolute output and verify the reopened dataset before releasing it.

use std::io::{self, Write};

use isotrip_model::datasets_equal;
use purrdf_rdf::{
    NativeRdfFormat, SerializeGraph, SerializeOptions, SerializeReport, StatementLayer,
    empty_named_graphs_dropped, serialize_dataset_to_writer_with,
};

use purrdf_core::{
    DatasetView, FallibleDatasetView, RdfDataset, RdfDiagnostic, checkpointed_drain,
};

use super::names::{Naming, Presented};
use super::{Adapter, Cancellation, Error, Interrupt, Source, Syntax};

struct Staging<'a> {
    bytes: Vec<u8>,
    max: usize,
    stop: &'a Cancellation,
    refusal: Option<Error>,
}

impl Staging<'_> {
    fn append(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.stop.check()?;
        self.max
            .checked_sub(self.bytes.len())
            .and_then(|n| n.checked_sub(bytes.len()))
            .ok_or(Interrupt::Bytes)?;
        self.bytes.try_reserve(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

impl Write for Staging<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Err(error) = self.append(bytes) {
            self.refusal = Some(error);
            return Err(io::Error::other("RDF output refused"));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Serialize the whole dataset in `format` into `staged`.
fn serialize<D: DatasetView>(
    data: &D,
    format: NativeRdfFormat,
    staged: &mut Staging<'_>,
) -> Result<SerializeReport, RdfDiagnostic> {
    serialize_dataset_to_writer_with(
        data,
        format,
        None,
        &SerializeOptions {
            selection: SerializeGraph::Dataset,
            statement_layer: StatementLayer::Emit,
            jsonld_options: None,
        },
        staged,
    )
}

impl Adapter<'_> {
    /// Encode a dataset view without an external base. Reopen the staged bytes
    /// in the target grammar and compare them with the view under Profile U.
    ///
    /// Each blank node is written as `_:N`, where `N` is the key that an Archive
    /// of the view gives the node: its rank among the terms that the Archive
    /// dictionary holds, ordered by term identifier. Reifier and annotation rows
    /// are written as ordinary rows, and a row that occurs in more than one row
    /// family is written once, because an Archive carries no row kind. A source
    /// label never reaches the output, so the bytes are a function of the rows
    /// of the view, the order of its identifiers and the target. A unit read
    /// from RDF text and the unit read from its Archive write the same bytes,
    /// because the Archive reader restores a node as the label of its key and
    /// keeps the order of the dictionary. The comparison reads the view itself,
    /// so it holds one bijection between the nodes of the view and the nodes
    /// written.
    ///
    /// A frozen dataset, a pack reader and a composite all take this one path.
    /// No dataset is built from the view. Admission keeps one entry for each
    /// term identifier that a row or graph declaration reaches, and the
    /// comparison reads the view through canonical labelling. The transient
    /// copies are the `PurRDF` serializer's model of the view, which holds its
    /// own text of every distinct term and every row until serialization ends,
    /// the staged bytes, the dataset reopened from them and the labelling state
    /// of both sides: their constants and canonical lines. The serializer
    /// reserves table capacity for the [`term_count`] of the view, which counts
    /// terms that no row reaches and that admission does not charge.
    ///
    /// The status of the view is sampled before the first read and again after
    /// the comparison, so a view that fails at either checkpoint, or that stops
    /// yielding rows after a late failure, returns no bytes.
    ///
    /// A view that holds a blank node is walked once more, before the serializer
    /// reads it, to number its blank nodes. The walk holds one entry for each
    /// dictionary term until it has ranked them, and the serializer then reads
    /// the view through one entry for each blank node. A view with reifier or
    /// annotation rows is read once more to list those that no ordinary row
    /// repeats; only their identifiers are copied. Any other view reaches the
    /// serializer as it is. The numbering follows the order of the identifiers
    /// of the view, which a unit and a frozen copy of a view share, and which two
    /// views of one dataset can differ in.
    ///
    /// # Errors
    /// Refuses invalid or unrepresentable datasets, a view that cannot name its
    /// graphs, exhausted budgets, cancellation, codec errors, a refused output
    /// sink, a failed view ([`Error::Read`]) or a failed return comparison.
    ///
    /// [`term_count`]: purrdf_core::DatasetView::term_count
    pub fn write<V: FallibleDatasetView>(
        &self,
        data: &V,
        target: Syntax,
    ) -> Result<Vec<u8>, Error> {
        self.write_named(data, None, target)
    }

    /// Write `data` as [`Self::write`] does, naming each blank node by its key
    /// in `names` when it is given. `names` holds every blank node of `data`.
    pub(super) fn write_named<V: FallibleDatasetView>(
        &self,
        data: &V,
        names: Option<&RdfDataset>,
        target: Syntax,
    ) -> Result<Vec<u8>, Error> {
        checkpointed_drain(data, |data| self.stage(data, names, target)).map_err(Error::from)?
    }

    fn stage<V: FallibleDatasetView>(
        &self,
        data: &V,
        names: Option<&RdfDataset>,
        target: Syntax,
    ) -> Result<Vec<u8>, Error> {
        let blank = self.admit(data)?;
        let format = target.format();
        let (feature, count) = match target {
            Syntax::NTriples | Syntax::Turtle => ("named-graph", data.named_graphs().count()),
            Syntax::NQuads => (
                "empty-named-graph",
                empty_named_graphs_dropped(data, format, SerializeGraph::Dataset)
                    .map_err(Error::diagnostic)?
                    .len(),
            ),
            Syntax::TriG => ("", 0),
        };
        if count != 0 {
            return Err(Error::Graphs { feature, count });
        }
        let mut staged = Staging {
            bytes: Vec::new(),
            max: self.limits.output,
            stop: self.stop,
            refusal: None,
        };
        let statements = self.statements(data)?;
        let naming = match (blank, names) {
            (false, _) => None,
            (true, None) => Some(Naming::Own(self.keys(data)?)),
            (true, Some(names)) => Some(Naming::Of(names, self.keys(names)?)),
        };
        let result = if naming.is_none() && statements.is_empty() {
            serialize(data, format, &mut staged)
        } else {
            let presented = Presented {
                original: data,
                statements,
                naming,
            };
            serialize(&presented, format, &mut staged)
        };
        if let Some(error) = staged.refusal {
            return Err(error);
        }
        let report = result.map_err(Error::diagnostic)?;
        if report.statement_rows_dropped != 0
            || report.named_graph_rows_dropped != 0
            || report.directional_literals_dropped != 0
        {
            return Err(Error::Mismatch);
        }
        let verifier = Self {
            limits: super::RdfLimits {
                input: self.limits.output,
                ..self.limits
            },
            stop: self.stop,
        };
        let reopened = verifier.read(Source {
            syntax: target,
            bytes: &staged.bytes,
            base: None,
        })?;
        if !datasets_equal(data, reopened.as_ref(), self.limits.comparison, self.stop)? {
            return Err(Error::Mismatch);
        }
        self.stop.check()?;
        Ok(staged.bytes)
    }
}
