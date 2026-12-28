// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use thin_rust_frame::{Domain, frame_le};
const PROFILE_DOMAIN: Domain = Domain::new(b"purrdf-yaml-profile-v1");
const STREAM_DOMAIN: Domain = Domain::new(b"purrdf-yaml-stream-v1");
use purrdf_lex::allocation::{Admission, Memory, StorageError};
pub(super) fn profile(
    name: &str,
    version: u32,
    namespace: &str,
    specification: &str,
    terms: &[&str],
    numbers: [u64; 11],
    aliases: bool,
) -> Result<Vec<u8>, StorageError> {
    let mut resident = purrdf_lex::allocation::Resident;
    let mut memory = Memory::new(&mut resident);
    let mut fields = Vec::new();
    for field in [
        PROFILE_DOMAIN.as_bytes(),
        specification.as_bytes(),
        name.as_bytes(),
        namespace.as_bytes(),
    ] {
        memory.push(&mut fields, field)?;
    }
    for &term in terms {
        memory.push(&mut fields, term.as_bytes())?;
    }
    let mut bytes = framed(&fields, &mut memory)?;
    let required = bytes
        .len()
        .checked_add(4 + numbers.len() * 8 + 1)
        .ok_or(StorageError::SizeOverflow)?;
    memory.reserve(&mut bytes, required)?;
    bytes.extend_from_slice(&version.to_le_bytes());
    for number in numbers {
        bytes.extend_from_slice(&number.to_le_bytes());
    }
    bytes.push(u8::from(aliases));
    Ok(bytes)
}
pub(super) fn stream<S: Admission + ?Sized>(
    source: &str,
    profile: &[u8],
    digest: &[u8],
    memory: &mut Memory<'_, S>,
) -> Result<Vec<u8>, StorageError> {
    framed(
        &[STREAM_DOMAIN.as_bytes(), source.as_bytes(), profile, digest],
        memory,
    )
}
fn framed<S: Admission + ?Sized>(
    fields: &[&[u8]],
    memory: &mut Memory<'_, S>,
) -> Result<Vec<u8>, StorageError> {
    let length = fields.iter().try_fold(0_usize, |size, field| {
        size.checked_add(8)
            .and_then(|size| size.checked_add(field.len()))
            .ok_or(StorageError::SizeOverflow)
    })?;
    let mut bytes = Vec::new();
    memory.reserve(&mut bytes, length)?;
    for field in fields {
        frame_le(&mut bytes, field);
    }
    Ok(bytes)
}
