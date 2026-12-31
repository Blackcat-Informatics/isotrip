// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed evidence of a host transfer and the definitions that own its
//! bytes.

use super::control::Feature;
use super::ledger::Column;
use isotrip_format::{Alias, Amounts, Direction, FormatSpec, Plan, Quantity, Registry};
use isotrip_tree::events::Binding;
use isotrip_value::{
    Compound, Decode, Describe, Description, Encode, Event, Model, ModelError, ModelPath, Shape,
    ValueReader, ValueWriter,
};
use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

/// The definition of each [`Document`], in its order.
const DEFINITIONS: [&str; 7] = [
    "https://isotrip.dev/format/host-contract-1",
    "https://isotrip.dev/format/host-projection-1",
    "https://isotrip.dev/format/host-realization-1",
    "https://isotrip.dev/format/host-report-1",
    "https://isotrip.dev/format/host-steps-1",
    "https://isotrip.dev/format/host-inspection-1",
    "https://isotrip.dev/format/host-control-0.3",
];

/// The definitions of the controls that a host reads and of the ledgers, reports,
/// step digests and inspections that it writes, as one receiver selected them.
#[derive(Debug, Clone)]
pub struct EvidenceDefinitions {
    pub(super) registry: Registry,
    pub(super) selected: [(Alias, Arc<FormatSpec>); DEFINITIONS.len()],
}

impl EvidenceDefinitions {
    /// Select the evidence definitions under the capabilities of `registry`.
    /// A plan of `storage` replaces the definition of its alias.
    ///
    /// # Errors
    /// Refuses a registry without the definitions or their operations.
    pub fn compile(
        registry: &Registry,
        storage: &[(Alias, Plan)],
    ) -> std::result::Result<Self, isotrip_format::Code> {
        let select = |id: &str, direction: Direction| {
            let (alias, spec) = registry
                .carriers()
                .find(|(_, spec)| spec.id == id)
                .ok_or(isotrip_format::Code::Bind)?;
            let selected = storage.iter().find(|(key, _)| key == alias);
            let spec = selected.map_or_else(|| Arc::clone(spec), |(_, plan)| plan.definition());
            let binding =
                Binding::compile(registry, alias.clone(), Arc::clone(&spec), Amounts::MAX)?;
            binding.plan(direction)?;
            Ok((alias.clone(), spec))
        };
        let [
            contract,
            projection,
            realization,
            report,
            steps,
            inspection,
            control,
        ] = DEFINITIONS;
        Ok(Self {
            selected: [
                select(contract, Direction::Write)?,
                select(projection, Direction::Write)?,
                select(realization, Direction::Write)?,
                select(report, Direction::Write)?,
                select(steps, Direction::Write)?,
                select(inspection, Direction::Write)?,
                select(control, Direction::Read)?,
            ],
            registry: registry.clone(),
        })
    }

    /// The definitions of the embedded catalog.
    /// # Panics
    /// Panics if the embedded catalog lacks an evidence definition.
    #[must_use]
    pub fn installed() -> &'static Self {
        #[expect(
            clippy::expect_used,
            reason = "The publication check requires the embedded evidence definitions."
        )]
        static INSTALLED: LazyLock<EvidenceDefinitions> = LazyLock::new(|| {
            EvidenceDefinitions::compile(&crate::host::operations(), &[])
                .expect("INVARIANT: the embedded catalog registers the host evidence")
        });
        &INSTALLED
    }
}

/// The installed definition of a command. A command states the authority under
/// which it runs, so nothing in it selects another one.
///
/// # Panics
/// Panics if the embedded catalog lacks the definition.
pub(super) fn commands() -> &'static Binding {
    #[expect(
        clippy::expect_used,
        reason = "The publication check requires the embedded command definition."
    )]
    static INSTALLED: LazyLock<Binding> = LazyLock::new(|| {
        isotrip_tree::events::installed("https://isotrip.dev/format/host-command-1")
            .expect("INVARIANT: the embedded catalog registers the host command")
    });
    &INSTALLED
}

/// The refusal of a document that its definition cannot read. A value outside
/// the record is `invalid`.
pub(super) fn unread(error: &isotrip_tree::Error, invalid: super::Code) -> super::Failure {
    match error.code() {
        isotrip_format::Code::Type => invalid.into(),
        _ => error.into(),
    }
}

const REPLY: &str = "https://isotrip.dev/format/host-reply-1";

/// The definition of the replies of a host to its commands.
///
/// A reply is the protocol of the host itself. Its operations are the installed
/// ones, so a command that withdraws one still gets its reply. A receiver
/// supplies another layout.
#[derive(Debug, Clone)]
pub struct ReplyDefinition {
    registry: Registry,
    alias: Alias,
    spec: Arc<FormatSpec>,
}

impl ReplyDefinition {
    /// Select the installed reply definition. A plan of `storage` replaces the
    /// definition of its alias.
    ///
    /// # Errors
    /// Refuses a replacement that cannot write a reply.
    pub fn compile(storage: &[(Alias, Plan)]) -> std::result::Result<Self, isotrip_format::Code> {
        let registry = crate::host::operations();
        let (alias, spec) = registry
            .carriers()
            .find(|(_, spec)| spec.id == REPLY)
            .ok_or(isotrip_format::Code::Bind)?;
        let selected = storage.iter().find(|(key, _)| key == alias);
        let spec = selected.map_or_else(|| Arc::clone(spec), |(_, plan)| plan.definition());
        let alias = alias.clone();
        Binding::compile(&registry, alias.clone(), Arc::clone(&spec), Amounts::MAX)?
            .plan(Direction::Write)?;
        Ok(Self {
            registry,
            alias,
            spec,
        })
    }

