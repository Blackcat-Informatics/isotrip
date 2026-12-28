// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check that a large source and a large header count meet only the limits
//! that the caller gives.
//!
//! Under absent maxima the reader analyzes a source of 16,777,345 bytes, which
//! is 2^24 + 129, and its cover reconstructs the same bytes. It refuses that
//! source under a source maximum of 16,777,344 bytes and under a line maximum
//! of 16,777,215 bytes, and each refusal names its resource. Under absent
//! maxima it analyzes 65,537 identical headers, and it refuses them under a
//! header maximum of 65,536 with that maximum and that count. So the reader
//! has no limit of its own at 2^24 bytes or at 2^16 headers.
//!
//! The program prints one line with the sizes it analyzed and the refusals it
//! met, and it ends with a failure when the reader refuses without a maximum
//! or does not refuse as stated. `make limits` runs it.

#![expect(
    clippy::disallowed_methods,
    reason = "the probe owns the process streams and has no console"
)]

use isotrip_mime::{Limits, MimeError, Profile, SourceDocument, Vocabulary, analyze};
use std::error::Error;
use std::io::Write as _;

const SOURCE_BYTES: usize = (1 << 24) + 129;
const LINE_MAXIMUM: u64 = (1 << 24) - 1;
const HEADERS: usize = 65_537;
const HEADER_MAXIMUM: u64 = 65_536;

fn profile() -> Result<Profile, MimeError> {
    Profile::new(
        "original",
        Vocabulary::under("https://example.org/mime#")?,
        Limits {
            source_bytes: None,
            line_bytes: None,
            headers: None,
            parts: None,
            depth: None,
        },
    )
}

/// Analyze `source` under `limits` and return the maximum and the count of
/// the refusal, which must name `resource`.
fn refusal(
    source: SourceDocument<'_>,
    name: &str,
    limits: Limits,
    profile: &Profile,
    resource: &str,
) -> Result<(u64, u64), Box<dyn Error>> {
    let bounded = Profile::new(name, profile.vocabulary().clone(), limits)?;
    match analyze(source, &bounded) {
        Err(MimeError::Limit {
            resource: found,
            limit,
            actual,
        }) if found == resource => Ok((limit, actual)),
        Err(other) => Err(format!("a maximum of {resource} met another refusal: {other}").into()),
        Ok(_) => Err(format!("a maximum of {resource} refused nothing").into()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let profile = profile()?;
    let mut bytes = b"Content-Transfer-Encoding: binary\r\n\r\n".to_vec();
    bytes.resize(SOURCE_BYTES, b'a');
    let large = SourceDocument {
        id: "urn:example:large",
        bytes: &bytes,
    };
    let model = analyze(large, &profile)?;
    if model.cover().reconstruct()? != bytes {
        return Err("the cover of the large source reconstructs other bytes".into());
    }
    let mut limits = Limits {
        source_bytes: None,
        line_bytes: None,
        headers: None,
        parts: None,
        depth: None,
    };
    limits.source_bytes = Some(bytes.len() as u64 - 1);
    let source = refusal(large, "size", limits, &profile, "source bytes")?;
    limits.source_bytes = None;
    limits.line_bytes = Some(LINE_MAXIMUM);
    let line = refusal(large, "line", limits, &profile, "line bytes")?;

    let mut headers = Vec::new();
    for _ in 0..HEADERS {
        headers.extend_from_slice(b"Received: identical\r\n");
    }
    headers.extend_from_slice(b"\r\nbody");
    let many = SourceDocument {
        id: "urn:example:headers",
        bytes: &headers,
    };
    let model = analyze(many, &profile)?;
    let count = model.headers().len();
    let last = model.headers().last().map(|header| header.ordinal);
    if (count, last) != (HEADERS, Some(HEADERS - 1)) {
        return Err(format!("{HEADERS} headers read as {count} with the last at {last:?}").into());
    }
    let mut limits = Limits {
        source_bytes: None,
        line_bytes: None,
        headers: None,
        parts: None,
        depth: None,
    };
    limits.headers = Some(HEADER_MAXIMUM);
    let header = refusal(many, "headers", limits, &profile, "headers")?;
    writeln!(
        std::io::stdout().lock(),
        "caller_limits: source_bytes={} analyzed and reconstructed; \
         source maximum {} refused {}; line maximum {} refused {}; \
         headers={count} analyzed; header maximum {} refused {}",
        bytes.len(),
        source.0,
        source.1,
        line.0,
        line.1,
        header.0,
        header.1,
    )?;
    if header == (HEADER_MAXIMUM, HEADERS as u64) {
        Ok(())
    } else {
        Err("the header refusal states another maximum or count".into())
    }
}
