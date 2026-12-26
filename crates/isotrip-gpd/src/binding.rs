// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile 04 binding bytes. Association and uniqueness are checked by the unit.

use super::{Engine, Error, Json, Result, TOKEN, digest};
use thin_rust_hex as hex;

/// The decoded six-string wrapper. Recheck its source association and
/// validate the schema and source together before using the value.
#[derive(Debug)]
pub struct Binding {
    /// One-based key of an earlier asset.
    pub key: usize,
    /// Required source profile, 01 or 02.
    pub profile: u8,
    /// Lowercase SHA-256 of the original octets.
    pub source_hash: String,
    /// Lowercase SHA-256 of the exact S.
    pub schema_hash: String,
    /// Unescaped schema artifact S.
    pub schema: String,
}

impl Engine<'_, '_> {
    /// Read the wrapper, verify its schema digest and require a canonical
    /// reference to an earlier asset. The caller supplies its binding slot.
    ///
    /// # Errors
    /// Rejects invalid JSON, malformed fields, wrong mapping, invalid pins,
    /// forward references, resource exhaustion and cancellation.
    pub fn read_binding(&mut self, bytes: &[u8], slot: usize) -> Result<Binding> {
        let mut wrapper = self.parse(bytes, None)?;
        let fields = match &mut wrapper {
            Json::Array(items) => items.as_mut_slice(),
            _ => &mut [],
        };
        let [
            Json::String(token),
            Json::String(key),
            Json::String(profile),
            Json::String(source_hash),
            Json::String(schema_hash),
            Json::String(schema),
        ] = fields
        else {
            return Err(Error::Schema("expected six strings"));
        };
        if token != TOKEN {
            return Err(Error::Schema("unsupported mapping"));
        }
        let key = key
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0 && n < slot && n.to_string() == *key)
            .ok_or(Error::Schema("expected earlier key"))?;
        let profile = match profile.as_str() {
            "1" => 1,
            "2" => 2,
            _ => return Err(Error::Bind("expected JSON or CSV")),
        };
        if hex::decode_32_canonical(source_hash).is_none()
            || digest(schema.as_bytes()) != *schema_hash
        {
            return Err(Error::Bind("binding digest"));
        }
        // The parsed wrapper is dropped here, so its strings move out.
        Ok(Binding {
            key,
            profile,
            source_hash: std::mem::take(source_hash),
            schema_hash: std::mem::take(schema_hash),
            schema: std::mem::take(schema),
        })
    }

    /// Encode the association for a source and schema. This checks the
    /// declaration and constructs the two pins. Submit both assets for
    /// unit validation before relying on their association or typed value.
    ///
    /// # Errors
    /// Rejects a zero key, unsupported profile, invalid schema, resource
    /// exhaustion or cancellation.
    pub fn write_binding(
        &mut self,
        key: usize,
        profile: u8,
        source: &[u8],
        text: &str,
    ) -> Result<String> {
        if key == 0 || !matches!(profile, 1 | 2) {
            return Err(Error::Bind("invalid binding target"));
        }
        self.budget.charge(1, source.len())?;
        let schema = self.declare(text)?;
        let fields = [
            TOKEN.to_owned(),
            key.to_string(),
            profile.to_string(),
            digest(source),
            schema.pin(),
            schema.text,
        ];
        self.write(&Json::Array(fields.into_iter().map(Json::String).collect()))
    }
}
