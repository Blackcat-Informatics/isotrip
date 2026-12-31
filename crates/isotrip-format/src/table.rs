// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! How a unit holds one physical table, and what its text spelling omits.
use super::contract::Record;
use super::{
    Alias, Amounts, Cancellation, Cell, Code, Column, Kind, Pin, Quantity, RecordPlan, Registry,
    Storage, Store,
};
use isotrip_value::Model;
use std::{collections::BTreeSet, sync::Arc};

/// One asset of the unit of a table.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub enum TableAsset {
    /// The complete source file, under the media type of its registration.
    Source {
        /// Asset profile of the file.
        profile: u8,
    },
    /// The rows as text, under the media type of their writer.
    Records {
        /// Asset profile of the text.
        profile: u8,
        /// Registration name of the text matrix that writes the rows.
        writer: String,
    },
}

/// A property of a column that a source and its target binding can share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum ColumnProperty {
    /// Storage name, at the same position.
    Name,
    /// Kind of the values.
    Kind,
    /// Number of decimal places of a coefficient.
    Scale,
    /// Whether a null is admitted.
    Nullable,
    /// Ordered labels of an enumeration.
    Labels,
    /// Interval of the coefficients.
    Interval,
}

impl ColumnProperty {
    /// The properties without which a cell of the source has another meaning
    /// in the target. Every definition compares them.
    const REQUIRED: [Self; 3] = [Self::Name, Self::Kind, Self::Scale];

    fn shared(self, source: &Column, target: &Column) -> bool {
        match (self, &source.kind, &target.kind) {
            (Self::Name, ..) => source.name == target.name,
            (Self::Nullable, ..) => source.nullable == target.nullable,
            (Self::Kind, a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
            (Self::Scale, Kind::Scaled { scale: a, .. }, Kind::Scaled { scale: b, .. }) => a == b,
            (Self::Labels, Kind::Enum(a), Kind::Enum(b)) => a == b,
            (
                Self::Interval,
                Kind::Scaled { low, high, .. },
                Kind::Scaled {
                    low: least,
                    high: most,
                    ..
                },
            ) => (low, high) == (least, most),
            // The property does not exist for these kinds.
            (Self::Scale | Self::Labels | Self::Interval, ..) => true,
        }
    }

    const fn difference(self) -> &'static str {
        match self {
            Self::Name => "the names or their order differ",
            Self::Kind | Self::Scale => "the kind or the scale differs",
            Self::Nullable => "the nullability differs",
            Self::Labels => "the labels differ",
            Self::Interval => "the interval differs",
        }
    }
}

/// The registered losses of the text spelling of a table. The spelling omits
/// all three distinctions, so a definition names a loss for each of them.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct TableLosses {
    /// The types and the nullability of the columns.
    pub schema: String,
    /// A null cell.
    pub null: String,
    /// The boundaries and the nulls of a list.
    pub list: String,
}

impl TableLosses {
    /// The loss of one cell, or `None` for a cell that its text states.
    #[must_use]
    pub fn cell(&self, cell: &Cell) -> Option<&str> {
        match cell {
            Cell::Null => Some(&self.null),
            Cell::List(_) => Some(&self.list),
            Cell::Text(_) | Cell::Scaled(_) | Cell::Utc(_) => None,
        }
    }
}

/// The unit of a physical table and the transfer between two tables.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct TableSpec {
    /// Declaration language edition.
    pub language: u8,
    /// The assets of the unit in order: the source once, and its records at
    /// most once.
    pub assets: Vec<TableAsset>,
    /// Fewest columns of a table that a unit holds.
    pub columns: u32,
    /// Column properties that a source and its target binding must share.
    pub exact: BTreeSet<ColumnProperty>,
    /// Losses of the text spelling.
    pub losses: TableLosses,
    /// Whether two tables convert by their rows, without a unit between them.
    pub direct: bool,
}

impl TableSpec {
    /// The name of the first column that differs and its difference, or `None`
    /// where `target` holds each column of `source` exactly.
    #[must_use]
    pub fn mismatch<'a>(
        &self,
        source: &'a [Column],
        target: &'a [Column],
    ) -> Option<(&'a str, &'static str)> {
        for (index, column) in source.iter().enumerate() {
            let Some(bound) = target.get(index) else {
                return Some((&column.name, "the target binding has fewer columns"));
            };
            if let Some(property) = self.exact.iter().find(|p| !p.shared(column, bound)) {
                return Some((&column.name, property.difference()));
            }
        }
        target
            .get(source.len())
            .map(|extra| (extra.name.as_str(), "the target binding has more columns"))
    }
}

impl Record for TableSpec {
    fn validate(&self, left: &mut Amounts) -> Result<(), Code> {
        left.spend(Quantity::Fields, self.assets.len())
            .map_err(|_quantity| Code::Limit)?;
        let sources = self
            .assets
            .iter()
            .filter(|asset| matches!(asset, TableAsset::Source { .. }))
            .count();
        let losses = &self.losses;
        if self.language != 1
            || sources != 1
            || self.assets.len() > 2
            || !ColumnProperty::REQUIRED
                .iter()
                .all(|property| self.exact.contains(property))
            || losses.schema == losses.null
            || losses.schema == losses.list
            || losses.null == losses.list
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}

/// The table definition of one receiver and the writer that it names.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TablePlan {
    /// The checked definition and its pin.
    pub plan: Arc<RecordPlan<TableSpec>>,
    /// The registration that writes the records, if the unit holds any.
    pub writer: Option<Alias>,
    supplied: bool,
}

impl TablePlan {
    /// The checked definition.
    #[must_use]
    pub fn rules(&self) -> &TableSpec {
        &self.plan.rules
    }

    /// The pin of a definition that the receiver supplied. The installed one
    /// is implicit.
    #[must_use]
    pub fn explicit_pin(&self) -> Option<&Pin> {
        self.supplied.then_some(&self.plan.pin)
    }
}

impl Registry {
    /// Select the definition of the unit of a table.
    /// # Errors
    /// Refuse a second selection, an invalid pin, a malformed record, an
    /// exhausted budget and cancellation.
    pub fn select_table(
        &mut self,
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<(), Code> {
        if self.table.is_some() {
            return Err(Code::Conflict);
        }
        self.table = Some(Arc::new(RecordPlan::open(pin, store, left, stop)?));
        Ok(())
    }

    /// Resolve the table definition and its writer among the registrations of
    /// this receiver.
    /// # Errors
    /// Refuse a writer that is not registered with [`Code::Bind`], and one that
    /// is no text matrix with [`Code::Capability`].
    pub fn table(&self) -> Result<TablePlan, Code> {
        let plan = match &self.table {
            Some(plan) => Arc::clone(plan),
            None => super::shipped::table(),
        };
        let named = plan.rules.assets.iter().find_map(|asset| match asset {
            TableAsset::Records { writer, .. } => Some(writer),
            TableAsset::Source { .. } => None,
        });
        let writer = match named {
            None => None,
            Some(name) => {
                let (alias, spec) = self
                    .carriers()
                    .find(|(alias, _)| alias.name == *name)
                    .ok_or(Code::Bind)?;
                if !matches!(spec.storage, Storage::Matrix(_)) {
                    return Err(Code::Capability);
                }
                Some(alias.clone())
            }
        };
        Ok(TablePlan {
            plan,
            writer,
            supplied: self.table.is_some(),
        })
    }
}
