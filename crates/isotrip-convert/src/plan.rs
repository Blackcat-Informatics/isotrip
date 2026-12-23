// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Cancellation, Ledger, Result, check_size, portable_limits};
use isotrip_rdf::Syntax;
use purrdf_deflate::{Level, gzip};

/// The interpretation of the innermost byte stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Uninterpreted octets.
    Bytes,
    /// Self-contained isotrip Archive.
    Itp,
    /// One RDF 1.2 grammar.
    Rdf(Syntax),
    /// Parquet records with verified physical data.
    #[cfg(feature = "parquet")]
    Parquet,
    /// CSV records.
    Csv,
    /// Ordinary JSON.
    Json,
    /// TOML document.
    Toml,
    /// YAML stream.
    Yaml,
    /// Markdown source.
    Markdown,
    /// Org document.
    Org,
    /// MIME message.
    Mime,
}

impl Format {
    /// Stable identifier for a conversion endpoint.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rdf(s) => s.token(),
            Self::Bytes => "bytes",
            Self::Itp => "itp",
            #[cfg(feature = "parquet")]
            Self::Parquet => "parquet",
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            Self::Org => "org",
            Self::Mime => "mime",
        }
    }
    pub(super) const fn media(self) -> &'static str {
        match self {
            #[cfg(feature = "parquet")]
            Self::Parquet => "application/vnd.apache.parquet",
            Self::Csv => "text/csv",
            Self::Json => "application/json",
            Self::Toml => "application/toml",
            Self::Yaml => "application/yaml",
            Self::Markdown => "text/markdown",
            Self::Org => "text/org",
            Self::Mime => "message/rfc822",
            _ => "application/octet-stream",
        }
    }
}

/// Policy for the inverse of a checked forward conversion.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Allow declared losses in a readable projection.
    #[default]
    Useful,
    /// Carry recovery evidence when needed.
    Sidecar,
    /// Refuse realized losses.
    Strict,
    /// Always retain a complete source unit.
    Archive,
}

/// A reversible transformation of any byte stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// RFC 1952 gzip members.
    Gzip,
}

/// A format with ordered encodings, innermost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The content interpretation.
    pub format: Format,
    /// Byte transformations in application order.
    pub encodings: Vec<Encoding>,
}

impl From<Format> for Endpoint {
    fn from(format: Format) -> Self {
        Self {
            format,
            encodings: Vec::new(),
        }
    }
}

impl std::str::FromStr for Endpoint {
    type Err = super::Error;
    fn from_str(name: &str) -> Result<Self> {
        let mut parts = name.split('.');
        let format = match parts.next() {
            Some("itp") => Format::Itp,
            Some("bytes") => Format::Bytes,
            #[cfg(feature = "parquet")]
            Some("parquet") => Format::Parquet,
            Some("csv") => Format::Csv,
            Some("json") => Format::Json,
            Some("toml") => Format::Toml,
            Some("yaml" | "yml") => Format::Yaml,
            Some("org") => Format::Org,
            Some("md" | "markdown") => Format::Markdown,
            Some("mime" | "eml") => Format::Mime,
            Some("trig" | "trig12") => Format::Rdf(Syntax::TriG),
            Some("ttl" | "turtle12") => Format::Rdf(Syntax::Turtle),
            Some("nq" | "nquads12") => Format::Rdf(Syntax::NQuads),
            Some("nt" | "ntriples12") => Format::Rdf(Syntax::NTriples),
            _ => return Err(format!("unknown format {name}").into()),
        };
        let mut endpoint = Self::from(format);
        for part in parts {
            if !matches!(part, "gz" | "gzip") {
                return Err(format!("unknown encoding {part}").into());
            }
            endpoint.encodings.push(Encoding::Gzip);
        }
        Ok(endpoint)
    }
}

fn unzip(bytes: &[u8]) -> Result<Vec<u8>> {
    Ok(gzip::decompress_with_limit(
        bytes,
        portable_limits().0.bytes as u64,
    )?)
}

