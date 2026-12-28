// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Engine, Format, Result, Unit};
use isotrip_markdown::{
    self as md, MarkdownError as SliceError, ProjectionCost, SyntaxError, Vocabulary,
};
use isotrip_rdf::Source;
use isotrip_value::Encode;
use purrdf_core::RdfDataset;
use std::sync::Arc;

impl Engine<'_> {
    /// Project a Rust value with the requested policy and encoding stack.
    /// Select the target model codec when available. Other targets use a JSON source cover.
    /// # Errors
    /// Propagate unrepresentable values, missing correspondences and verification failures.
    pub fn convert_value(
        &self,
        value: &(impl Encode + ?Sized),
        target: &super::Endpoint,
        preset: super::Preset,
    ) -> Result<super::Product> {
        let source = match target.format {
            Format::Tree(_) | Format::Documents(_) => &target.format,
            _ => &Format::tree(),
        };
        self.export(&self.value(source, value)?, target, preset)
    }

    /// Encode a Rust value through its native codec and admit the resulting document.
    /// # Errors
    /// Reject unsupported codecs or values and invalid document covers.
    pub fn value(&self, format: &Format, value: &(impl Encode + ?Sized)) -> Result<Unit> {
        self.stop.check()?;
        let source = match format {
            Format::Tree(alias) => {
                let binding = self.tree(alias)?;
                binding.encode(
                    value,
                    binding
                        .bounds()
                        .max_source_bytes
                        .try_into()
                        .map_err(|_overflow| isotrip_format::Code::Limit)?,
                    self.stop,
                )?
            }
            Format::Documents(alias) => self.document_tree(alias)?.encode(value, self.stop)?,
            _ => return Err(isotrip_format::Code::Capability.into()),
        };
        self.cover(format, source)
    }

    pub(super) fn document(&self, format: &Format, bytes: &[u8]) -> Result<Arc<RdfDataset>> {
        let (data, verified) = match format {
            Format::Tree(alias) => {
                use isotrip_json as j;
                let binding = self.tree(alias)?;
                let isotrip_format::Storage::Tree(controls) =
                    binding.plan(isotrip_format::Direction::Read)?.storage()
                else {
                    return Err(isotrip_format::Code::Bind.into());
                };
                let id = &controls.source;
                let refused = |error| -> super::Error {
                    match error {
                        j::JsonError::Binding(cause) => cause.into(),
                        j::JsonError::Limit { .. } => isotrip_format::Code::Limit.into(),
                        other => other.into(),
                    }
                };
                let p = j::Profile::for_binding(binding).map_err(refused)?;
                let doc = j::analyze_with(j::SourceDocument { id, bytes }, &p, binding, self.stop)
                    .map_err(refused)?;
                let d = j::project(&doc, &p)?;
                let text = j::decode_with(&d, doc.id(), &p, binding, self.stop).map_err(refused)?;
                (d, text.into_bytes())
            }
            Format::Documents(alias) => {
                self.configured_document(self.document_tree(alias)?, bytes)?
            }
            Format::Parts(alias) => self.part_document(self.parts(alias)?, bytes)?,
            Format::Outline(alias) => self.outline_document(self.outline(alias)?, bytes)?,
            _ => return Err(isotrip_format::Code::Capability.into()),
        };
        if verified != bytes {
            return Err("document cover mismatch".into());
        }
        Ok(data)
    }

    fn configured_document(
        &self,
        binding: &isotrip_tree::documents::Binding,
        bytes: &[u8],
    ) -> Result<(Arc<RdfDataset>, Vec<u8>)> {
        use isotrip_format::{Code, DocumentRules, Quantity};
        let controls = binding.controls()?;
        let id = &controls.source;
        if bytes.len() > binding.limits()[Quantity::Product] {
            return Err(Code::Limit.into());
        }
        match &controls.rules {
            DocumentRules::Assignments => {
                use isotrip_toml::{self as t, TomlError as Fault};
                let refused = |e: Fault| -> super::Error {
                    match e {
                        Fault::Binding(cause) => cause.into(),
                        Fault::Parse(error) => isotrip_tree::Error::Assignment(error).into(),
                        Fault::Storage(_) => Code::Limit.into(),
                        other => other.into(),
                    }
                };
                let p = t::Profile::selected(binding).map_err(refused)?;
                let doc =
                    t::analyze(t::SourceDocument { id, bytes }, &p, self.stop).map_err(refused)?;
                let d = t::project(&doc, &p).map_err(refused)?;
                let text = t::decode_document(&d, doc.id(), &p, self.stop).map_err(refused)?;
                Ok((d, text.into_bytes()))
            }
            DocumentRules::Stream(_) => {
                use isotrip_yaml::{self as y, YamlError as Fault};
                let refused = |e: Fault| -> super::Error {
                    match e {
                        Fault::Binding(cause) => cause.into(),
                        Fault::Syntax(error) => isotrip_tree::Error::Stream(error).into(),
                        Fault::Utf8 { .. } => Code::Type.into(),
                        Fault::Limit { .. } | Fault::Storage(_) => Code::Limit.into(),
                        other => other.into(),
                    }
                };
                let p = y::Profile::selected(binding).map_err(refused)?;
                let doc =
                    y::analyze(y::SourceDocument { id, bytes }, &p, self.stop).map_err(refused)?;
                let d = y::project(&doc, &p).map_err(refused)?;
                let text = y::decode_stream(&d, doc.id(), &p, self.stop).map_err(refused)?;
                Ok((Arc::new(d), text.into_bytes()))
            }
        }
    }

    fn part_document(
        &self,
        binding: &isotrip_parts::Binding,
        bytes: &[u8],
    ) -> Result<(Arc<RdfDataset>, Vec<u8>)> {
        use isotrip_mime as m;
        use m::MimeError::{Binding, Limit};
        let refused = |error| -> super::Error {
            match error {
                Binding(cause) => cause.into(),
                Limit { .. } => isotrip_format::Code::Limit.into(),
                other => other.into(),
            }
        };
        let controls = binding.controls()?;
        let p = m::Profile::new(
            &controls.profile,
            m::Vocabulary::under(&controls.namespace)?,
            controls.extent,
        )?;
        let doc = m::analyze_with(
            m::SourceDocument {
                id: &controls.source,
                bytes,
            },
            &p,
            binding,
            self.stop,
        )
        .map_err(refused)?;
        let d = m::project_with(&doc, &p, self.stop).map_err(refused)?;
        let text = m::decode_with(&d, doc.id(), &p, binding, self.stop).map_err(refused)?;
        Ok((d, text))
    }

    fn outline_document(
        &self,
        binding: &isotrip_outline::Binding,
        bytes: &[u8],
    ) -> Result<(Arc<RdfDataset>, Vec<u8>)> {
        use isotrip_format::{Code, Direction, OutlineRules, Quantity};
        let controls = binding.controls()?;
        let plan = binding.plan(Direction::Read)?;
        let refused = |code: Code| -> super::Error {
            if code == Code::Excluded {
                isotrip_outline::Excluded(plan.pin().clone()).into()
            } else {
                code.into()
            }
        };
        let id = &controls.source;
        if bytes.len() > binding.limits()[Quantity::Product] {
            return Err(Code::Limit.into());
        }
        match &controls.rules {
            OutlineRules::Headings(_) => {
                use isotrip_org::{self as o, OrgError as Fault};
                let fail = |e: Fault| -> super::Error {
                    match e {
                        Fault::Binding(code) => refused(code),
                        Fault::Limit(..) => Code::Limit.into(),
                        Fault::Utf8(_) => Code::Type.into(),
                        other => other.into(),
                    }
                };
                let p = o::Profile::selected(binding, self.stop).map_err(fail)?;
                let doc = o::analyze(id, bytes, &p).map_err(fail)?;
                let d = o::project(&doc, &p).map_err(fail)?;
                let text = o::decode_document(&d, doc.id(), &p).map_err(fail)?;
                Ok((d, text.into_bytes()))
            }
            OutlineRules::Blocks(rules) => {
                let mut p = md::Profile::new(
                    &rules.profile,
                    rules.version,
                    Vocabulary::under(&controls.namespace)?,
                );
                p.max_bytes = rules.max_bytes as usize;
                p.overlap = rules.overlap as usize;
                p.context_bytes = rules.context_bytes as usize;
                let source = std::str::from_utf8(bytes).map_err(|_cause| Code::Type)?;
                let scan = binding.scan(source, self.stop).map_err(refused)?;
                let (doc, cost) = md::analyze_syntax_with(
                    id,
                    &scan,
                    &p,
                    Some(binding.limits()[Quantity::Quads]),
                    &|| self.stop.check().is_err(),
                )
                .map_err(|e| -> super::Error {
                    match e {
                        SliceError::Syntax(SyntaxError::Limit { .. }) => Code::Limit.into(),
                        SliceError::Syntax(SyntaxError::Cancelled) => Code::Cancel.into(),
                        other => other.into(),
                    }
                })?;
                let triples = self.claims(binding, &scan, &doc, cost)?;
                let d = self.rdf.adapter(self.stop).read(Source {
                    syntax: self.grammar(
                        isotrip_rdf::internal(isotrip_format::DatasetUse::Claims).alias(),
                    )?,
                    bytes: triples.as_bytes(),
                    base: None,
                })?;
                let text = md::decode_document(&d, &p.vocabulary, id)?;
                Ok((d, text.into_bytes()))
            }
        }
    }

    fn claims(
        &self,
        binding: &isotrip_outline::Binding,
        scan: &isotrip_outline::syntax::SyntaxDocument<'_>,
        doc: &md::Document<'_>,
        cost: ProjectionCost,
    ) -> Result<String> {
        use isotrip_format::{Code, Quantity};
        let mut left = *binding.limits();
        for (q, amount) in [
            (
                Quantity::Work,
                usize::try_from(scan.work).map_err(|_range| Code::Limit)?,
            ),
            (Quantity::Scratch, scan.auxiliary_bytes),
            (Quantity::Work, cost.work),
            (Quantity::Scratch, cost.auxiliary_bytes),
        ] {
            left.spend(q, amount).map_err(|_cause| Code::Limit)?;
        }
        let mut triples = String::new();
        md::visit_claims(doc, |claim| -> Result<()> {
            self.stop.check()?;
            let lines = claim.turtle;
            for (q, amount) in [
                (Quantity::Work, lines.len()),
                (Quantity::Quads, lines.lines().count()),
            ] {
                left.spend(q, amount).map_err(|_cause| Code::Limit)?;
            }
            // The current claim stays live until its bytes reach the output.
            // Only output capacity remains charged between claims.
            let available = left[Quantity::Scratch]
                .checked_sub(lines.capacity())
                .ok_or(Code::Limit)?;
            let capacity = triples.capacity();
            let needed = triples.len().checked_add(lines.len()).ok_or(Code::Limit)?;
            if needed > capacity {
                let growth = (needed - capacity).max(capacity.min(available));
                if growth > available {
                    return Err(Code::Limit.into());
                }
                left.spend(Quantity::Scratch, growth)
                    .map_err(|_cause| Code::Limit)?;
                triples
                    .try_reserve_exact(capacity - triples.len() + growth)
                    .map_err(|_cause| Code::Limit)?;
            }
            triples.push_str(&lines);
            Ok(())
        })?;
        Ok(triples)
    }
}
