// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Alias, Direction, Engine, Ledger, Result, check_size};
use isotrip_octets::{read_octets, write_octets};

use std::borrow::Cow;
use std::sync::Arc;

/// The interpretation of the innermost byte stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    /// Uninterpreted octets, under the registration whose definition takes
    /// the whole extent alone.
    Octets(Alias),
    /// A registered file of one complete unit.
    Unit(Alias),
    /// One RDF 1.2 grammar.
    Rdf(Alias),
    /// A typed endpoint identified by a local storage binding.
    Typed(Alias),
    /// A registered text matrix or set of named records.
    Matrix(Alias),
    /// A registered ordered document.
    Tree(Alias),
    /// Registered source document or stream of documents.
    Documents(Alias),
    /// Registered outline with an exact source cover.
    Outline(Alias),
    /// Ordered part tree with its exact source.
    Parts(Alias),
}

impl Format {
    /// The installed text matrix registration.
    /// # Panics
    /// Panics if the embedded catalog is invalid.
    #[must_use]
    pub fn matrix() -> Self {
        Self::Matrix(isotrip_matrix::installed().alias().clone())
    }

    /// The installed ordered document registration.
    /// # Panics
    /// Panics if the embedded catalog is invalid.
    #[must_use]
    pub fn tree() -> Self {
        Self::Tree(isotrip_format::tree_definition().0.clone())
    }

    /// The installed registration of a file of one complete unit.
    /// # Panics
    /// Panics if the embedded catalog is invalid.
    #[must_use]
    pub fn unit() -> Self {
        Self::Unit(isotrip_wire::UnitFile::installed().alias().clone())
    }

    /// Stable identifier for a conversion endpoint.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Rdf(s) => &s.name,
            Self::Documents(codec)
            | Self::Outline(codec)
            | Self::Parts(codec)
            | Self::Octets(codec)
            | Self::Matrix(codec)
            | Self::Tree(codec)
            | Self::Unit(codec)
            | Self::Typed(codec) => &codec.name,
        }
    }
    /// Whether a unit keeps the source of this format as an asset under its
    /// media type. A dataset and a file of a unit yield the unit itself.
    pub(super) fn has_documents(&self) -> bool {
        matches!(
            self,
            Self::Documents(_)
                | Self::Outline(_)
                | Self::Parts(_)
                | Self::Octets(_)
                | Self::Matrix(_)
                | Self::Tree(_)
                | Self::Typed(_)
        )
    }
    pub(super) fn media(&self) -> &str {
        match self {
            Self::Documents(codec)
            | Self::Outline(codec)
            | Self::Parts(codec)
            | Self::Octets(codec)
            | Self::Matrix(codec)
            | Self::Tree(codec)
            | Self::Rdf(codec)
            | Self::Unit(codec)
            | Self::Typed(codec) => &codec.media,
        }
    }
}

/// Policy for the inverse of a checked forward conversion.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Allow declared losses in a readable projection.
    #[default]
    Useful,
    /// Carry recovery evidence when needed.
    Sidecar,
    /// Refuse realized losses.
    Strict,
    /// Always retain a complete source unit.
    Archive,
}

impl Preset {
    /// The name that a request uses for the policy.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Useful => "useful",
            Self::Sidecar => "sidecar",
            Self::Strict => "strict",
            Self::Archive => "archive",
        }
    }
}

/// A format inside ordered layers, innermost first. Each layer is the
/// registration of a definition of the model of opaque octets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// The content interpretation.
    pub format: Format,
    /// The layers in application order.
    pub layers: Vec<Alias>,
}

impl From<Format> for Endpoint {
    fn from(format: Format) -> Self {
        Self {
            format,
            layers: Vec::new(),
        }
    }
}

/// What a registration names, by the model of its definition.
pub(super) enum Named {
    Dataset(Alias),
    /// A file of one complete unit.
    Unit(Alias),
    /// A typed file of the rows model.
    Rows(Alias),
    Outline(Alias),
    Documents(Alias),
    Parts(Alias),
    Tree(Alias),
    Matrix(Alias),
    /// The model of opaque octets.
    Octets(Alias),
}

impl Endpoint {
    /// Whether a carrier spelling is the name of the shared unit in a loss record.
    #[must_use]
    pub fn reserved(name: &str) -> bool {
        name == "unit"
    }

