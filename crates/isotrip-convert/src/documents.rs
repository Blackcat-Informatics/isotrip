// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Engine, Format, Result, Unit, check_size};
use isotrip_rdf::{Source, Syntax};
use isotrip_value::{Encode, toml::Toml, yaml::Yaml};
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
            Format::Tree(_) | Format::Toml | Format::Yaml => &target.format,
            _ => &Format::tree(),
        };
        self.export(&self.value(source, value)?, target, preset)
    }

    /// Encode a Rust value through its native codec and admit the resulting document.
    /// # Errors
    /// Reject unsupported codecs or values and invalid document covers.
    pub fn value(&self, format: &Format, value: &(impl Encode + ?Sized)) -> Result<Unit> {
        self.stop.check()?;
        let limit = super::portable_limits().0.bytes;
        let mut bytes = super::limits::Output::new(limit);
        match format {
            Format::Tree(alias) => {
                let source = self.tree(alias)?.encode(value, limit, self.stop)?;
                return self.cover(format, source);
            }
            Format::Toml => isotrip_value::encode(&Toml::default(), value, &mut bytes)?,
            Format::Yaml => {
                Yaml::default().encode(value, &mut bytes)?;
            }
            _ => return Err("Rust value codec must be json, toml or yaml".into()),
        }
        let mut source = bytes.result?;
        self.stop.check()?;
        check_size(&source)?;
        source.shrink_to_fit();
        self.cover(format, source)
    }

    pub(super) fn document(&self, format: &Format, bytes: &[u8]) -> Result<Arc<RdfDataset>> {
        let id = "urn:isotrip:source";
        let (data, verified) = match format {
            Format::Tree(alias) => {
                use isotrip_json as j;
                let binding = self.tree(alias)?;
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
            Format::Toml => {
                use isotrip_toml as t;
                let p = t::Profile::standard()?;
                let doc = t::analyze(t::SourceDocument { id, bytes }, &p)?;
                let d = t::project(&doc, &p)?;
                let text = t::decode_document(&d, doc.id(), &p)?;
                (d, text.into_bytes())
            }
            Format::Yaml => {
                use isotrip_yaml as y;
                let p = y::Profile::standard()?;
                let doc = y::analyze(y::SourceDocument { id, bytes }, &p)?;
                let d = y::project(&doc, &p)?;
                let text = y::decode_stream(&d, doc.id(), &p)?;
                (Arc::new(d), text.into_bytes())
            }
            Format::Parts(alias) => self.part_document(self.parts(alias)?, bytes)?,
            Format::Org => {
                use isotrip_org as o;
                let p = o::Profile::new(
                    "urn:isotrip:org#",
                    &["TODO", "DONE"],
                    o::Limits {
                        bytes: 8 << 20,
                        nodes: 100_000,
                        depth: 64,
                    },
                )?;
                let doc = o::analyze(id, bytes, &p)?;
                let d = o::project(&doc, &p)?;
                let text = o::decode_document(&d, doc.id(), &p)?;
                (d, text.into_bytes())
            }
            Format::Markdown => self.markdown(id, bytes)?,
            _ => return Err("unsupported document format".into()),
        };
        if verified != bytes {
            return Err("document cover mismatch".into());
        }
        Ok(data)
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

    fn markdown(&self, id: &str, bytes: &[u8]) -> Result<(Arc<RdfDataset>, Vec<u8>)> {
        use isotrip_markdown as md;
        let p = md::Profile::new("isotrip", 1, md::Vocabulary::standard()?);
        let claims = md::slice_markdown(&md::SourceDocument { id, bytes }, &p)?;
        let mut triples = String::new();
        for claim in claims {
            triples.push_str(&claim.turtle);
            check_size(triples.as_bytes())?;
        }
        let d = self.adapter().read(Source {
            syntax: Syntax::NTriples,
            bytes: triples.as_bytes(),
            base: None,
        })?;
        let text = md::decode_document(&d, &p.vocabulary, id)?;
        Ok((d, text.into_bytes()))
    }
}
