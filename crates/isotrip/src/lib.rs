// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Portable 0.3 operation boundary. Verify using exact control bytes and
//! independently supplied artifacts. No operation consults a global store.

pub use isotrip_convert as convert;
mod chain;
mod command;
mod compound;
pub use command::execute;
pub use compound::transcode;
mod parquet;
pub use parquet::{engine, parquet_unit};
mod control;
pub use chain::{Chain, Step};
mod csv;
mod ledger;
mod operations;
mod routes;
mod transfer;

use control::{Control, ORDER, Observations};
use ledger::Gap;
use purrdf_lex::json;
use serde::{Serialize, de::DeserializeOwned};

pub use control::Method;
pub use isotrip_model::{Cancellation, ComparisonLimits, Limits};
pub use isotrip_wire::{FileLimits, PriorStore};
pub use transfer::{Artifacts, Exchange, Plan};

/// Diagnostic bound to a malformed control or unsuccessful attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]

pub struct Failure {
    /// Stable Core or binary refusal code.
    pub code: String,
    /// Zero-based enclosing record, if known.
    pub record: Option<String>,
    /// Absolute byte origin when available.
    pub offset: Option<String>,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code)
    }
}

impl std::error::Error for Failure {}

#[derive(Debug, Clone, Copy)]
enum Code {
    Profile,
    Table,
    Utf8,
    Evidence,
    Loss,
    Limit,
    Cancel,
    Chain,
    Selection,
    Route,
    Bind,
    Prior,
    Context,
    Type,
    Schema,
    Term,
    Ownership,
    Version,
}

impl From<Code> for Failure {
    fn from(code: Code) -> Self {
        Self {
            code: format!("E_{code:?}").to_ascii_uppercase(),
            record: None,
            offset: None,
        }
    }
}

impl From<isotrip_wire::Error> for Failure {
    fn from(error: isotrip_wire::Error) -> Self {
        Self {
            code: error.code.to_string(),
            record: error.record.map(|n| n.to_string()),
            offset: Some(error.offset.to_string()),
        }
    }
}

/// A bounded operation result. No products accompany an error.
pub type Result<T> = std::result::Result<T, Failure>;

/// Receiver-selected authority. Only listed methods and losses are available.
/// These permissions are intersected with each request, never extended by it.
#[derive(Debug)]
pub struct Context<'a> {
    /// Per-document logical limits including item counts and encoded bytes.
    pub limits: Limits,
    /// Complete reader and writer ceilings. Require schema pins independently.
    pub file: FileLimits<'a>,
    /// Native parser, dataset and output ceilings.
    pub rdf: isotrip_rdf::RdfLimits,
    /// Independently available prior packages.
    pub store: &'a PriorStore,
    /// Methods allowed by the caller.
    pub methods: &'a [Method],
    /// Exact features allowed to remain lost.
    pub waivers: &'a [&'a str],
    /// Cooperative cancellation for every stage.
    pub stop: &'a Cancellation,
}

struct Request<'a> {
    bytes: &'a [u8],
    control: Control,
    input: String,
}

struct Witness {
    role: &'static str,
    format: &'static str,
    bytes: Vec<u8>,
}

impl Witness {
    fn residual(format: &'static str, bytes: Vec<u8>) -> Self {
        Self {
            role: "residual",
            format,
            bytes,
        }
    }
    fn archive(format: &'static str, bytes: Vec<u8>) -> Self {
        Self {
            role: "archive",
            format,
            bytes,
        }
    }
}

struct Delivery<'a> {
    method: Method,
    primary: &'a [u8],
    witness: Option<&'a Witness>,
}

struct Recipe {
    primary: Vec<u8>,
    witness: Option<Witness>,
    method: Option<Method>,
    gaps: Vec<Gap>,
    facts: Observations,
    failure: Option<Failure>,
}

impl Recipe {
    fn new(primary: Vec<u8>, method: Option<Method>) -> Self {
        Self {
            primary,
            witness: None,
            method,
            gaps: Vec::new(),
            failure: None,
            facts: Observations::default(),
        }
    }
}

struct Buffer<'a> {
    bytes: Vec<u8>,
    ceiling: usize,
    stop: &'a Cancellation,
}

