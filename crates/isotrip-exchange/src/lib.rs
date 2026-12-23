// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Controlled profile exchange and the logical climate export.
//! Exact documents and independent receiver authority cross one JSON boundary.

mod climate;
mod contract;
mod exchange;
mod logical;
#[cfg(test)]
mod tests;

use isotrip_core::{Cancellation, Interrupt, Limits};
use isotrip_model::{ComparisonError, ComparisonLimits};
use isotrip_profile::{Amounts, Pin, Profile, Projection, Quantity, Source};
use isotrip_rdf::{Adapter, RdfLimits, Syntax};
use purrdf_hash::{hex, sha2::Sha256};
use purrdf_lex::json;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

const FILE: usize = 1 << 20;
const COMMAND: usize = 16 << 20;
const MODEL: Limits = Limits {
    items: FILE,
    bytes: COMMAND,
};
const COMPARE: ComparisonLimits = ComparisonLimits {
    input: MODEL,
    label_bytes: 16 << 20,
    credit: 16 << 20,
};
const RDF: RdfLimits = RdfLimits {
    input: FILE,
    output: FILE,
    parser_memory: 64 << 20,
    parser_work: 16 << 20,
    model: MODEL,
    comparison: COMPARE,
};

#[derive(Debug)]
enum Error {
    Schema,

    Bind,

    Evidence,

    Limit,

    Interrupted(Interrupt),

    Profile(Box<isotrip_profile::Error>),

    Columnar(isotrip_columnar::Error),

    Comparison(ComparisonError),

    Rdf(isotrip_rdf::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema => f.write_str("E_SCHEMA"),
            Self::Bind => f.write_str("E_BIND"),
            Self::Evidence => f.write_str("E_EVIDENCE"),
            Self::Limit => f.write_str("E_LIMIT"),
            Self::Interrupted(e) => std::fmt::Display::fmt(e, f),
            Self::Profile(e) => std::fmt::Display::fmt(e, f),
            Self::Columnar(e) => std::fmt::Display::fmt(e, f),
            Self::Comparison(e) => std::fmt::Display::fmt(e, f),
            Self::Rdf(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interrupted(e) => std::error::Error::source(e),
            Self::Profile(e) => std::error::Error::source(e.as_ref()),
            Self::Columnar(e) => std::error::Error::source(e),
            Self::Comparison(e) => std::error::Error::source(e),
            Self::Rdf(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}
impl From<Interrupt> for Error {
    fn from(value: Interrupt) -> Self {
        Self::Interrupted(value)
    }
}
impl From<Box<isotrip_profile::Error>> for Error {
    fn from(value: Box<isotrip_profile::Error>) -> Self {
        Self::Profile(value)
    }
}
impl From<isotrip_columnar::Error> for Error {
    fn from(value: isotrip_columnar::Error) -> Self {
        Self::Columnar(value)
    }
}
impl From<ComparisonError> for Error {
    fn from(value: ComparisonError) -> Self {
        Self::Comparison(value)
    }
}
impl From<isotrip_rdf::Error> for Error {
    fn from(value: isotrip_rdf::Error) -> Self {
        Self::Rdf(value)
    }
}

impl From<isotrip_profile::Error> for Error {
    fn from(e: isotrip_profile::Error) -> Self {
        Self::Profile(Box::new(e))
    }
}

type Result<T> = std::result::Result<T, Error>;

impl Error {
    fn code(&self) -> String {
        use isotrip_columnar::Error as Physical;
        use isotrip_rdf::Error as Native;
        match self {
            Self::Interrupted(Interrupt::Cancelled)
            | Self::Columnar(Physical::Cancelled(Interrupt::Cancelled))
            | Self::Rdf(Native::Interrupted(Interrupt::Cancelled))
            | Self::Comparison(ComparisonError::Interrupted(Interrupt::Cancelled)) => {
                "E_CANCEL".into()
            }
            Self::Profile(e) | Self::Columnar(Physical::Profile(e)) => e.code.to_string(),
            Self::Columnar(Physical::Limit(_) | Physical::Cancelled(_))
            | Self::Comparison(_)
            | Self::Interrupted(_)
            | Self::Rdf(
                Native::Interrupted(_)
                | Native::Storage(_)
                | Native::Allocation(_)
                | Native::Comparison(_),
            ) => "E_LIMIT".into(),
            Self::Columnar(_) | Self::Rdf(_) => "E_EVIDENCE".into(),
            _ => self.to_string(),
        }
    }
}

fn ensure(valid: bool) -> Result<()> {
    if valid { Ok(()) } else { Err(Error::Evidence) }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}

fn decode(text: &str) -> Result<Vec<u8>> {
    if text.len() > FILE * 2 {
        return Err(Error::Limit);
    }
    hex::decode_canonical(text).map_err(|_bad| Error::Evidence)
}

fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|_bad| Error::Evidence)?;
    if bytes.len() > FILE {
        return Err(Error::Limit);
    }
    Ok(bytes)
}

struct Progress<'a>(&'a Cancellation);

