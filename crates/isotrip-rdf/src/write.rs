// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stage absolute output and verify the reopened dataset before releasing it.

use std::io::{self, Write};

use isotrip_model::datasets_equal;
use purrdf_rdf::{
    SerializeGraph, SerializeOptions, StatementLayer, empty_named_graphs_dropped,
    serialize_dataset_to_writer_with,
};

use purrdf_core::{FallibleDatasetView, checkpointed_drain};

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

impl Adapter<'_> {
    /// Encode a dataset view without an external base. Reopen the staged bytes
    /// in the target grammar and compare them with the view under Profile U.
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
        checkpointed_drain(data, |data| self.stage(data, target)).map_err(Error::from)?
    }

    fn stage<V: FallibleDatasetView>(&self, data: &V, target: Syntax) -> Result<Vec<u8>, Error> {
        self.admit(data)?;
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
        let result = serialize_dataset_to_writer_with(
            data,
            format,
            None,
            &SerializeOptions {
                selection: SerializeGraph::Dataset,
                statement_layer: StatementLayer::Emit,
                jsonld_options: None,
            },
            &mut staged,
        );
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
