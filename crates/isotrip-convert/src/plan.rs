// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Cancellation, Ledger, Result, check_size, portable_limits};
use isotrip_rdf::Syntax;
use thin_rust_deflate::{Level, gzip};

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
    Parquet,
    /// An Arrow IPC stream with verified physical data. It needs a declared
    /// physical binding.
    Arrow,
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
            Self::Parquet => "parquet",
            Self::Arrow => "arrow",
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
            Self::Parquet => "application/vnd.apache.parquet",
            Self::Arrow => "application/vnd.apache.arrow.stream",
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
            Some("parquet") => Format::Parquet,
            Some("arrow" | "arrow-ipc") => Format::Arrow,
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
    pub(super) fn decode<'a>(
        &self,
        input: &'a [u8],
        ledger: &mut Ledger,
        stop: &Cancellation,
    ) -> Result<std::borrow::Cow<'a, [u8]>> {
        check_size(input)?;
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
