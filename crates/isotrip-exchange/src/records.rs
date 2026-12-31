// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed documents of an exchange. The definitions that the receiver
//! selects own their bytes.

use super::{Error, Receiver, Result, logical::Written};
use isotrip_format::{Amounts, Code, Direction, Quantity};
use isotrip_tree::events::Binding;
use isotrip_value::{
    Decode, Describe, Description, Encode, Event, Model, ModelError, ModelPath, Shape, ValueReader,
    ValueWriter,
};
use std::borrow::Cow;

/// The definition of a command.
pub(super) const COMMAND: &str = "https://isotrip.dev/format/exchange-command-1";
/// The definition of a contract.
pub(super) const CONTRACT: &str = "https://isotrip.dev/format/exchange-contract-1";
const PROJECTION: &str = "https://isotrip.dev/format/exchange-projection-1";
const REALIZATION: &str = "https://isotrip.dev/format/exchange-realization-1";
const ROWS: &str = "https://isotrip.dev/format/exchange-rows-1";
const RESIDUAL: &str = "https://isotrip.dev/format/exchange-residual-1";

/// The definitions of the documents that an exchange delivers.
pub(super) struct Records {
    /// Owns [`Forecast`].
    pub(super) projection: Binding,
    /// Owns [`Realized`].
    pub(super) realization: Binding,
    /// Owns [`Rows`](super::logical::Rows).
    pub(super) rows: Binding,
    /// Owns [`Residual`].
    pub(super) residual: Binding,
}

impl Receiver<'_> {
    /// The document definitions under the capabilities, the selected storage
    /// and the ceilings of this receiver. The document limits count the values
    /// of a ledger and of a witness.
    pub(super) fn records(&self) -> Result<Records> {
        Ok(Records {
            projection: self.record(PROJECTION)?,
            realization: self.record(REALIZATION)?,
            rows: self.record(ROWS)?,
            residual: self.record(RESIDUAL)?,
        })
    }

    /// The definition with the identity `id`.
    pub(super) fn record(&self, id: &str) -> Result<Binding> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(_, spec)| spec.id == id)
            .ok_or(Code::Bind)?;
        let selected = self.storage.iter().find(|(key, _)| key == alias);
        let spec = selected.map_or_else(|| spec.clone(), |(_, plan)| plan.definition());
        let mut limits = Amounts::MAX;
        limits.set(Quantity::Product, self.limits[Quantity::Product]);
        limits.set(Quantity::Depth, self.documents.depth);
        let binding = Binding::compile(self.registry, alias.clone(), spec, limits)?;
        binding.plan(Direction::Read)?;
        binding.plan(Direction::Write)?;
        Ok(binding)
    }
}

impl From<isotrip_tree::Error> for Error {
    fn from(error: isotrip_tree::Error) -> Self {
        match error {
            isotrip_tree::Error::Contract(code) => Self::Columnar(code),
            isotrip_tree::Error::Excluded(pin, _) => Self::Excluded(pin),
            _ => Self::Schema,
        }
    }
}

/// The forecast ledger, with its members in name order.
#[derive(Model)]
#[model(rename_all = "camelCase")]
pub(super) struct Forecast<'a> {
    #[model(default, skip_if = Option::is_none)]
    pub(super) contract_definition: Option<[String; 3]>,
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
#[model(rename_all = "camelCase")]
pub(super) struct Realized<'a> {
    #[model(default, skip_if = Option::is_none)]
    pub(super) contract_definition: Option<[String; 3]>,
    pub(super) coverage: Cow<'a, str>,
    pub(super) entries: Vec<Entry<'a>>,
    pub(super) error: Option<Cow<'a, str>>,
    pub(super) language: Cow<'a, str>,
    pub(super) method: Option<Cow<'a, str>>,
    pub(super) primary: Option<String>,
    pub(super) projection: Cow<'a, str>,
    pub(super) report: Option<String>,
    pub(super) request: Cow<'a, str>,
    pub(super) stage: Cow<'a, str>,
    pub(super) status: Cow<'a, str>,
    pub(super) witness: Option<[String; 2]>,
}

/// One ledger entry: the obligation, its source table, how certain the
/// account is, the rows that lack it and the rows that stay lost.
#[derive(Model)]
pub(super) struct Entry<'a>(
    pub(super) Cow<'a, str>,
    pub(super) Cow<'a, str>,
    pub(super) Cow<'a, str>,
    pub(super) Option<Gaps<'a>>,
    pub(super) Option<Gaps<'a>>,
);

/// Row ordinals, each written as decimal text. Entries share one list.
#[derive(Clone)]
pub(super) struct Gaps<'a>(pub(super) Cow<'a, [usize]>);

impl Describe for Gaps<'_> {
    fn describe() -> Description {
        Description {
            name: None,
            shape: Shape::Sequence(String::describe),
        }
    }
}

impl Encode for Gaps<'_> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        writer.write(
            path,
            Event::Begin {
                kind: isotrip_value::Compound::Sequence,
                members: Some(self.0.len()),
            },
        )?;
        for (index, row) in self.0.iter().enumerate() {
            row.to_string().encode(&path.index(index), writer)?;
        }
        writer.write(path, Event::End)
    }
}

impl<'de> Decode<'de> for Gaps<'_> {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let rows = Vec::<Cow<'de, str>>::decode(path, reader)?;
        let ordinals = rows.iter().map(|text| {
            text.parse::<usize>()
                .ok()
                .filter(|row| row.to_string() == **text)
        });
        ordinals
            .collect::<Option<Vec<_>>>()
            .map(|rows| Self(rows.into()))
            .ok_or_else(|| ModelError::mismatch(path, "decimal row ordinals"))
    }
}

/// The residual witness: its language and, for each row, the ordinal and the
/// cells that the projection leaves out.
#[derive(Model)]
pub(super) struct Residual<'a>(
    pub(super) Cow<'a, str>,
    pub(super) Vec<(Cow<'a, str>, Vec<Written<'a>>)>,
);
