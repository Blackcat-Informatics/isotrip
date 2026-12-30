// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed ledgers of a host transfer and the definitions that own their
//! bytes.

use super::ledger::Column;
use isotrip_format::{Alias, Amounts, Direction, FormatSpec, Plan, Registry};
use isotrip_tree::events::Binding;
use isotrip_value::{
    Compound, Decode, Describe, Description, Encode, Event, Model, ModelError, ModelPath, Shape,
    ValueReader, ValueWriter,
};
use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

const CONTRACT: &str = "https://isotrip.dev/format/host-contract-1";
const PROJECTION: &str = "https://isotrip.dev/format/host-projection-1";
const REALIZATION: &str = "https://isotrip.dev/format/host-realization-1";

/// The definitions of the ledgers that a transfer delivers, as one receiver
/// selected them.
#[derive(Debug, Clone)]
pub struct LedgerDefinitions {
    pub(super) registry: Registry,
    pub(super) contract: (Alias, Arc<FormatSpec>),
    pub(super) projection: (Alias, Arc<FormatSpec>),
    pub(super) realization: (Alias, Arc<FormatSpec>),
}

impl LedgerDefinitions {
    /// Select the ledger definitions under the capabilities of `registry`.
    /// A plan of `storage` replaces the definition of its alias.
    ///
    /// # Errors
    /// Refuses a registry without the definitions or their operations.
    pub fn compile(
        registry: &Registry,
        storage: &[(Alias, Plan)],
    ) -> std::result::Result<Self, isotrip_format::Code> {
        let select = |id: &str| {
            let (alias, spec) = registry
                .carriers()
                .find(|(_, spec)| spec.id == id)
                .ok_or(isotrip_format::Code::Bind)?;
            let selected = storage.iter().find(|(key, _)| key == alias);
            let spec = selected.map_or_else(|| Arc::clone(spec), |(_, plan)| plan.definition());
            let binding =
                Binding::compile(registry, alias.clone(), Arc::clone(&spec), Amounts::MAX)?;
            binding.plan(Direction::Write)?;
            Ok((alias.clone(), spec))
        };
        Ok(Self {
            contract: select(CONTRACT)?,
            projection: select(PROJECTION)?,
            realization: select(REALIZATION)?,
            registry: registry.clone(),
        })
    }

    /// The definitions of the embedded catalog.
    /// # Panics
    /// Panics if the embedded catalog lacks a ledger definition.
    #[must_use]
    pub fn installed() -> &'static Self {
        #[expect(
            clippy::expect_used,
            reason = "The publication check requires the embedded ledger definitions."
        )]
        static INSTALLED: LazyLock<LedgerDefinitions> = LazyLock::new(|| {
            LedgerDefinitions::compile(&crate::host::operations(), &[])
                .expect("INVARIANT: the embedded catalog registers the host ledgers")
        });
        &INSTALLED
    }
}

/// One of the ledgers of [`LedgerDefinitions`].
#[derive(Clone, Copy)]
pub(super) enum Ledger {
    Contract,
    Projection,
    Realization,
}

/// The request as a ledger states it, with its members in name order.
#[derive(Model)]
#[model(rename_all = "camelCase")]
pub(super) struct Contract<'a> {
    pub(super) allow_loss: Vec<Cow<'a, str>>,
    pub(super) context: Vec<[String; 3]>,
    pub(super) control: Cow<'a, str>,
    pub(super) exclusions: Vec<Cow<'a, str>>,
    pub(super) forward: [Cow<'a, str>; 1],
    pub(super) input: Option<Cow<'a, str>>,
    pub(super) language: Cow<'a, str>,
    pub(super) mapping: Cow<'a, str>,
    pub(super) methods: Vec<Cow<'a, str>>,
    pub(super) recover: Cow<'a, str>,
    pub(super) scope: Cow<'a, str>,
    pub(super) stage: Cow<'a, str>,
}

/// The forecast ledger, with its members in name order.
#[derive(Model)]
pub(super) struct Forecast<'a> {
    pub(super) coverage: Cow<'a, str>,
    pub(super) entries: Vec<Entry<'a>>,
    pub(super) language: Cow<'a, str>,
    pub(super) method: Option<Cow<'a, str>>,
    pub(super) request: Cow<'a, str>,
    pub(super) stage: Cow<'a, str>,
    pub(super) witness: Option<Cow<'a, str>>,
}

/// The realized ledger, with its members in name order.
#[derive(Model)]
pub(super) struct Realized<'a> {
    pub(super) coverage: Cow<'a, str>,
    pub(super) entries: Vec<Entry<'a>>,
    pub(super) error: Option<Cow<'a, str>>,
    pub(super) language: Cow<'a, str>,
    pub(super) method: Option<Cow<'a, str>>,
    pub(super) primary: Option<Cow<'a, str>>,
    pub(super) projection: Cow<'a, str>,
    pub(super) report: Cow<'a, str>,
    pub(super) request: Cow<'a, str>,
    pub(super) stage: Cow<'a, str>,
    pub(super) status: Cow<'a, str>,
    #[model(default, skip_if = Option::is_none)]
    pub(super) steps: Option<Cow<'a, str>>,
    pub(super) witness: Option<[Cow<'a, str>; 2]>,
}

/// One ledger entry: the obligation, its source table, how certain the
/// account is, the positions that lack it and the positions that stay lost.
#[derive(Model)]
pub(super) struct Entry<'a>(
    pub(super) Cow<'a, str>,
    pub(super) Cow<'a, str>,
    pub(super) Cow<'a, str>,
    pub(super) Option<Positions<'a>>,
    pub(super) Option<Positions<'a>>,
);

/// Positions, each written as a row and a column in text.
pub(super) struct Positions<'a>(pub(super) Cow<'a, [(usize, Column)]>);

/// The column spelling of a line ending.
const ENDING: &str = "ending";

impl Describe for Positions<'_> {
    fn describe() -> Description {
        Description {
            name: None,
            shape: Shape::Sequence(<[String; 2]>::describe),
        }
    }
}

impl Encode for Positions<'_> {
    fn encode(
        &self,
        path: &ModelPath<'_>,
        writer: &mut dyn ValueWriter,
    ) -> std::result::Result<(), ModelError> {
        writer.write(
            path,
            Event::Begin {
                kind: Compound::Sequence,
                members: Some(self.0.len()),
            },
        )?;
        for (index, &(row, column)) in self.0.iter().enumerate() {
            let column = match column {
                Column::Cell(j) => Cow::Owned(j.to_string()),
                Column::Ending => Cow::Borrowed(ENDING),
            };
            [Cow::Owned(row.to_string()), column].encode(&path.index(index), writer)?;
        }
        writer.write(path, Event::End)
    }
}

impl<'de> Decode<'de> for Positions<'_> {
    fn decode(
        path: &ModelPath<'_>,
        reader: &mut dyn ValueReader<'de>,
    ) -> std::result::Result<Self, ModelError> {
        fn ordinal(text: &str) -> Option<usize> {
            text.parse().ok().filter(|n: &usize| n.to_string() == text)
        }
        let positions = Vec::<[Cow<'de, str>; 2]>::decode(path, reader)?;
        let positions = positions.iter().map(|[row, column]| {
            let column = if column == ENDING {
                Column::Ending
            } else {
                Column::Cell(ordinal(column)?)
            };
            Some((ordinal(row)?, column))
        });
        positions
            .collect::<Option<Vec<_>>>()
            .map(|positions| Self(positions.into()))
            .ok_or_else(|| ModelError::mismatch(path, "positions of rows and columns"))
    }
}