    /// The reply definition of the embedded catalog.
    /// # Panics
    /// Panics if the embedded catalog lacks the reply definition.
    #[must_use]
    pub fn installed() -> &'static Self {
        #[expect(
            clippy::expect_used,
            reason = "The publication check requires the embedded reply definition."
        )]
        static INSTALLED: LazyLock<ReplyDefinition> = LazyLock::new(|| {
            ReplyDefinition::compile(&[])
                .expect("INVARIANT: the embedded catalog registers the host reply")
        });
        &INSTALLED
    }

    /// Write `value` in at most `bytes` bytes and `depth` open containers.
    pub(super) fn write(
        &self,
        value: &impl Encode,
        bytes: usize,
        depth: usize,
        stop: &isotrip_model::Cancellation,
    ) -> std::result::Result<Vec<u8>, isotrip_tree::Error> {
        let mut limits = Amounts::MAX;
        limits.set(Quantity::Product, bytes);
        limits.set(Quantity::Depth, depth);
        let binding = Binding::compile(
            &self.registry,
            self.alias.clone(),
            Arc::clone(&self.spec),
            limits,
        )?;
        binding.encode(value, stop)
    }
}

/// One of the documents of [`EvidenceDefinitions`].
#[derive(Clone, Copy)]
pub(super) enum Document {
    Contract,
    Projection,
    Realization,
    Report,
    Steps,
    Inspection,
    Control,
}

/// The report of one transfer or of a composed path, in report order.
#[derive(Debug, Model)]
#[model(rename_all = "camelCase")]
pub(super) struct Report<'a> {
    pub(super) revision: Cow<'a, str>,
    pub(super) id: Cow<'a, str>,
    pub(super) route: Cow<'a, str>,
    pub(super) from: Cow<'a, str>,
    pub(super) to: Cow<'a, str>,
    pub(super) scope: Cow<'a, str>,
    pub(super) requested: Cow<'a, str>,
    pub(super) recover: Cow<'a, str>,
    pub(super) input: Cow<'a, str>,
    pub(super) request: Cow<'a, str>,
    pub(super) status: Cow<'a, str>,
    pub(super) achieved: Option<Cow<'a, str>>,
    pub(super) recovery: Option<Cow<'a, str>>,
    pub(super) commitment: Option<Cow<'a, str>>,
    pub(super) witnesses: Vec<Delivered<'a>>,
    pub(super) losses: Vec<Feature>,
    pub(super) exclusions: Vec<Feature>,
    pub(super) dependencies: Vec<Cow<'a, str>>,
    pub(super) types: Vec<TypeBinding>,
    pub(super) check: Option<Cow<'a, str>>,
    pub(super) error: Option<Diagnostic<'a>>,
    #[model(default, skip_if = Option::is_none)]
    pub(super) asset: Option<Selected<'a>>,
    #[model(default, skip_if = Option::is_none)]
    pub(super) matrix_definition: Option<Cow<'a, str>>,
    #[model(default, skip_if = Option::is_none)]
    pub(super) dataset_definitions: Option<Vec<[String; 3]>>,
    #[model(default, skip_if = Option::is_none)]
    pub(super) unit_definition: Option<Cow<'a, str>>,
    /// The request and report commitments of each step of a composed path.
    #[model(default, skip_if = Option::is_none)]
    pub(super) steps: Option<Vec<Reference<'a>>>,
}

/// A witness that accompanies a delivery.
#[derive(Debug, PartialEq, Eq, Model)]
pub(super) struct Delivered<'a> {
    pub(super) role: Cow<'a, str>,
    pub(super) format: Cow<'a, str>,
    pub(super) commitment: Cow<'a, str>,
}

/// The refusal that a report states.
#[derive(Debug, Model)]
pub(super) struct Diagnostic<'a> {
    pub(super) code: Cow<'a, str>,
    pub(super) record: Option<Cow<'a, str>>,
    pub(super) offset: Option<Cow<'a, str>>,
}

/// The asset that a route selected.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub(super) struct Selected<'a> {
    pub(super) key: Cow<'a, str>,
    pub(super) media: Cow<'a, str>,
    pub(super) profile: Cow<'a, str>,
}

/// The commitments of one step of a composed path.
#[derive(Debug, Model)]
pub(super) struct Reference<'a> {
    pub(super) request: Cow<'a, str>,
    pub(super) report: Cow<'a, str>,
}

/// The account of one offered or required type binding.
#[derive(Debug, Clone, Model)]
#[model(rename_all = "camelCase")]
pub(super) struct TypeBinding {
    pub(super) asset: String,
    pub(super) check: String,
    pub(super) coverage: String,
    pub(super) mapping: String,
    pub(super) pin: String,
    pub(super) schema_hash: Option<String>,
    pub(super) source_hash: Option<String>,
}

/// The reply of an inspection, with its members in name order.
#[derive(Model)]
pub(super) struct Inspection<'a> {
    pub(super) assets: Vec<Inspected<'a>>,
    pub(super) dependencies: Vec<Cow<'a, str>>,
    pub(super) expanded: String,
    pub(super) explicit: String,
    pub(super) input: Cow<'a, str>,
    pub(super) omitted: Vec<Cow<'a, str>>,
    pub(super) status: Cow<'a, str>,
    pub(super) types: Vec<TypeBinding>,
    pub(super) verified: Vec<Cow<'a, str>>,
}

/// One asset of an inspected unit.
#[derive(Model)]
pub(super) struct Inspected<'a> {
    pub(super) bytes: String,
    pub(super) media: Cow<'a, str>,
    pub(super) profile: String,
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
