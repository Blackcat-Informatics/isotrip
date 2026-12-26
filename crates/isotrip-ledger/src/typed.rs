// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Registered losses of a newly bound typed file and the isotrip loss
//! profile, which adds them to the builtin registry.

use crate::conversion::{
    ASSET, DATATYPE, DIRECTION, EMPTY, IDENTITY, LANGUAGE, TERM, TRIPLE, UNMAPPED,
};
use crate::{LossDefinition, LossProfile};
use std::borrow::Cow;
use std::sync::OnceLock;

/// Decimal spelling loss.
pub const SCALE: (&str, &str) = (
    "decimal-spelling-normalized",
    "A decimal value keeps its number at the field's fixed scale and loses its literal spelling.",
);

/// Losses that a newly bound typed file can realize, written from a unit or
/// from another typed file.
pub const TYPED_FILE: &[(&str, &str)] = &[
    ASSET, TERM, DATATYPE, LANGUAGE, DIRECTION, EMPTY, TRIPLE, UNMAPPED, IDENTITY, SCALE,
];

/// The typed file targets of a unit.
const TARGETS: [&str; 2] = ["parquet", "arrow"];

/// The isotrip loss profile: [`LossProfile::builtin`] extended with the pairs
/// `unit` to `parquet` and `unit` to `arrow`, each with [`TYPED_FILE`]. It is
/// built once and shared.
///
/// Predict, check and render every ledger that can hold a typed file step in
/// this profile, through the `_in` forms such as
/// [`LossLedger::render_json_in`](crate::LossLedger::render_json_in) and
/// [`check_ledger_sound_in`](crate::check_ledger_sound_in).
///
/// # Panics
/// Panics on first use when a builtin row gives one of these codes another
/// meaning. That is a broken invariant of the registry. Correct it with a new
/// code or an agreed meaning, never by dropping a definition.
#[must_use]
#[expect(
    clippy::panic,
    reason = "a conflicting builtin meaning is a broken registry invariant"
)]
pub fn isotrip_profile() -> &'static LossProfile {
    static PROFILE: OnceLock<LossProfile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        let definitions = TARGETS.into_iter().flat_map(|to| {
            TYPED_FILE
                .iter()
                .map(move |&(code, description)| LossDefinition {
                    from: Cow::Borrowed("unit"),
                    to: Cow::Borrowed(to),
                    code: Cow::Borrowed(code),
                    description: Cow::Borrowed(description),
                })
        });
        LossProfile::builtin()
            .extend(definitions)
            .unwrap_or_else(|conflict| panic!("isotrip loss profile: {conflict}"))
    })
}

#[cfg(test)]
mod tests {
    use super::{SCALE, TARGETS, TYPED_FILE, isotrip_profile};
    use crate::{
        LossEntry, LossLedger, LossProfile, LossSite, LossSubject, check_ledger_sound,
        check_ledger_sound_in,
    };

    /// The profile adds exactly the two typed pairs with the typed codes, and
    /// the builtin registry holds neither pair.
    #[test]
    fn the_isotrip_profile_adds_the_typed_file_pairs_and_codes() {
        let profile = isotrip_profile();
        let builtin = LossProfile::builtin();
        let added: Vec<_> = profile
            .registered_pairs()
            .filter(|pair| !builtin.registered_pairs().any(|known| known == *pair))
            .collect();
        assert_eq!(added, [("unit", "arrow"), ("unit", "parquet")]);
        let mut expected: Vec<&str> = TYPED_FILE.iter().map(|&(code, _)| code).collect();
        expected.sort_unstable();
        for to in TARGETS {
            let codes: Vec<&str> = profile.codes_for("unit", to).collect();
            assert_eq!(codes, expected, "{to}");
        }
        assert_eq!(
            profile.description("unit", "parquet", SCALE.0),
            Some(SCALE.1)
        );
    }

    /// A ledger with a typed file step renders and checks in the isotrip
    /// profile and is refused by the builtin registry.
    #[test]
    fn a_typed_step_renders_and_checks_in_the_isotrip_profile() {
        let mut ledger = LossLedger::new();
        ledger.record(LossEntry {
            from: "unit".into(),
            to: "parquet".into(),
            code: SCALE.0.into(),
            note: SCALE.1.into(),
            site: LossSite::Stage {
                name: "parquet".into(),
            },
            subject: LossSubject::Resource {
                kind: "cell".into(),
                identifier: "2".into(),
            },
            detail: Vec::new(),
        });
        assert_eq!(
            check_ledger_sound_in(isotrip_profile(), &ledger, "unit", "parquet"),
            Ok(())
        );
        assert!(check_ledger_sound(&ledger, "unit", "parquet").is_err());
        let rendered = ledger.render_json_in(isotrip_profile());
        assert!(rendered.contains(r#""code": "decimal-spelling-normalized""#));
        assert!(rendered.contains(r#""identifier": "2""#));
    }
}
