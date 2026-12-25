// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What an Archive dictionary decides about its terms, stated once for the
//! writer and the reader of the Archive and for the writers of RDF text.

use std::{fmt::NumBuffer, num::NonZeroU64};

use purrdf_core::datatype::{XSD_INTEGER, XSD_STRING};

/// The label that a unit gives the blank node with `key`: the key in decimal.
/// The node lives at the default blank scope of the unit.
///
/// The Archive reader interns each blank node of a dictionary under this
/// label, and a writer of RDF text spells the node the same way. Format into
/// `digits` and keep it alive as long as the label.
#[must_use]
pub fn unit_blank_label(key: NonZeroU64, digits: &mut NumBuffer<u64>) -> &str {
    key.get().format_into(digits)
}

/// The value of a canonical decimal integer: no plus sign, no leading zero and
/// no negative zero. Any other spelling, and any value outside `i64`, is `None`.
///
/// An Archive keeps the value of such a literal and no text, so only this
/// spelling reads back as written.
#[must_use]
pub fn canonical_integer(lexical: &str) -> Option<i64> {
    let digits = lexical.strip_prefix('-').unwrap_or(lexical);
    if digits.starts_with(['+', '0']) && lexical != "0" {
        return None;
    }
    lexical.parse().ok()
}

/// Whether an Archive dictionary leaves out the datatype of a literal that has
/// no language tag, because the literal's own entry implies it. `xsd:string`
/// is implied by every such literal, and `xsd:integer` by a canonical decimal.
///
/// The dictionary then holds no entry for the datatype IRI, unless a row uses
/// that IRI as a term. A language-tagged literal implies its datatype too, and
/// this function does not apply to it.
#[must_use]
pub fn datatype_is_implied(datatype: &str, lexical: &str) -> bool {
    datatype == XSD_STRING || (datatype == XSD_INTEGER && canonical_integer(lexical).is_some())
}
