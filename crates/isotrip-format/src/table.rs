// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! How a unit holds one physical table, and what its text spelling omits.
use super::contract::{Record, RecordChoice};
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
            // A count of milliseconds has one meaning in both kinds. The target
            // binding checks the resolution of each value.
            (Self::Kind, Kind::Utc | Kind::Instant, Kind::Utc | Kind::Instant) => true,
            (Self::Kind, Kind::Tree(a), Kind::Tree(b)) => a == b,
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

/// A distinction that the text of a table does not state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum Omission {
    /// A null, which reads as empty text.
    Null,
    /// The boundaries and the nulls of a list, which reads as joined text.
    List,
}

impl Omission {
    /// What the text of `cell` omits, if anything.
    #[must_use]
    pub const fn of(cell: &Cell) -> Option<Self> {
        match cell {
            Cell::Null => Some(Self::Null),
            Cell::List(_) => Some(Self::List),
            Cell::Text(_) | Cell::Scaled(_) | Cell::Utc(_) => None,
        }
    }
}

/// How one text states a list.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ListText {
    /// Text between two elements.
    pub separator: String,
    /// Text of a null element.
    pub null: String,
    /// Whether a field mapping reads a text as a list, as [`Self::elements`]
    /// divides it.
    pub read: bool,
}

impl ListText {
    /// The elements of a text. Each separator ends an element, an element
    /// equal to the text of a null is a null and an empty text is a list
    /// without elements. [`CellText::spell`] gives the same text back.
    #[must_use]
    pub fn elements(&self, text: &str) -> Vec<Option<String>> {
        self.divide(text)
            .map(|item| item.map(str::to_owned))
            .collect()
    }

    /// The number of [`Self::elements`] of a text and the octets of those that
    /// are not null, without a copy of any.
    #[must_use]
    pub fn measure(&self, text: &str) -> (usize, usize) {
        self.divide(text).fold((0, 0), |(count, octets), item| {
            (count + 1, octets + item.map_or(0, str::len))
        })
    }

    fn divide<'a>(&'a self, text: &'a str) -> impl Iterator<Item = Option<&'a str>> {
        let items = (!text.is_empty()).then(|| text.split(&self.separator));
        items
            .into_iter()
            .flatten()
            .map(|item| (item != self.null).then_some(item))
    }
}

/// The text that a definition states for a null and for a list.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct CellText {
    /// Text of a null.
    pub null: String,
    /// Text of a list.
    pub list: ListText,
}

impl CellText {
    /// The text of a null or a list, or `None` for a cell with a text of its
    /// own. The octets that this text adds to the values are taken from `left`
    /// before the text is built.
    /// # Errors
    /// Refuse text beyond `left` with [`Code::Limit`].
    pub fn spell(&self, cell: &Cell, left: &mut usize) -> Result<Option<String>, Code> {
        let mut spend = |count: usize, text: &str| {
            let added = count.checked_mul(text.len()).ok_or(Code::Limit)?;
            *left = left.checked_sub(added).ok_or(Code::Limit)?;
            Ok(())
        };
        match cell {
            Cell::Null => {
                spend(1, &self.null)?;
                Ok(Some(self.null.clone()))
            }
            Cell::List(items) => {
                let list = &self.list;
                spend(items.len().saturating_sub(1), &list.separator)?;
                spend(
                    items.iter().filter(|item| item.is_none()).count(),
                    &list.null,
                )?;
                let items: Vec<&str> = items
                    .iter()
                    .map(|item| item.as_deref().unwrap_or(&list.null))
                    .collect();
                Ok(Some(items.join(&list.separator)))
            }
            Cell::Text(_) | Cell::Scaled(_) | Cell::Utc(_) => Ok(None),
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
    /// Fewest columns of an admitted table.
    pub columns: u32,
    /// Column properties that a source and its target binding must share.
    pub exact: BTreeSet<ColumnProperty>,
    /// The distinctions that the text of a table may omit. A table that holds
    /// another one has no text.
    pub omissions: BTreeSet<Omission>,
    /// The text of a null and of a list. A definition that states none keeps
    /// the spelling of the readable records of a profile.
    #[model(default, skip_if = Option::is_none)]
    pub text: Option<CellText>,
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
        // A text is read as a list only where its elements can be told apart.
        let ambiguous = self
            .text
            .as_ref()
            .is_some_and(|text| text.list.read && text.list.null.contains(&text.list.separator));
        if self.language != 1
            || ambiguous
            || sources != 1
            || self.assets.len() > 2
            || !ColumnProperty::REQUIRED
                .iter()
                .all(|property| self.exact.contains(property))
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
    /// The checked definition.
    pub unit: RecordChoice<TableSpec>,
    /// The registration that writes the records, if the unit holds any.
    pub writer: Option<Alias>,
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
        let unit = RecordChoice::new(self.table.as_ref(), super::shipped::table);
        let named = unit.rules().assets.iter().find_map(|asset| match asset {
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
        Ok(TablePlan { unit, writer })
    }
}
