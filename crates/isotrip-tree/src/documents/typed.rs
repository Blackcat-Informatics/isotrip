// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed projection is explicit. A structural read never resolves application scalars.
use super::{Binding, Source, assignment, scan_error, stream, typed};
use crate::{
    Error,
    operation::flow::lex,
    refusal,
    typed::{Output, REPRESENTATIONS},
};
use isotrip_format::{
    Amounts, Cancellation, Code, Direction, DocumentRules, Feature, Plan, Quantity,
};
use isotrip_value::{
    Codec, Decode, Encode, ModelError, ModelErrorKind, ModelPath, ReadHint, Sink, ValueReader,
    ValueWriter,
};
use std::error::Error as _;

fn classified(plan: &Plan, error: &ModelError) -> Option<Error> {
    if let Some((representation, _)) = error.representation()
        && let Some((_, feature)) = REPRESENTATIONS.iter().find(|(r, _)| *r == representation)
    {
        return Some(refusal(plan, *feature));
    }
    if matches!(
        error.kind(),
        ModelErrorKind::Storage(_) | ModelErrorKind::InputLimit { .. }
    ) {
        return Some(Code::Limit.into());
    }
    if let Some(cause) = error.source() {
        if cause.is::<assignment::Limit>()
            || matches!(
                cause.downcast_ref::<stream::key::Refusal>(),
                Some(stream::key::Refusal::Depth { .. } | stream::key::Refusal::Output { .. })
            )
        {
            return Some(Code::Limit.into());
        }
        if matches!(
            cause.downcast_ref::<lex::EmitError>(),
            Some(
                lex::EmitError::Allocation { .. }
                    | lex::EmitError::Output { .. }
                    | lex::EmitError::Storage(_)
            )
        ) {
            return Some(Code::Limit.into());
        }
        if let Some(e) = cause.downcast_ref::<lex::Error>() {
            return Some(scan_error(e).into());
        }
    }
    None
}

fn failure(plan: &Plan, error: ModelError) -> Error {
    classified(plan, &error).unwrap_or(Error::Model(error))
}

fn stream_error(plan: &Plan, error: stream::Error) -> Error {
    match &error.kind {
        stream::ErrorKind::Cancelled => Code::Cancel.into(),
        stream::ErrorKind::Model(cause) => {
            classified(plan, cause).unwrap_or_else(|| Error::TypedStream(Box::new(error)))
        }
        stream::ErrorKind::Syntax(error) => scan_error(error).into(),
        stream::ErrorKind::OutputDocuments { .. } => Code::Limit.into(),
        stream::ErrorKind::MissingDocument | stream::ErrorKind::MultipleDocuments => {
            Code::Type.into()
        }
    }
}

impl Binding {
    fn output(&self) -> Result<Output, Code> {
        self.plan(Direction::Write)?;
        Ok(Output {
            bytes: Vec::new(),
            limit: self.receiver.limits[Quantity::Product].min(self.controls()?.bytes as usize),
            exceeded: false,
        })
    }

    fn tables(&self) -> Result<assignment::Assignment, Code> {
        let mut bounds = Self::assignment_bounds(self.controls()?, &self.receiver.limits);
        bounds.max_source_bytes = bounds
            .max_source_bytes
            .min(self.receiver.limits[Quantity::Product] as u64);
        // Extensions are collected for reads only, so the read plan decides the range.
        let wide = self.plan(Direction::Read)?.feature(Feature::WideInteger);
        let integers = if wide.is_ok() {
            assignment::Integers::Unsigned
        } else {
            assignment::Integers::Signed
        };
        Ok(assignment::Assignment::new(bounds).integers(integers))
    }

    fn stream(&self) -> Result<stream::Stream, Code> {
        let d = self.controls()?;
        let DocumentRules::Stream(s) = &d.rules else {
            return Err(Code::Capability);
        };
        let (read, write) = typed(
            Self::stream_bounds(d, s, &self.receiver.limits),
            s,
            &self.receiver.limits,
        );
        Ok(stream::Stream { read, write })
    }

    fn typed_stream(&self, syntax: &lex::SyntaxStream<'_>) -> Result<stream::Stream, Code> {
        let codec = self.stream()?;
        if syntax.documents().len() > codec.read.syntax.max_documents {
            return Err(Code::Limit);
        }
        Ok(codec)
    }

    /// Decode one typed document. Borrowed fields keep the lifetime of the input.
    /// # Errors
    /// Reject missing or additional roots, excluded representations, limits and model failures.
    pub fn decode<'a, T: Decode<'a>>(
        &self,
        bytes: &'a [u8],
        stop: &Cancellation,
    ) -> Result<T, Error> {
        let plan = self.plan(Direction::Read)?;
        let mut left = self.receiver.limits;
        let value = match self.scan(bytes, &mut left, stop, assignment::Retain::Nodes)? {
            Source::Assignments(_, (nodes, _, _)) => {
                let mut reader = assignment::read::reader(
                    nodes,
                    Self::assignment_bounds(self.controls()?, &self.receiver.limits)
                        .max_model_bytes,
                );
                let path = ModelPath::root();
                let value = T::decode(&path, &mut reader).map_err(|e| failure(plan, e))?;
                if reader
                    .read(&path, ReadHint::Any)
                    .map_err(|e| failure(plan, e))?
                    .is_some()
                {
                    return Err(Code::Type.into());
                }
                value
            }
            Source::Stream(syntax) => self
                .typed_stream(&syntax)?
                .single(&syntax)
                .map_err(|e| stream_error(plan, e))?,
        };
        stop.check().map_err(|_stop| Code::Cancel)?;
        Ok(value)
    }