    pub(super) fn resolve(name: &str, lookup: impl Fn(&str) -> Option<Named>) -> Result<Self> {
        let mut parts = name.split('.');
        let format = match parts.next() {
            Some(token) => match lookup(token) {
                Some(Named::Dataset(codec)) => Format::Rdf(codec),
                Some(Named::Unit(codec)) => Format::Unit(codec),
                Some(Named::Documents(codec)) => Format::Documents(codec),
                Some(Named::Outline(codec)) => Format::Outline(codec),
                Some(Named::Parts(codec)) => Format::Parts(codec),
                Some(Named::Matrix(codec)) => Format::Matrix(codec),
                Some(Named::Tree(codec)) => Format::Tree(codec),
                Some(Named::Rows(codec)) => Format::Typed(codec),
                Some(Named::Octets(codec)) => Format::Octets(codec),
                None => return Err(format!("unknown format {name}").into()),
            },
            None => return Err(format!("unknown format {name}").into()),
        };
        let mut endpoint = Self::from(format);
        for part in parts {
            let Some(Named::Octets(layer)) = lookup(part) else {
                return Err(format!("unknown encoding {part}").into());
            };
            endpoint.layers.push(layer);
        }
        Ok(endpoint)
    }
}

impl Engine<'_> {
    /// Admit the content of an endpoint of octets in one direction. Its
    /// definition takes the whole extent, so the content passes unchanged.
    fn admit_octets(&self, codec: &Alias, content: &[u8], direction: Direction) -> Result<()> {
        if !self.names_octets(codec, self.whole_extent()?) {
            return Err(isotrip_format::Code::Capability.into());
        }
        let plan = self.octets_plan(codec, direction)?;
        let limits = self.physical_limits();
        match direction {
            Direction::Read => read_octets(plan, content, limits, self.stop)?,
            Direction::Write => write_octets(plan, content, limits, self.stop)?,
            Direction::Edit => return Err(isotrip_format::Code::Capability.into()),
        };
        Ok(())
    }

    /// Remove the layers of an endpoint, the outermost first.
    pub(super) fn decode_layers<'b>(
        &self,
        endpoint: &Endpoint,
        input: &'b [u8],
        ledger: &mut Ledger,
    ) -> Result<Cow<'b, [u8]>> {
        let octets = matches!(endpoint.format, Format::Octets(_));
        if endpoint.layers.is_empty() && !octets && endpoint.format.codec().is_none() {
            check_size(input, self.document.bytes)?;
        }
        let mut data = Cow::Borrowed(input);
        for layer in endpoint.layers.iter().rev() {
            self.stop.check()?;
            let content = self.whole_extent()?;
            let plan = self.octets_plan(layer, Direction::Read)?;
            let decoded = read_octets(plan, &data, self.physical_limits(), self.stop)?.into_owned();
            data = Cow::Owned(decoded);
            // Nothing compares the layer with its content, and what the
            // definition skips is not in the content, so the step states no
            // observation.
            ledger.unobserved(&layer.name, &content.name, &data);
            ledger.define(vec![(Direction::Read, Arc::new(plan.pin().clone()))])?;
        }
        if let Format::Octets(codec) = &endpoint.format {
            self.admit_octets(codec, &data, Direction::Read)?;
        }
        Ok(data)
    }

    /// Apply the layers of an endpoint, the innermost first, and read each one
    /// back under its definition.
    pub(super) fn encode_layers(
        &self,
        endpoint: &Endpoint,
        mut data: Vec<u8>,
        ledger: &mut Ledger,
    ) -> Result<Vec<u8>> {
        if let Format::Octets(codec) = &endpoint.format {
            self.admit_octets(codec, &data, Direction::Write)?;
        }
        for layer in &endpoint.layers {
            self.stop.check()?;
            let content = self.whole_extent()?;
            let writer = self.octets_plan(layer, Direction::Write)?;
            let reader = self.octets_plan(layer, Direction::Read)?;
            let limits = self.physical_limits();
            let encoded = write_octets(writer, &data, limits, self.stop)?.into_owned();
            let reproduced = *read_octets(reader, &encoded, limits, self.stop)? == *data;
            ledger.exact(&content.name, &layer.name, &encoded, reproduced)?;
            ledger.define(vec![
                (Direction::Write, Arc::new(writer.pin().clone())),
                (Direction::Read, Arc::new(reader.pin().clone())),
            ])?;
            data = encoded;
        }
        Ok(data)
    }
}

impl std::str::FromStr for Preset {
    type Err = super::Error;
    fn from_str(name: &str) -> Result<Self> {
        match name {
            "useful" => Ok(Self::Useful),
            "strict" => Ok(Self::Strict),
            "archive" => Ok(Self::Archive),
            "sidecar" => Ok(Self::Sidecar),
            _ => Err(format!("unknown tradeoff {name}").into()),
        }
    }
}
