// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use thin_rust_frame::{Domain, frame_le};
const PROFILE_DOMAIN: Domain = Domain::new(b"purrdf-toml-profile-v1");
const DOCUMENT_DOMAIN: Domain = Domain::new(b"purrdf-toml-document-v1");

pub(super) fn profile(
    name: &str,
    version: u32,
    namespace: &str,
    extent: (u64, u32, u32, u64),
    terms: &[&str],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in [
        PROFILE_DOMAIN.as_bytes(),
        b"toml-1.1.0-flat-occurrences-scalar-cover-v1",
        name.as_bytes(),
        namespace.as_bytes(),
    ] {
        frame_le(&mut bytes, field);
    }
    bytes.extend_from_slice(&version.to_le_bytes());
    bytes.extend_from_slice(&extent.0.to_le_bytes());
    bytes.extend_from_slice(&extent.1.to_le_bytes());
    bytes.extend_from_slice(&extent.2.to_le_bytes());
    bytes.extend_from_slice(&extent.3.to_le_bytes());
    for local in terms {
        frame_le(&mut bytes, local.as_bytes());
    }
    bytes
}
pub(super) fn document(source: &str, profile: &[u8], digest: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    frame_le(&mut bytes, DOCUMENT_DOMAIN.as_bytes());
    frame_le(&mut bytes, source.as_bytes());
    bytes.extend_from_slice(profile);
    bytes.extend_from_slice(digest);
    bytes
}
