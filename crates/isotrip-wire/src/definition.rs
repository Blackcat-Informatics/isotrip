// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The registered definition that selects the envelopes of a unit file.
use crate::{Cancellation, Error, FileLimits, Mode, Opened, PriorStore, Reader};
use isotrip_format::{
    Algorithm, Alias, AssetRule, Code, Direction, Feature, FormatSpec, Plan, Registry, Storage,
    Traversals,
};
use std::sync::{Arc, LazyLock};

/// The envelopes that this package reads and writes.
#[must_use]
pub fn registry() -> Registry {
    Registry::new([
        Algorithm::DirectoryRecords,
        Algorithm::ChainedRecords,
        Algorithm::SinglePayload,
        Algorithm::AssembleParts,
        Algorithm::RestoreColumns,
        Algorithm::ExpandFrame,
    ])
}

fn envelope(operation: Algorithm) -> Result<Mode, Code> {
    match operation {
        Algorithm::DirectoryRecords => Ok(Mode::Archive),
        Algorithm::ChainedRecords => Ok(Mode::Stream),
        Algorithm::SinglePayload => Ok(Mode::Compact),
        _ => Err(Code::Capability),
    }
}

/// A profile in an implemented envelope retains its meaning. A receiver
/// may withdraw media types or forbid a byte order mark.
pub(super) fn compatible(rule: &AssetRule) -> bool {
    let installed = AssetRule::installed();
    let Some(base) = installed.iter().find(|base| base.profile == rule.profile) else {
        return false;
    };
    base.content == rule.content
        && (base.mark || !rule.mark)
        && match &rule.media {
            None => base.media.is_none(),
            Some(names) => names
                .iter()
                .all(|media| AssetRule::admitting(installed, rule.profile, media).is_some()),
        }
}

/// A registered unit file and the envelopes that its definition admits.
#[derive(Debug, Clone)]
pub struct UnitFile {
    traversals: Arc<Traversals>,
    asset_rules: Arc<[AssetRule]>,
}

/// A header and its registered reader, before verification of the file.
#[derive(Debug)]
pub struct SelectedUnit<'a> {
    bytes: &'a [u8],
    mode: Mode,
    plan: &'a Plan,
    profiles: &'a Arc<[AssetRule]>,
}

impl<'a> SelectedUnit<'a> {
    /// Verify a self-contained file under the selected plan and its asset
    /// rules. The caller supplies all ceilings, schema pins and source readers.
    /// # Errors
    /// Return the first wire failure, including a missing or excluded body
    /// operation, cancellation or a limit. No partial unit is returned.
    pub fn open(self, mut limits: FileLimits<'a>, stop: &Cancellation) -> Result<Opened, Error> {
        limits.unit.profiles = self.profiles;
        Reader {
            mode: self.mode,
            expected: None,
            store: &PriorStore::new(),
            predicate: false,
            limits,
        }
        .open_with(self.bytes, Bodies::Registered(self.plan), stop)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Bodies<'a> {
    Direct,
    Registered(&'a Plan),
}

impl Bodies<'_> {
    pub(super) fn require(self, feature: Feature, at: usize) -> Result<(), Error> {
        match self {
            Self::Direct => Ok(()),
            Self::Registered(plan) => plan.feature(feature).map(drop).map_err(|code| {
                match code {
                    Code::Excluded => crate::Code::Excluded,
                    Code::Capability => crate::Code::Capability,
                    _ => crate::Code::Bind,
                }
                .at(at)
            }),
        }
    }
}

impl UnitFile {
    /// Compile the registered directions. A definition with headers that this
    /// package does not implement keeps its registration and has no direction.
    /// # Errors
    /// Refuse another model, an invalid definition or a change to the
    /// profile assignments of an implemented envelope.
    pub fn compile(registry: &Registry, alias: Alias, spec: Arc<FormatSpec>) -> Result<Self, Code> {
        let Storage::Unit(binding) = &spec.storage else {
            return Err(Code::Bind);
        };
        let headers = &binding.headers;
        let implemented = [
            (&headers.directory, Mode::Archive),
            (&headers.chain, Mode::Stream),
            (&headers.single, Mode::Compact),
        ]
        .into_iter()
        .all(|(header, mode)| *header == mode.header());
        if implemented && !binding.assets.iter().all(compatible) {
            return Err(Code::Bind);
        }
        let asset_rules = binding.assets.clone().into();
        let traversals = if implemented {
            Traversals::compile(registry, alias, spec)?
        } else {
            Traversals::compile(&Registry::new([]), alias, spec)?
        };
        Ok(Self {
            traversals: Arc::new(traversals),
            asset_rules,
        })
    }

    /// The registration of the embedded catalog.
    /// # Panics
    /// Panics if the embedded catalog registers no unit file.
    #[must_use]
    pub fn installed() -> &'static Self {
        #[expect(
            clippy::expect_used,
            reason = "The publication check requires the embedded definition."
        )]
        static INSTALLED: LazyLock<UnitFile> = LazyLock::new(|| {
            isotrip_format::catalog()
                .carriers()
                .find(|(_, spec)| matches!(spec.storage, Storage::Unit(_)))
                .ok_or(Code::Bind)
                .and_then(|(alias, spec)| {
                    UnitFile::compile(&registry(), alias.clone(), Arc::clone(spec))
                })
                .expect("INVARIANT: the embedded catalog registers a unit file")
        });
        &INSTALLED
    }

    /// The name and the media type of the registration.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        self.traversals.alias()
    }

    /// The assets that a unit of this registration admits.
    #[must_use]
    pub fn asset_rules(&self) -> &Arc<[AssetRule]> {
        &self.asset_rules
    }

    /// The plan of one direction.
    /// # Errors
    /// Refuse a direction that the definition or the receiver withdraws.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        self.traversals.plan(direction)
    }

    /// Select the reader and bind it to these bytes. Only the header is checked.
    /// # Errors
    /// Return the header or operation refusal of [`Self::admit`].
    pub fn select<'a>(&'a self, bytes: &'a [u8]) -> Result<SelectedUnit<'a>, Code> {
        Ok(SelectedUnit {
            bytes,
            mode: self.admit(bytes)?,
            plan: self.plan(Direction::Read)?,
            profiles: self.asset_rules(),
        })
    }

    /// The envelope of `bytes`, which its header states.
    /// # Errors
    /// Refuse an unknown header with [`Code::Type`], an envelope that the
    /// definition excludes with [`Code::Excluded`] and one whose operation the
    /// receiver lacks with [`Code::Capability`].
    pub fn admit(&self, bytes: &[u8]) -> Result<Mode, Code> {
        let plan = self.plan(Direction::Read)?;
        let mode = Mode::from_header(bytes).ok_or(Code::Type)?;
        let primary = envelope(plan.terminal())?;
        if mode == primary {
            return Ok(primary);
        }
        let feature = match (primary, mode) {
            (Mode::Archive, Mode::Stream) => Feature::RecordChain,
            (Mode::Archive, Mode::Compact) => Feature::SinglePayload,
            _ => return Err(Code::Excluded),
        };
        envelope(plan.feature(feature)?)
    }

    /// The envelope that the writer emits.
    /// # Errors
    /// Refuse a withdrawn writer.
    pub fn written(&self) -> Result<Mode, Code> {
        envelope(self.plan(Direction::Write)?.terminal())
    }
}
