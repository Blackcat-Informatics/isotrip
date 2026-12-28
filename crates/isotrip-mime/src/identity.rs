// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use thin_rust_frame::{Domain, frame_le};

const PROFILE_DOMAIN: Domain = Domain::new(b"purrdf-mime/profile/v1");
const DOCUMENT_DOMAIN: Domain = Domain::new(b"purrdf-mime/document/v1");

pub(super) fn profile(name: &str, namespace: &str, bounds: [Option<u64>; 5]) -> Vec<u8> {
    let mut preimage = PROFILE_DOMAIN.as_bytes().to_vec();
    frame_le(&mut preimage, name.as_bytes());
    frame_le(&mut preimage, namespace.as_bytes());
    for value in bounds {
        match value {
            None => preimage.push(0),
            Some(maximum) => {
                preimage.push(1);
                preimage.extend_from_slice(&maximum.to_le_bytes());
            }
        }
    }
    preimage
}

pub(super) fn document(source: &str, identity: &str, digest: &str) -> Vec<u8> {
    let mut preimage = DOCUMENT_DOMAIN.as_bytes().to_vec();
    for item in [source, identity, digest] {
        frame_le(&mut preimage, item.as_bytes());
    }
    preimage
}
