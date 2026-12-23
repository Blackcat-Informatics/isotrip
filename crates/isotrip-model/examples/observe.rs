// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File adapter for the dataset corpus. Only requests cross this boundary.
//! The Python runner owns expectations, grading and user-facing output.

use std::{env, fs, io::Write, sync::Arc};

use isotrip_core::{Cancellation, Interrupt, Limits};
use isotrip_model::{ComparisonError, ComparisonLimits, datasets_equal};
use purrdf_core::{
    RdfDataset,
    canonical_labelling::{LoweringRefusal, ViewError},
};
use purrdf_lex::json::record;
use purrdf_rdf::parse_dataset;

struct Request {
    id: String,
    left: String,
    right: String,
    cancel: bool,
    items: usize,
    bytes: usize,
    label_bytes: u64,
    credit: u64,
}

purrdf_lex::json_record!(impl FromJson for Request as "dataset comparison" {
    "id" => id: required,
    "left" => left: required,
    "right" => right: required,
    "cancel" => cancel: required,
    "items" => items: required,
    "bytes" => bytes: required,
    "label_bytes" => label_bytes: required,
    "credit" => credit: required,
});

struct Observation {
    id: String,
    outcome: &'static str,
    detail: String,
}

purrdf_lex::json_record!(impl ToJson for Observation {
    "id" => id, "outcome" => outcome, "detail" => detail,
});

#[derive(Debug)]
enum Failure {
    Arguments,

    File(std::io::Error),

    Request(record::DecodeError),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Arguments => f.write_str("expected request and output file paths"),
            Self::File(e) => std::fmt::Display::fmt(e, f),
            Self::Request(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Failure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File(e) => std::error::Error::source(e),
            Self::Request(e) => std::error::Error::source(e),
            Self::Arguments => None,
        }
    }
}
impl From<std::io::Error> for Failure {
    fn from(value: std::io::Error) -> Self {
        Self::File(value)
    }
}
impl From<record::DecodeError> for Failure {
    fn from(value: record::DecodeError) -> Self {
        Self::Request(value)
    }
}

fn parse(source: &str) -> Result<Arc<RdfDataset>, purrdf_core::RdfDiagnostic> {
    parse_dataset(source.as_bytes(), "application/trig", None)
}

fn compare(request: &Request) -> (&'static str, String) {
    let left = match parse(&request.left) {
        Ok(data) => data,
        Err(error) => return ("invalid-input", format!("left: {error}")),
    };
    let right = match parse(&request.right) {
        Ok(data) => data,
        Err(error) => return ("invalid-input", format!("right: {error}")),
    };
    let limits = ComparisonLimits {
        input: Limits {
            items: request.items,
            bytes: request.bytes,
        },
        label_bytes: request.label_bytes,
        credit: request.credit,
    };
    let stop = Cancellation::default();
    if request.cancel {
        stop.cancel();
    }
    match datasets_equal(&left, &right, limits, &stop) {
        Ok(true) => ("equal", String::new()),
        Ok(false) => ("unequal", String::new()),
        Err(error) => {
            let outcome = match &error {
                ComparisonError::Interrupted(Interrupt::Cancelled) => "error:E_CANCEL",
                ComparisonError::Interrupted(Interrupt::Items | Interrupt::Bytes) => {
                    "refusal:E_LIMIT"
                }
                ComparisonError::Canonical(cause)
                    if matches!(
                        **cause,
                        ViewError::Exhausted
                            | ViewError::Lowering(
                                LoweringRefusal::Size { .. } | LoweringRefusal::Weight { .. }
                            )
                    ) =>
                {
                    "refusal:E_LIMIT"
                }
                _ => "comparison-failed",
            };
            (outcome, format!("{error:?}"))
        }
    }
}

fn main() -> Result<(), Failure> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err(Failure::Arguments);
    };
    let requests: Vec<Request> = record::from_slice(&fs::read(input)?)?;
    let results: Vec<_> = requests
        .into_iter()
        .map(|request| {
            let (outcome, detail) = compare(&request);
            Observation {
                id: request.id,
                outcome,
                detail,
            }
        })
        .collect();
    fs::File::create_new(output)?.write_all(&record::to_vec(&results))?;
    Ok(())
}
