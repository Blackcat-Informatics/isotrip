// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Cancellation, Ledger, Result, check_size, portable_limits};
use isotrip_rdf::Syntax;
use thin_rust_deflate::{Level, gzip};

/// The interpretation of the innermost byte stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    /// Uninterpreted octets.
    Bytes,
    /// Self-contained isotrip Archive.
    Itp,
    /// One RDF 1.2 grammar.
    Rdf(Syntax),
    /// A typed endpoint identified by a local storage binding.
    Typed(super::Alias),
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
    pub fn name(&self) -> &str {
        match self {
            Self::Rdf(s) => s.token(),
            Self::Bytes => "bytes",
            Self::Itp => "itp",
            Self::Typed(codec) => &codec.name,
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            Self::Org => "org",
            Self::Mime => "mime",
        }
    }
    pub(super) fn media(&self) -> &str {
        match self {
            Self::Typed(codec) => &codec.media,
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

impl Preset {
    /// The name that a request uses for the policy.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Useful => "useful",
            Self::Sidecar => "sidecar",
            Self::Strict => "strict",
            Self::Archive => "archive",
        }
    }
}

/// A reversible transformation of any byte stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// RFC 1952 gzip members.
    Gzip,
}

impl Encoding {
    fn named(name: &str) -> Option<Self> {
        matches!(name, "gz" | "gzip").then_some(Self::Gzip)
    }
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

impl Endpoint {
    /// Check a carrier spelling against builtin document names, encodings and
    /// the name of the shared unit in a loss record.
    #[must_use]
    pub fn reserved(name: &str) -> bool {
        name == "unit" || Encoding::named(name).is_some() || Self::resolve(name, |_| None).is_ok()
    }

    pub(super) fn resolve(
        name: &str,
        lookup: impl FnOnce(&str) -> Option<super::Alias>,
    ) -> Result<Self> {
        let mut parts = name.split('.');
        let format = match parts.next() {
            Some("itp") => Format::Itp,
            Some("bytes") => Format::Bytes,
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
            Some(token) => {
                Format::Typed(lookup(token).ok_or_else(|| format!("unknown format {name}"))?)
            }
            None => return Err(format!("unknown format {name}").into()),
        };
        let mut endpoint = Self::from(format);
        for part in parts {
            endpoint
                .encodings
                .push(Encoding::named(part).ok_or_else(|| format!("unknown encoding {part}"))?);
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
    pub(super) fn decode<'a>(
        &self,
        input: &'a [u8],
        ledger: &mut Ledger,
        stop: &Cancellation,
    ) -> Result<std::borrow::Cow<'a, [u8]>> {
        if self.format.codec().is_none() || !self.encodings.is_empty() {
            check_size(input)?;
        }
        let mut data = std::borrow::Cow::Borrowed(input);
        for &Encoding::Gzip in self.encodings.iter().rev() {
            stop.check()?;
            // The decompressor verified the length and checksum trailer of
            // every member, so the decoded bytes are the ones that were packed.
            data = std::borrow::Cow::Owned(unzip(&data)?);
            ledger.exact("gzip", "bytes", &data, true)?;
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
            let reproduced = unzip(&encoded)? == data;
            ledger.exact("bytes", "gzip", &encoded, reproduced)?;
            data = encoded;
        }
        Ok(data)
    }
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
