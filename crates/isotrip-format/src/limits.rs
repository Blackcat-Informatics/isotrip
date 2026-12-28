// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::ops::Index;

/// Separately charged quantities. Peaks are maxima and other counts are sums.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Quantity {
    /// Distinct declaration bytes.
    DeclarationBytes,
    /// Number of distinct authorized pins.
    Pins,
    /// Import edges, counting repetitions.
    Edges,
    /// Longest import path in edges.
    Path,
    /// Maximum nesting of declarations, metadata tables or skipped containers.
    Depth,
    /// Parsed values including containers and portable keys.
    Values,
    /// Decoded text bytes including declaration member names.
    Text,
    /// Declared field occurrences before composition.
    Fields,
    /// Check declarations before composition.
    Checks,
    /// Fact declarations before composition.
    Facts,
    /// Serialized source bytes.
    Input,
    /// Physical output of decompression.
    Decoded,
    /// Serialized output bytes charged by the physical writer.
    Product,
    /// Logical row count.
    Rows,
    /// Cell count including nulls and list items.
    Cells,
    /// Active validation checks.
    Evaluations,
    /// Active fact evaluations before RDF set union.
    Assertions,
    /// Rule target lookups.
    Lookups,
    /// Exact coefficient sums.
    Additions,
    /// Distinct quads in a projection.
    Quads,
    /// Maximum digit count per number.
    Digits,
    /// Local scratch admission in bytes.
    Scratch,
    /// Additional work for composition, guards and inverse indexing.
    Work,
}

impl Quantity {
    /// All quantities in account order, for host discovery.
    pub const ALL: [Self; Self::Work as usize + 1] = [
        Self::DeclarationBytes,
        Self::Pins,
        Self::Edges,
        Self::Path,
        Self::Depth,
        Self::Values,
        Self::Text,
        Self::Fields,
        Self::Checks,
        Self::Facts,
        Self::Input,
        Self::Decoded,
        Self::Product,
        Self::Rows,
        Self::Cells,
        Self::Evaluations,
        Self::Assertions,
        Self::Lookups,
        Self::Additions,
        Self::Quads,
        Self::Digits,
        Self::Scratch,
        Self::Work,
    ];
}

/// Counts indexed by [`Quantity`]. Supply limits with [`Self::default`]
/// and use [`Self::set`] to adjust individual entries before compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amounts([usize; Quantity::ALL.len()]);

impl Default for Amounts {
    fn default() -> Self {
        Self::PORTABLE
    }
}

impl Index<Quantity> for Amounts {
    type Output = usize;

    fn index(&self, key: Quantity) -> &usize {
        &self.0[key as usize]
    }
}

impl Amounts {
    /// Set a command ceiling by its exact quantity name and decimal value.
    /// # Errors
    /// Reject an unknown name, an invalid number or a noncanonical spelling.
    pub fn set_named(&mut self, name: &str, value: &str) -> Result<Quantity, super::Code> {
        let key = Quantity::ALL
            .into_iter()
            .find(|q| format!("{q:?}") == name)
            .ok_or(super::Code::Schema)?;
        let ceiling = value
            .parse::<usize>()
            .map_err(|_invalid| super::Code::Schema)?;
        if ceiling.to_string() != value {
            return Err(super::Code::Limit);
        }
        self.set(key, ceiling);
        Ok(key)
    }

    /// Set a ceiling or an observed count, including in a constant preset.
    pub const fn set(&mut self, key: Quantity, value: usize) {
        self.0[key as usize] = value;
    }

    /// Deduct a charge from a remaining allowance.
    /// # Errors
    /// Return the exhausted quantity without changing the account on underflow.
    pub fn spend(&mut self, key: Quantity, count: usize) -> Result<(), Quantity> {
        self.set(key, self[key].checked_sub(count).ok_or(key)?);
        Ok(())
    }

    /// Portable per-document ceilings for the interpreted exchange envelope.
    /// Charge the command and each evidence record separately.
    pub const EXCHANGE_DOCUMENT: isotrip_core::Limits = isotrip_core::Limits {
        bytes: 16 << 20,
        items: 1 << 18,
    };

    /// Explicit portable receiver preset, adjustable before use.
    pub const PORTABLE: Self = {
        use Quantity::{Checks, Depth, Digits, Edges, Facts, Fields, Path, Pins, Scratch, Work};
        let mut limits = Self([1 << 20; Quantity::ALL.len()]);
        limits.set(Pins, 256);
        limits.set(Path, 64);
        limits.set(Edges, 4096);
        limits.set(Depth, 32);
        limits.set(Fields, 4096);
        limits.set(Checks, 4096);
        limits.set(Facts, 4096);
        limits.set(Digits, 64);
        limits.set(Scratch, 64 << 20);
        limits.set(Work, 16 << 20);
        limits
    };
    /// Keep the lower ceiling for each independently charged quantity.
    pub fn intersect(&mut self, ceilings: Self) {
        for (limit, ceiling) in self.0.iter_mut().zip(ceilings.0) {
            *limit = (*limit).min(ceiling);
        }
    }

    /// Identity for intersection with a separately bounded model.
    pub const MAX: Self = Self([usize::MAX; Quantity::ALL.len()]);
    /// An empty account, with zero for each quantity.
    pub const ZERO: Self = Self([0; Quantity::ALL.len()]);
}
