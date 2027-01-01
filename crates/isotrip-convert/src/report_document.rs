// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed form of a conversion report. A registered definition owns its
//! bytes: these records state the members and their order, and write nothing.

use isotrip_ledger::LedgerDocument;
use isotrip_value::{
    Decode, Describe, Description, Encode, Event, Model, ModelError, ModelPath, ReadHint, Scalar,
    ValueReader, ValueWriter,
};

/// The identity of the definition that owns the bytes of a conversion report.
pub const DEFINITION: &str = "https://isotrip.dev/format/conversion-report-1";

/// The version that a report states. It rises when a member changes its name,
/// its order or its meaning. A definition alone decides the white space.
pub(super) const VERSION: u32 = 3;

/// The digests that a delivered report claims, one for each step.
#[derive(Model)]
#[model(ignore_unknown_fields)]
pub(super) struct Claims {
    pub(super) steps: Vec<Claim>,
}

#[derive(Model)]
#[model(ignore_unknown_fields)]
pub(super) struct Claim {
    pub(super) primary: String,
}

#[derive(Model)]
pub(super) struct Report<'a> {
    pub(super) version: u32,
    pub(super) status: String,
    #[model(default, skip_if = Option::is_none)]
    pub(super) refusal: Option<RefusalRecord>,
    pub(super) steps: Vec<StepRecord<'a>>,
    pub(super) reader: Option<ReaderRecord>,
    pub(super) counts: Vec<CountRecord>,
}

#[derive(Model)]
pub(super) struct RefusalRecord {
    pub(super) code: String,
    pub(super) loss: String,
    pub(super) step: u64,
    pub(super) occurrence: String,
    pub(super) reason: String,
}

#[derive(Model)]
pub(super) struct StepRecord<'a> {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) preset: String,
    pub(super) operation: String,
    pub(super) primary: String,
    pub(super) witness: Option<String>,
    pub(super) pins: Vec<PinRecord>,
    pub(super) contract: LedgerDocument<'a>,
    pub(super) projected: Option<LedgerDocument<'a>>,
    pub(super) realized: Option<LedgerDocument<'a>>,
    pub(super) returned: Returned<'a>,
    pub(super) carried: Vec<CarriedRecord>,
}

#[derive(Model)]
pub(super) struct PinRecord {
    pub(super) direction: String,
    pub(super) pin: String,
}

#[derive(Model)]
pub(super) struct CarriedRecord {
    pub(super) origin: u64,
    pub(super) code: String,
    #[model(default, skip_if = Option::is_none)]
    pub(super) count: Option<u64>,
    #[model(default, skip_if = Option::is_none)]
    pub(super) archive: Option<String>,
}

#[derive(Model)]
pub(super) struct ReaderRecord {
    pub(super) carrier: String,
    pub(super) pin: String,
}

#[derive(Model)]
pub(super) struct CountRecord {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) code: String,
    pub(super) note: String,
    #[model(default, skip_if = Option::is_none)]
    pub(super) count: Option<u64>,
}

/// What a step still lacks after recovery. A record with the same entries as
/// `realized` names it, so that no occurrence is written twice.
pub(super) enum Returned<'a> {
    /// The text `"realized"`.
    Realized,
    /// A record of its own, or `null` while no recovery was decided.
    Record(Option<LedgerDocument<'a>>),
}

/// The text that stands for the `realized` record.
const REALIZED: &str = "realized";

impl Describe for Returned<'_> {
    fn describe() -> Description {
        LedgerDocument::describe()
    }
}

impl Encode for Returned<'_> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        match self {
            Self::Realized => REALIZED.encode(path, writer),
            Self::Record(record) => record.encode(path, writer),
        }
    }
}

impl<'de: 'a, 'a> Decode<'de> for Returned<'a> {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        match reader.read(path, ReadHint::Any)? {
            Some(Event::Scalar(Scalar::Text(text))) if text == REALIZED => Ok(Self::Realized),
            Some(Event::Scalar(Scalar::Unit | Scalar::None)) => Ok(Self::Record(None)),
            Some(first @ Event::Begin { .. }) => {
                let mut replay = Replay {
                    first: Some(first),
                    rest: reader,
                };
                LedgerDocument::decode(path, &mut replay).map(|record| Self::Record(Some(record)))
            }
            _ => Err(ModelError::mismatch(path, "a ledger, realized or null")),
        }
    }
}

/// A reader that hands out one event that was read ahead, then the rest.
struct Replay<'r, 'de> {
    first: Option<Event<'de>>,
    rest: &'r mut dyn ValueReader<'de>,
}

impl<'de> ValueReader<'de> for Replay<'_, 'de> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        match self.first.take() {
            Some(event) => Ok(Some(event)),
            None => self.rest.read(path, hint),
        }
    }

    fn bounds(&self) -> isotrip_value::TextBounds<'_> {
        self.rest.bounds()
    }
}