impl std::io::Write for Buffer<'_> {
    fn write(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        if self.stop.requested() || chunk.len() > self.ceiling - self.bytes.len() {
            return Err(std::io::Error::other("output refused"));
        }
        self.bytes
            .try_reserve(chunk.len())
            .map_err(std::io::Error::other)?;
        self.bytes.extend_from_slice(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Progress<'a>(&'a Cancellation);

impl json::ReadObserver for Progress<'_> {
    fn advance(&mut self, _bytes: usize) -> bool {
        !self.0.requested()
    }
}

impl Context<'_> {
    fn check(&self) -> Result<()> {
        self.stop.check().map_err(|_cancel| Code::Cancel.into())
    }

    fn input(&self, bytes: &[u8]) -> Result<()> {
        self.check()?;
        if bytes.len() > self.limits.bytes {
            return Err(Code::Limit.into());
        }
        Ok(())
    }

    fn validate_json(&self, bytes: &[u8], invalid: Code) -> Result<()> {
        self.input(bytes)?;
        let text = std::str::from_utf8(bytes).map_err(|_utf8| Code::Utf8)?;
        let limits = json::Limits {
            unique_members: true,
            max_depth: 64,
            max_values: self.limits.items as u64,
            ..json::Limits::DEFAULT
        };
        let mut progress = Progress(self.stop);
        let mut reader = json::Reader::new_observed(text, limits, &mut progress);
        reader
            .read_value()
            .and_then(|_| reader.finish())
            .map_err(|error| match error.kind() {
                json::ErrorKind::Interrupted => Code::Cancel,
                json::ErrorKind::Depth { .. }
                | json::ErrorKind::Values { .. }
                | json::ErrorKind::StringBytes { .. }
                | json::ErrorKind::Storage(_) => Code::Limit,
                _ => invalid,
            })?;
        self.check()
    }

    fn parse<T: DeserializeOwned>(&self, bytes: &[u8], invalid: Code) -> Result<T> {
        self.validate_json(bytes, invalid)?;
        let value = serde_json::from_slice(bytes).map_err(|_value| invalid)?;
        self.check()?;
        Ok(value)
    }

    fn serialize<T: Serialize + ?Sized>(&self, value: &T, pretty: bool) -> Result<Vec<u8>> {
        use std::io::Write;
        self.check()?;
        let mut output = Buffer {
            bytes: Vec::new(),
            ceiling: self.limits.bytes,
            stop: self.stop,
        };
        let result = if pretty {
            serde_json::to_writer_pretty(&mut output, value)
        } else {
            serde_json::to_writer(&mut output, value)
        };
        self.check()?;
        result.map_err(|e| {
            if e.is_io() {
                Code::Limit
            } else {
                Code::Evidence
            }
        })?;
        if pretty {
            output.write_all(b"\n").map_err(|_limit| Code::Limit)?;
        }
        self.validate_json(&output.bytes, Code::Evidence)?;
        Ok(output.bytes)
    }

    fn json<T: Serialize + ?Sized>(&self, value: &T) -> Result<Vec<u8>> {
        self.serialize(value, false)
    }

    fn pretty<T: Serialize + ?Sized>(&self, value: &T) -> Result<Vec<u8>> {
        self.serialize(value, true)
    }

    fn hash(&self, bytes: &[u8]) -> Result<String> {
        self.input(bytes)?;
        Ok(isotrip_wire::Hex(&isotrip_wire::hash(&[bytes], self.stop)?).to_string())
    }

    fn commit(&self, bytes: &[u8]) -> Result<String> {
        Ok(format!("file-sha256:{}", self.hash(bytes)?))
    }

    fn control(&self, bytes: &[u8]) -> Result<Control> {
        self.input(bytes)?;
        if !bytes.trim_ascii_start().starts_with(b"{") {
            return Err(Code::Route.into());
        }
        let control: Control = self.parse(bytes, Code::Route)?;
        control.validate()?;
        Ok(control)
    }

    fn request<'a>(&self, bytes: &'a [u8], source: &[u8]) -> Result<Request<'a>> {
        let control = self.control(bytes)?;
        let input = self.commit(source)?;
        Ok(Request {
            bytes,
            control,
            input,
        })
    }

    fn select(&self, control: &Control, feasible: impl Fn(Method) -> bool) -> Option<Method> {
        ORDER
            .into_iter()
            .find(|m| control.methods.contains(m) && self.methods.contains(m) && feasible(*m))
    }

    fn permits_loss(&self, control: &Control, feature: &str) -> bool {
        self.waivers.contains(&feature) && control.allow_loss.iter().any(|s| s == feature)
    }
}

#[cfg(test)]
mod tests;
