// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use thin_rust_frame::{Domain, frame_le_with};
use thin_rust_sha2::Sha256;

const PROFILE_DOMAIN: Domain = Domain::new(b"purrdf-org-profile-v1");
const DOCUMENT_DOMAIN: Domain = Domain::new(b"purrdf-org-document-v1");

pub(super) fn profile(base: &str, tasks: &[&str], extents: [u32; 3]) -> [u8; 32] {
    let mut bytes = Sha256::new();
    frame_le_with(PROFILE_DOMAIN.as_bytes(), &mut |part| bytes.update(part));
    frame_le_with(base.as_bytes(), &mut |part| bytes.update(part));
    for word in tasks {
        frame_le_with(word.as_bytes(), &mut |part| bytes.update(part));
    }
    for value in extents {
        bytes.update(&value.to_le_bytes());
    }
    bytes.finalize()
}

pub(super) fn document(source: &str, profile: &[u8], digest: &[u8]) -> [u8; 32] {
    let mut key = Sha256::new();
    frame_le_with(DOCUMENT_DOMAIN.as_bytes(), &mut |part| key.update(part));
    frame_le_with(source.as_bytes(), &mut |part| key.update(part));
    key.update(profile);
    key.update(digest);
    key.finalize()
}
