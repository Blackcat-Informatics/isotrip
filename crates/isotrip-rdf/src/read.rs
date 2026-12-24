// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Checked document ingestion with one blank scope per call.

use std::{
    io::{self, Read},
    sync::Arc,
};

use purrdf_core::{RdfDatasetBuilder, RdfLocation, ir::import::DatasetImporter};
use purrdf_iri::BaseIri;
use purrdf_lex::allocation::Ceiling;
use purrdf_rdf::{
    NativeParseError, ParseControlError, parse_dataset_controlled, parse_dataset_from_reader,
};

use super::{Adapter, Cancellation, Error, Interrupt, RdfDataset, RdfDiagnostic, Source, Syntax};

struct Input<'a> {
    bytes: &'a [u8],
    stop: &'a Cancellation,
}

impl Read for Input<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stop.check().map_err(io::Error::other)?;
        self.bytes.read(buffer)
    }
}

// The controlled parser retains its own errors under the acquisition grant.
// Copy only the diagnostic and location needed after that grant expires.
fn controlled(error: &ParseControlError<Interrupt>) -> Error {
    let failure = match error {
        ParseControlError::Control(stop) => return Error::Interrupted(*stop),
        ParseControlError::Native(NativeParseError::Position { .. }) => {
            return Error::Interrupted(Interrupt::Items);
        }
        ParseControlError::Native(native) => native,
    };
    match failure {
        NativeParseError::Diagnostic(detail) => Error::diagnostic(detail.clone()),
        NativeParseError::Storage(refusal) => Error::Storage(*refusal),
        NativeParseError::Utf8 { cause, .. } => Error::Utf8(*cause),
        NativeParseError::Base { cause } => Error::Base(cause.clone()),
        NativeParseError::Lexical {
            cause,
            line,
            column,
        } => located(
            RdfDiagnostic::from_native_cause("native-parse", cause.clone()),
            *line,
            *column,
        ),
        NativeParseError::Iri {
            cause,
            line,
            column,
        } => located(RdfDiagnostic::from_iri_cause(cause.clone()), *line, *column),
        NativeParseError::Composite(cause) => Error::diagnostic(cause.clone().into()),
        NativeParseError::SourceAssociation(cause) => Error::diagnostic(
            RdfDiagnostic::from_native_cause("native-source-association", *cause),
        ),
        // The compatible PurRDF releases differ in the refusals they declare.
        // One without its own arm keeps the parser's text and any position in it.
        _ => {
            let code = if matches!(failure, NativeParseError::UnsupportedFormat(_)) {
                "native-control-format"
            } else {
                "native-parse"
            };
            Error::diagnostic(RdfDiagnostic::error(code, failure.to_string()))
        }
    }
}

fn located(mut detail: RdfDiagnostic, line: u64, column: u32) -> Error {
    if line != 0 {
        let mut location = RdfLocation::default().with_line(line);
        if column != 0 {
            location = location.with_column(column);
        }
        detail = detail.with_location(location);
    }
    Error::diagnostic(detail)
}

impl Adapter<'_> {
    /// Parse one UTF-8 document and check the complete interchange model.
    /// Start a fresh scope for each read. Apply a base only in Turtle or `TriG`.
    ///
    /// # Errors
    /// Refuses invalid syntax, base, terms, cancellation, resource exhaustion
    /// or an incomplete model. No source lookup or format detection occurs.
    pub fn read(&self, source: Source<'_>) -> Result<Arc<RdfDataset>, Error> {
        self.stop.check()?;
        self.limits
            .input
            .checked_sub(source.bytes.len())
            .and_then(|n| n.checked_sub(source.base.map_or(0, str::len)))
            .ok_or(Interrupt::Bytes)?;
        if let Some(base) = source.base {
            BaseIri::parse(base)?;
        }
        str::from_utf8(source.bytes)?;
        let data = match source.syntax {
            Syntax::TriG | Syntax::Turtle => self.document(source)?,
            Syntax::NTriples | Syntax::NQuads => {
                let input = Input {
                    bytes: source.bytes,
                    stop: self.stop,
                };
                let result =
                    parse_dataset_from_reader(input, source.syntax.format().media_type(), None);
                self.stop.check()?;
                result.map_err(Error::diagnostic)?
            }
        };
        self.admit(data.as_ref())?;
        self.stop.check()?;
        Ok(data)
    }

    fn document(&self, source: Source<'_>) -> Result<Arc<RdfDataset>, Error> {
        let mut work = self.limits.parser_work;
        let owner = parse_dataset_controlled(
            source.bytes,
            source.syntax.format(),
            source.base,
            Ceiling(self.limits.parser_memory),
            |units| {
                self.stop.check()?;
                work = work.checked_sub(units).ok_or(Interrupt::Items)?;
                Ok(())
            },
        )
        .map_err(|failure| controlled(failure.cause()))?;
        self.stop.check()?;
        let view = owner.dataset().ok_or(Error::Mismatch)?;
        let mut builder = RdfDatasetBuilder::new();
        DatasetImporter::try_new(&mut builder, &view)?.try_append()?;
        builder.freeze().map_err(Error::diagnostic)
    }
}
