// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Node domains and length framing for a source span.
use thin_rust_frame::{Domain, frame_le};
/// The node kind of a unit: the hash domain of its identity preimage (its
/// first field) and the kind segment of its IRI.
pub(crate) const UNIT_KIND: Domain = Domain::new(b"unit");
/// The node kind of a section. See [`UNIT_KIND`].
pub(crate) const SECTION_KIND: Domain = Domain::new(b"section");
/// The node kind of a citation edge. See [`UNIT_KIND`].
pub(crate) const CITATION_KIND: Domain = Domain::new(b"citation");
/// The node kind of a structure node. See [`UNIT_KIND`].
pub(crate) const STRUCTURE_KIND: Domain = Domain::new(b"structure");

pub(super) fn preimage(
    kind: Domain,
    source_id: &str,
    contract: &[u8],
    byte_start: u64,
    byte_end: u64,
    algorithm: &str,
    digest: &[u8],
) -> Vec<u8> {
    let (start, end) = (byte_start.to_le_bytes(), byte_end.to_le_bytes());
    let fields: [&[u8]; 7] = [
        kind.as_bytes(),
        source_id.as_bytes(),
        contract,
        &start,
        &end,
        algorithm.as_bytes(),
        digest,
    ];
    // Each field is framed behind its eight-byte length.
    let mut preimage = Vec::with_capacity(fields.iter().map(|field| 8 + field.len()).sum());
    for field in fields {
        frame_le(&mut preimage, field);
    }
    preimage
}
