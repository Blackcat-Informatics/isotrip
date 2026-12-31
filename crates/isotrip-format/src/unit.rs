// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A file that carries one complete unit in one of several envelopes.
use super::{Algorithm, Code, Feature};
use isotrip_value::Model;
use std::{
    collections::BTreeSet,
    sync::{Arc, LazyLock},
};

/// One unit: its datasets, its assets and the records that bind them.
pub const UNIT: &str = "https://isotrip.dev/model/unit/1";

/// The first octets of each envelope. They state the edition and the envelope
/// of a file, and no header starts another one.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct EnvelopeHeaders {
    /// Records in the order of a closing directory.
    pub directory: Vec<u8>,
    /// Records that each commit to the one before.
    pub chain: Vec<u8>,
    /// One payload without records.
    pub single: Vec<u8>,
}

/// Endpoint names for explicit envelope selection in a transfer control.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct EnvelopeNames {
    /// Records in directory order.
    pub directory: String,
    /// Records in a chain.
    pub chain: String,
    /// One payload without records.
    pub single: String,
}

/// How a unit reads the source of an asset and states what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum AssetContent {
    /// Octets that the unit does not read.
    Opaque,
    /// The values of one ordered tree.
    Values,
    /// The cells of rectangular rows of text.
    Rows,
    /// Numbered lines.
    Lines,
    /// A type and the earlier asset whose content has it.
    Typed,
}

/// One kind of asset that a unit admits.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct AssetRule {
    /// The profile octet that states this kind.
    pub profile: u8,
    /// The admitted media types in their exact spelling, or `None` for every
    /// well-formed one. The first is the type of a new asset.
    pub media: Option<Vec<String>>,
    /// How the unit reads the source.
    pub content: AssetContent,
    /// Whether the unit admits a source that starts with a byte order mark.
    /// The operation that reads the content can still refuse one.
    pub mark: bool,
}

fn well_formed(media: &str) -> bool {
    let part = |text: &str| {
        let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        text.bytes().next().is_some_and(word)
            && text.bytes().all(|b| word(b) || b".+_-".contains(&b))
    };
    media
        .split_once('/')
        .is_some_and(|(a, b)| part(a) && part(b))
}

impl AssetRule {
    /// The rule for an asset with this profile and media type.
    #[must_use]
    pub fn admitting<'r>(rules: &'r [Self], profile: u8, media: &str) -> Option<&'r Self> {
        let admits = |rule: &&Self| match &rule.media {
            Some(named) => named.iter().any(|name| name == media),
            None => well_formed(media),
        };
        rules
            .iter()
            .find(|rule| rule.profile == profile)
            .filter(admits)
    }

    /// The first rule that reads `content`.
    #[must_use]
    pub fn reading(rules: &[Self], content: AssetContent) -> Option<&Self> {
        rules.iter().find(|rule| rule.content == content)
    }

    /// The assets that the installed definition of a unit admits.
    #[must_use]
    pub fn installed() -> &'static Arc<[Self]> {
        static INSTALLED: LazyLock<Arc<[AssetRule]>> = LazyLock::new(|| {
            let mut carriers = super::catalog().carriers();
            let assets = carriers.find_map(|(_, spec)| match &spec.storage {
                super::Storage::Unit(binding) => Some(binding.assets.clone()),
                _ => None,
            });
            assets.unwrap_or_default().into()
        });
        &INSTALLED
    }

    // A source that no operation reads can start with any octets.
    fn check(rules: &[Self]) -> bool {
        let profiles: BTreeSet<_> = rules.iter().map(|rule| rule.profile).collect();
        profiles.len() == rules.len()
            && rules.iter().all(|rule| {
                let named = rule.media.as_deref().unwrap_or(&[]);
                let unique: BTreeSet<_> = named.iter().collect();
                (rule.mark || rule.content != AssetContent::Opaque)
                    && (rule.media.is_none() || !named.is_empty())
                    && unique.len() == named.len()
                    && named.iter().all(|media| well_formed(media))
            })
    }
}

/// The storage of the model of complete units.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct UnitBinding {
    /// The first octets of each envelope.
    pub headers: EnvelopeHeaders,
    /// Distinct route endpoints for the three envelopes.
    pub endpoints: EnvelopeNames,
    /// The assets that a unit admits, one rule for each profile octet.
    pub assets: Vec<AssetRule>,
    /// One envelope operation. A directory reader can also admit its
    /// extensions. An empty sequence withdraws this direction.
    pub read: Vec<Algorithm>,
    /// The same operation as the reader, or empty to withdraw writing.
    pub write: Vec<Algorithm>,
    /// Envelopes and body encodings that the definition refuses.
    pub exclusions: BTreeSet<Feature>,
}

impl UnitBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let headers = &self.headers;
        let headers = [&headers.directory, &headers.chain, &headers.single];
        let ambiguous = headers.iter().enumerate().any(|(i, one)| {
            let others = headers.iter().enumerate().filter(|(j, _)| i != *j);
            one.is_empty() || others.into_iter().any(|(_, other)| other.starts_with(one))
        });
        let known = [
            Feature::RecordChain,
            Feature::SinglePayload,
            Feature::MappedAsset,
            Feature::ColumnAsset,
            Feature::CompressedBody,
        ];
        let names = &self.endpoints;
        let names = [&names.directory, &names.chain, &names.single];
        if ambiguous
            || names.iter().enumerate().any(|(i, name)| {
                name.is_empty()
                    || names[..i].contains(name)
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
            || !AssetRule::check(&self.assets)
            || !self.exclusions.iter().all(|f| known.contains(f))
            || self.read.iter().chain(&self.write).any(|operation| {
                operation
                    .contract()
                    .extension
                    .is_some_and(|(_, feature)| self.exclusions.contains(&feature))
            })
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}