    /// Decode all stream roots in order with one shared numeric account.
    /// # Errors
    /// Refuse another model, malformed data, missing operations, limits and excluded values.
    pub fn decode_stream<'a, T: Decode<'a>>(
        &self,
        bytes: &'a [u8],
        stop: &Cancellation,
    ) -> Result<Vec<T>, Error> {
        let plan = self.plan(Direction::Read)?;
        let Source::Stream(syntax) = self.read(bytes, stop)? else {
            return Err(Code::Capability.into());
        };
        self.typed_stream(&syntax)?
            .many(&syntax, stop)
            .map_err(|e| stream_error(plan, e))
    }

    /// Write one typed document and reopen the result under the selected traversal.
    /// # Errors
    /// Refuse unsupported values, limits, missing operations and invalid output.
    pub fn encode(
        &self,
        value: &(impl Encode + ?Sized),
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        stop.check().map_err(|_stop| Code::Cancel)?;
        let mut out = self.output()?;
        let plan = self.plan(Direction::Write)?;
        match &self.controls()?.rules {
            DocumentRules::Assignments => isotrip_value::encode(&self.tables()?, value, &mut out)
                .map_err(|e| failure(plan, e))?,
            DocumentRules::Stream(_) => return self.encode_stream(std::iter::once(value), stop),
        }
        self.read(&out.bytes, stop)?;
        Ok(out.bytes)
    }

    /// Write a complete stream and admit all output under the same declaration.
    /// # Errors
    /// Reject a non-stream model, refused values, unavailable operations or exhausted ceilings.
    pub fn encode_stream<'a, T: Encode + ?Sized + 'a>(
        &self,
        values: impl IntoIterator<Item = &'a T>,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        stop.check().map_err(|_stop| Code::Cancel)?;
        let mut out = self.output()?;
        let plan = self.plan(Direction::Write)?;
        let mut input = values.into_iter();
        let remaining = std::iter::from_fn(|| if stop.requested() { None } else { input.next() });
        self.stream()?
            .encode_stream(remaining, &mut out)
            .map_err(|e| {
                if out.exceeded {
                    Code::Limit.into()
                } else {
                    stream_error(plan, e)
                }
            })?;
        self.read(&out.bytes, stop)?;
        Ok(out.bytes)
    }

    /// Read native typed values and emit a fresh spelling with the same codec.
    /// With stream mode disabled, require exactly one root.
    /// # Errors
    /// Reject unsupported forms, typed errors, cancellation and exhausted ceilings.
    pub fn rewrite(
        &self,
        bytes: &[u8],
        multiple: bool,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let mut out = self.output()?;
        let plan = self.plan(Direction::Read)?;
        let mut left = self.receiver.limits;
        let source = self.scan(bytes, &mut left, stop, crate::assignment::Retain::Nodes)?;
        let mut copy =
            |reader: &mut dyn ValueReader<'_>, writer: &mut dyn ValueWriter| -> Result<(), Error> {
                transfer(reader, writer, plan, &mut left, stop)
            };
        match source {
            Source::Assignments(_, (nodes, _, _)) => {
                if multiple {
                    return Err(Code::Capability.into());
                }
                let codec = self.tables()?;
                let mut reader = assignment::read::reader(
                    nodes,
                    Self::assignment_bounds(self.controls()?, &self.receiver.limits)
                        .max_model_bytes,
                );
                let mut writer = codec.writer(&mut out).map_err(|e| failure(plan, e))?;
                copy(&mut reader, &mut writer)?;
            }
            Source::Stream(syntax) => {
                let codec = self.typed_stream(&syntax)?;
                if !multiple && syntax.documents().len() != 1 {
                    return Err(Code::Type.into());
                }
                let mut core = codec.core(&syntax).map_err(|e| stream_error(plan, e))?;
                for doc in syntax.documents() {
                    let mut reader = stream::reader::Reader::new(&syntax, &mut core, doc.root);
                    let mut writer = stream::writer::Writer::new(codec.write);
                    copy(&mut reader, &mut writer)?;
                    reader
                        .release(&ModelPath::root())
                        .map_err(|e| failure(plan, e))?;
                    out.write_all_bytes(writer.output.as_bytes())
                        .map_err(|_io| Code::Limit)?;
                }
            }
        }
        self.scan(&out.bytes, &mut left, stop, assignment::Retain::Nodes)?;
        Ok(out.bytes)
    }
}

fn transfer(
    reader: &mut dyn ValueReader<'_>,
    writer: &mut dyn ValueWriter,
    plan: &Plan,
    left: &mut Amounts,
    stop: &Cancellation,
) -> Result<(), Error> {
    let path = ModelPath::root();
    while let Some(event) = reader
        .read(&path, ReadHint::Any)
        .map_err(|e| failure(plan, e))?
    {
        stop.check().map_err(|_stop| Code::Cancel)?;
        left.spend(Quantity::Work, 1).map_err(|_q| Code::Limit)?;
        writer.write(&path, event).map_err(|e| failure(plan, e))?;
    }
    writer.finish(&path).map_err(|e| failure(plan, e))
}