impl Endpoint {
    pub(super) fn decode(
        &self,
        input: &[u8],
        ledger: &mut Ledger,
        stop: &Cancellation,
    ) -> Result<Vec<u8>> {
        check_size(input)?;
        let mut data = input.to_vec();
        for &Encoding::Gzip in self.encodings.iter().rev() {
            stop.check()?;
            data = unzip(&data)?;
            ledger.exact("gzip", "bytes", &data)?;
        }
        Ok(data)
    }

    pub(super) fn encode(
        &self,
        mut data: Vec<u8>,
        ledger: &mut Ledger,
        stop: &Cancellation,
    ) -> Result<Vec<u8>> {
        for &Encoding::Gzip in &self.encodings {
            stop.check()?;
            let encoded = gzip::compress(&data, Level::DEFAULT);
            check_size(&encoded)?;
            if unzip(&encoded)? != data {
                return Err("gzip verification failed".into());
            }
            data = encoded;
            ledger.exact("bytes", "gzip", &data)?;
        }
        Ok(data)
    }
}

/// Field names and RDF properties bound by a target declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Output name. Names must be unique and nonempty.
    pub name: String,
    /// Absolute IRI of an accepted predicate or superproperty.
    pub property: String,
}

/// Resolve predicate correspondences under the supplied RDFS schema.
/// Exact matches precede inferred matches. Ambiguous inferred matches are refused.
/// # Errors
/// Reject malformed declarations, failed closure or missing correspondences.
pub fn correspond(
    schema: &purrdf_core::RdfDataset,
    source: &[String],
    target: &[Field],
) -> Result<Vec<usize>> {
    use purrdf_core::TermRef;
    use purrdf_datalog::seminaive::EvalOptions;
    use purrdf_entail::{Materialization, materialize_with};
    let mut names = std::collections::BTreeSet::new();
    if target.is_empty()
        || target.len() > 1024
        || source.len() > 1024
        || target
            .iter()
            .any(|f| f.name.is_empty() || !names.insert(&f.name))
    {
        return Err("invalid field declaration".into());
    }
    let mut validation = purrdf_core::RdfDatasetBuilder::new();
    for iri in source.iter().chain(target.iter().map(|f| &f.property)) {
        validation.intern_iri(iri)?;
    }
    let options = EvalOptions::default()
        .with_max_stored_facts(100_000)
        .with_max_join_steps(2_000_000)
        .with_max_term_arena_bytes(8 << 20);
    let (closure, _) = materialize_with(schema, Materialization::Rdfs, &options, None)?;
    let mut pairs = std::collections::BTreeSet::new();
    for q in closure.quads() {
        if q.g.is_none()
            && matches!(
                closure.resolve(q.p),
                TermRef::Iri("http://www.w3.org/2000/01/rdf-schema#subPropertyOf")
            )
            && let (TermRef::Iri(a), TermRef::Iri(b)) = (closure.resolve(q.s), closure.resolve(q.o))
        {
            pairs.insert((a, b));
        }
    }
    target
        .iter()
        .map(|field| {
            if let Some(index) = source.iter().position(|s| s == &field.property) {
                return Ok(index);
            }
            let mut matches = source
                .iter()
                .enumerate()
                .filter(|(_, s)| pairs.contains(&(s.as_str(), field.property.as_str())));
            let Some((index, _)) = matches.next() else {
                return Err(format!("no correspondence for {}", field.name).into());
            };
            if matches.next().is_some() {
                return Err(format!("ambiguous correspondence for {}", field.name).into());
            }
            Ok(index)
        })
        .collect()
}

impl std::str::FromStr for Preset {
    type Err = super::Error;
    fn from_str(name: &str) -> Result<Self> {
        match name {
            "useful" => Ok(Self::Useful),
            "strict" => Ok(Self::Strict),
            "archive" => Ok(Self::Archive),
            "sidecar" => Ok(Self::Sidecar),
            _ => Err(format!("unknown tradeoff {name}").into()),
        }
    }
}