impl json::ReadObserver for Progress<'_> {
    fn advance(&mut self, _bytes: usize) -> bool {
        !self.0.requested()
    }
}

// Serde also accepts positional arrays for named Rust structs. The command
// and ledger grammars require JSON objects with explicit member names.
fn object<T: DeserializeOwned>(bytes: &[u8], stop: &Cancellation) -> Result<T> {
    stop.check()?;
    if bytes.len() > COMMAND {
        return Err(Error::Limit);
    }
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Error::Schema);
    }
    parse(bytes, stop)
}

fn parse<T: DeserializeOwned>(bytes: &[u8], stop: &Cancellation) -> Result<T> {
    stop.check()?;
    if bytes.len() > COMMAND {
        return Err(Error::Limit);
    }
    let text = str::from_utf8(bytes).map_err(|_utf8| Error::Schema)?;
    let mut progress = Progress(stop);
    let mut reader = json::Reader::new_observed(
        text,
        json::Limits {
            max_depth: 32,
            max_values: 1 << 18,
            max_string_bytes: COMMAND,
            unique_members: true,
        },
        &mut progress,
    );
    reader
        .read_value()
        .and_then(|_| reader.finish())
        .map_err(|e| match e.kind() {
            json::ErrorKind::Depth { .. }
            | json::ErrorKind::Values { .. }
            | json::ErrorKind::StringBytes { .. }
            | json::ErrorKind::Storage(_) => Error::Limit,
            json::ErrorKind::Interrupted => Error::Interrupted(Interrupt::Cancelled),
            _ => Error::Schema,
        })?;
    stop.check()?;
    serde_json::from_slice(bytes).map_err(|_bad| Error::Schema)
}

/// Supported directions, return methods and inclusive per-operation limits.
#[must_use]
pub fn discover() -> Value {
    use Quantity::{
        Additions, Assertions, Cells, Checks, DeclarationBytes, Decoded, Depth, Digits, Edges,
        Evaluations, Facts, Fields, Input, Lookups, Path, Pins, Product, Quads, Rows, Scratch,
        Text, Values, Work,
    };
    let mut amounts = json!({});
    let limits = Amounts::default();
    for key in [
        DeclarationBytes,
        Pins,
        Edges,
        Path,
        Depth,
        Values,
        Text,
        Fields,
        Checks,
        Facts,
        Input,
        Decoded,
        Rows,
        Cells,
        Evaluations,
        Assertions,
        Lookups,
        Additions,
        Quads,
        Digits,
        Scratch,
        Work,
        Product,
    ] {
        amounts[format!("{key:?}")] = json!(limits[key]);
    }
    json!({
        "op":"profile","actions":["plan","convert","verify","recover"],
        "directions":{"arrow-parquet-1":["intrinsic"],"parquet-arrow-1":["intrinsic"],
           "climate-flat-1":["residual","archival"]},
        "limits":{"file":FILE,"command":COMMAND,"profile":amounts,
          "jsonDepth":32,"jsonValues":1 << 18,"modelBytes":MODEL.bytes,"modelItems":MODEL.items,
          "labelBytes":COMPARE.label_bytes,"credit":COMPARE.credit,
          "parserMemory":RDF.parser_memory,"parserWork":RDF.parser_work}
    })
}

/// Evaluate one portable profile command. Supply receiver-selected roots,
/// trusted declarations and method permissions independently of the ledger.
/// An error returns only a diagnostic. A refused plan has no delivered files.
#[must_use]
pub fn execute(command: &[u8], stop: &Cancellation) -> Vec<u8> {
    let response = exchange::run(command, stop).and_then(|reply| {
        let bytes = serde_json::to_vec(&reply).map_err(|_bad| Error::Evidence)?;
        if bytes.len() > COMMAND {
            return Err(Error::Limit);
        }
        stop.check()?;
        Ok(bytes)
    });
    match response {
        Ok(bytes) => bytes,
        Err(e) => {
            let code = if stop.requested() {
                "E_CANCEL".into()
            } else {
                e.code()
            };
            json!({"status":"error","error":{"code":code,"detail":e.to_string()}})
                .to_string()
                .into_bytes()
        }
    }
}
