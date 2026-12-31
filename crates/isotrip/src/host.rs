// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Engine, Physical, Typed};
use isotrip_format::{
    Algorithm, Alias, Amounts, Code, Direction, Directions, FormatSpec, Interpretation,
    LineFraming, Plan, Registry, Storage,
};
use isotrip_profile::Source;
use std::sync::{Arc, LazyLock};

/// Every operation that the packages of this build provide.
#[expect(
    clippy::expect_used,
    reason = "Each package registers its own operations, and the tests of the installed engine join them."
)]
pub(crate) fn operations() -> Registry {
    isotrip_columnar::registry()
        .join(isotrip_exchange::registry())
        .and_then(|r| r.join(isotrip_octets::registry()))
        .and_then(|r| r.join(isotrip_rdf::registry()))
        .and_then(|r| r.join(isotrip_tree::registry()))
        .and_then(|r| r.join(isotrip_matrix::registry()))
        .and_then(|r| r.join(isotrip_parts::registry()))
        .and_then(|r| r.join(isotrip_outline::registry()))
        .and_then(|r| r.join(isotrip_wire::registry()))
        .expect("INVARIANT: no operation belongs to two packages")
}

pub(crate) struct Local {
    pub registry: Registry,
    pub limits: Amounts,
    pub tree_limits: Amounts,
    pub matrix_limits: Amounts,
    pub document_limits: Amounts,
    pub part_limits: Amounts,
    pub dataset_limits: Amounts,
    pub storage: Vec<(Alias, isotrip_format::Plan)>,
}

impl Local {
    pub(crate) fn installed(limits: Amounts) -> Self {
        Self {
            registry: operations(),
            tree_limits: limits,
            matrix_limits: limits,
            document_limits: limits,
            part_limits: limits,
            dataset_limits: limits,
            limits,
            storage: Vec::new(),
        }
    }

    pub(crate) fn receiver(
        &self,
        documents: crate::DocumentLimits,
    ) -> isotrip_exchange::Receiver<'_> {
        isotrip_exchange::Receiver {
            documents,
            tables: &isotrip_columnar::Operations,
            registry: &self.registry,
            limits: self.limits,
            storage: &self.storage,
        }
    }

    /// The reply definition that the receiver selected.
    pub(crate) fn replies(&self) -> Result<crate::ReplyDefinition, Code> {
        crate::ReplyDefinition::compile(&self.storage)
    }

    /// Explicit endpoints belong to the installed unit registration. A second
    /// catalog registration serves only transfers that name it directly.
    pub(crate) fn unit_file(&self) -> Result<isotrip_wire::UnitFile, Code> {
        let installed = isotrip_wire::UnitFile::installed().alias();
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(a, _)| *a == installed)
            .ok_or(Code::Bind)?;
        let file = isotrip_wire::UnitFile::compile(
            &self.registry,
            alias.clone(),
            self.selected(alias, spec),
        )?;
        for (name, _) in file.endpoints() {
            if self.registry.carriers().any(|(a, _)| a.recognizes(name)) {
                return Err(Code::Conflict);
            }
        }
        Ok(file)
    }

    /// The evidence definitions that the receiver selected.
    pub(crate) fn evidence(&self) -> Result<crate::EvidenceDefinitions, Code> {
        crate::EvidenceDefinitions::compile(&self.registry, &self.storage)
    }

    /// The definition of a conversion report that the receiver selected.
    pub(crate) fn report(&self) -> Result<isotrip_tree::events::Binding, Code> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(_, spec)| spec.id == crate::convert::REPORT_DEFINITION)
            .ok_or(Code::Bind)?;
        let selected = self.selected(alias, spec);
        let binding = isotrip_tree::events::Binding::compile(
            &self.registry,
            alias.clone(),
            selected,
            Amounts::MAX,
        )?;
        binding.plan(Direction::Read)?;
        binding.plan(Direction::Write)?;
        Ok(binding)
    }

    /// The definition that the receiver selected for a registration.
    fn selected(&self, alias: &Alias, spec: &Arc<FormatSpec>) -> Arc<FormatSpec> {
        self.storage
            .iter()
            .find(|(key, _)| key == alias)
            .map_or_else(|| Arc::clone(spec), |(_, reader)| reader.definition())
    }

    pub(crate) fn image(&self, name: &str) -> Result<isotrip_tree::image::Binding, Code> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .ok_or(Code::Bind)?;
        if !matches!(spec.storage, Storage::Image(_)) {
            return Err(Code::Capability);
        }
        isotrip_tree::image::Binding::compile(
            &self.registry,
            alias.clone(),
            self.selected(alias, spec),
            self.limits,
        )
    }

    pub(crate) fn events(&self, name: &str) -> Result<isotrip_tree::events::Binding, Code> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .ok_or(Code::Bind)?;
        if !matches!(spec.storage, Storage::Events(_)) {
            return Err(Code::Capability);
        }
        isotrip_tree::events::Binding::compile(
            &self.registry,
            alias.clone(),
            self.selected(alias, spec),
            self.limits,
        )
    }

    pub(crate) fn document_tree(
        &self,
        name: &str,
    ) -> Result<Option<isotrip_tree::documents::Binding>, Code> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .ok_or(Code::Bind)?;
        if !matches!(spec.storage, Storage::Documents(_)) {
            return Ok(None);
        }
        self.compile_document_tree(alias, self.selected(alias, spec))
            .map(Some)
    }

    fn compile_document_tree(
        &self,
        alias: &Alias,
        spec: Arc<FormatSpec>,
    ) -> Result<isotrip_tree::documents::Binding, Code> {
        isotrip_tree::documents::Binding::compile(
            &self.registry,
            alias.clone(),
            spec,
            self.document_limits,
        )
    }

    pub(crate) fn outline(&self, name: &str) -> Result<Option<isotrip_outline::Binding>, Code> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .ok_or(Code::Bind)?;
        if !matches!(spec.storage, Storage::Outline(_)) {
            return Ok(None);
        }
        self.compile_outline(alias, self.selected(alias, spec))
            .map(Some)
    }

    fn compile_outline(
        &self,
        alias: &Alias,
        spec: Arc<FormatSpec>,
    ) -> Result<isotrip_outline::Binding, Code> {
        isotrip_outline::Binding::compile(&self.registry, alias.clone(), spec, self.limits)
    }

    pub(crate) fn tree(&self, name: &str) -> Result<isotrip_tree::Binding, Code> {
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .ok_or(Code::Bind)?;
        if !matches!(spec.storage, Storage::Tree(_)) {
            return Err(Code::Capability);
        }
        isotrip_tree::Binding::compile(
            &self.registry,
            alias.clone(),
            self.selected(alias, spec),
            self.tree_limits,
        )
    }

    pub(crate) fn matrix(&self) -> Result<isotrip_matrix::Binding, Code> {
        let known = isotrip_matrix::installed().alias();
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(alias, _)| *alias == known)
            .ok_or(Code::Bind)?;
        isotrip_matrix::Binding::compile(
            &self.registry,
            alias.clone(),
            &self.selected(alias, spec),
            self.matrix_limits,
        )
    }

    pub(crate) fn batches(&self) -> Result<isotrip_columnar::Matrices, Code> {
        let known = isotrip_format::matrix_binding();
        let (alias, spec) = self
            .registry
            .carriers()
            .find(|(alias, _)| *alias == &known)
            .ok_or(Code::Bind)?;
        isotrip_columnar::Matrices::compile(&self.registry, alias, self.selected(alias, spec))
    }

    fn install_rows(
        &self,
        mut host: Physical,
        alias: &Alias,
        selected: Arc<FormatSpec>,
    ) -> Result<Physical, Code> {
        match Directions::compile(&self.registry, Arc::clone(&selected)) {
            Ok(pair) => {
                host = install_reader(host, alias, Arc::new(pair.reader().clone()), self.limits);
                host = install_writer(host, alias, Arc::new(pair), self.limits);
            }
            Err(Code::Capability) => match self.registry.compile(selected, Direction::Read) {
                Ok(reader) => {
                    host = install_reader(host, alias, Arc::new(reader), self.limits);
                }
                Err(Code::Capability) => host = host.register(alias.clone()),
                Err(code) => return Err(code),
            },
            Err(code) => return Err(code),
        }
        Ok(host)
    }

    pub(crate) fn datasets(&self) -> Result<Vec<isotrip_rdf::Binding>, Code> {
        isotrip_rdf::bindings(&self.registry, &self.storage, self.dataset_limits)
    }

    pub(crate) fn physical(&self) -> Result<Physical, Code> {
        let mut host =
            Physical::with_model_limits(self.limits, self.matrix_limits, self.dataset_limits);
        // The registrations whose definition takes the whole extent alone.
        let mut whole = Vec::new();
        // The definitions of the model of lines.
        let mut lines = Vec::new();
        let mut trees = Vec::new();
        let mut matrices = Vec::new();
        let mut parts = Vec::new();
        let mut document_trees = Vec::new();
        let mut outlines = Vec::new();
        let mut units = Vec::new();
        for (alias, spec) in self.registry.carriers() {
            let selected = self.selected(alias, spec);
            match &selected.storage {
                // Event-only registrations expose typed rewriting without a source cover.
                Storage::Dataset(_) | Storage::Events(_) | Storage::Image(_) => (),
                Storage::Unit(_) => units.push(isotrip_wire::UnitFile::compile(
                    &self.registry,
                    alias.clone(),
                    selected,
                )?),
                Storage::Rows(_) => host = self.install_rows(host, alias, selected)?,
                Storage::Documents(_) => {
                    document_trees.push(self.compile_document_tree(alias, selected)?);
                }
                Storage::Outline(_) => {
                    outlines.push(self.compile_outline(alias, selected)?);
                }
                Storage::Parts(_) => {
                    parts.push(isotrip_parts::Binding::compile(
                        &self.registry,
                        alias.clone(),
                        selected,
                        self.part_limits,
                    )?);
                }
                Storage::Matrix(_) => {
                    matrices.push(isotrip_matrix::Binding::compile(
                        &self.registry,
                        alias.clone(),
                        &selected,
                        self.matrix_limits,
                    )?);
                }
                Storage::Tree(_) => {
                    trees.push(isotrip_tree::Binding::compile(
                        &self.registry,
                        alias.clone(),
                        selected,
                        self.tree_limits,
                    )?);
                }
                Storage::Octets(_) => {
                    if takes_whole_extent(&selected) {
                        whole.push((alias.clone(), Arc::clone(&selected)));
                    }
                    host = install_octets(&self.registry, host, alias, selected)?;
                }
                // No endpoint of this build carries ordered lines. The
                // definition serves the sources of the lines profile, whose
                // specification fixes where a line ends. A definition with
                // another framing describes other lines and does not qualify.
                Storage::Lines(binding) => {
                    if profile_framing() == Ok(binding.framing) {
                        lines.push(selected);
                    }
                }
            }
        }
        let host = host
            .lines(compile_lines(&self.registry, lines)?)
            .tables(self.registry.table())
            .losses(self.registry.losses())
            .registered(&self.registry)
            .report(self.report());
        Ok(host
            .datasets(self.datasets()?)
            .trees(trees)
            .document_trees(document_trees)
            .outlines(outlines)
            .units(units)
            .parts(parts)
            .matrices(matrices)
            .whole_extent(octets_name(&whole)))
    }
}

/// The registration that names the octets among those whose definition takes
/// the whole extent alone. Further registrations of one definition are one
/// candidate. A registration of the build comes before a supplied one, and
/// the names decide between supplied ones, so the order of a supplied catalog
/// does not select the name that a report and an archive state.
fn octets_name(candidates: &[(Alias, Arc<FormatSpec>)]) -> Result<Alias, Code> {
    fn rank(alias: &Alias) -> (bool, &str) {
        let installed = isotrip_format::catalog()
            .carriers()
            .any(|(known, _)| known == alias);
        (!installed, &alias.name)
    }
    let (name, spec) = candidates
        .iter()
        .min_by_key(|(alias, _)| rank(alias))
        .ok_or(Code::Capability)?;
    if candidates.iter().any(|(_, other)| other != spec) {
        return Err(Code::Conflict);
    }
    Ok(name.clone())
}

/// The plan of the one definition of the model of lines that offers a reader.
/// A definition whose read traversal is withdrawn divides no source and is no
/// candidate, and two registrations of one definition are one candidate. The
/// inner error says why the receiver has none: no definition or operation is
/// available, or several definitions qualify.
fn compile_lines(
    registry: &Registry,
    definitions: Vec<Arc<FormatSpec>>,
) -> Result<Result<Plan, Code>, Code> {
    let mut readers = definitions
        .into_iter()
        .filter(|spec| !spec.storage.read().is_empty());
    let Some(spec) = readers.next() else {
        return Ok(Err(Code::Capability));
    };
    if readers.any(|other| other != spec) {
        return Ok(Err(Code::Conflict));
    }
    match registry.compile(spec, Direction::Read) {
        Ok(plan) => Ok(Ok(plan)),
        Err(Code::Capability) => Ok(Err(Code::Capability)),
        Err(code) => Err(code),
    }
}

/// The plan of lines of the installed definition, for the file routes of a
/// command, which take no registration from a request.
#[expect(
    clippy::expect_used,
    reason = "The embedded catalog is immutable and checked by the publication test."
)]
pub(crate) fn installed_lines() -> Result<&'static Plan, Code> {
    static PLAN: LazyLock<Result<Plan, Code>> = LazyLock::new(|| {
        let registry = operations();
        let definitions = registry
            .carriers()
            .filter(|(_, spec)| matches!(spec.storage, Storage::Lines(_)))
            .map(|(_, spec)| Arc::clone(spec))
            .collect();
        compile_lines(&registry, definitions).expect("invalid embedded storage definitions")
    });
    PLAN.as_ref().map_err(|code| *code)
}

/// The framing of the lines profile: that of the installed definition of the
/// model of lines.
fn profile_framing() -> Result<LineFraming, Code> {
    match installed_lines()?.storage() {
        Storage::Lines(binding) => Ok(binding.framing),
        Storage::Rows(_)
        | Storage::Octets(_)
        | Storage::Tree(_)
        | Storage::Matrix(_)
        | Storage::Dataset(_)
        | Storage::Events(_)
        | Storage::Image(_)
        | Storage::Unit(_)
        | Storage::Documents(_)
        | Storage::Outline(_)
        | Storage::Parts(_) => Err(Code::Capability),
    }
}

/// Whether the definition is of opaque octets, reads the whole extent alone,
/// and writes it alone or not at all. A definition that withdraws its writer
/// still names the octets, so a layer over them reads, and the write of the
/// octets finds no plan.
fn takes_whole_extent(spec: &FormatSpec) -> bool {
    let chain = [Algorithm::WholeExtent];
    matches!(
        &spec.storage,
        Storage::Octets(binding)
            if binding.read == chain && (binding.write.is_empty() || binding.write == chain)
    )
}

/// Compile the plans of a definition of opaque octets. A writer is installed
/// only where its reader can reopen what it writes.
fn install_octets(
    registry: &Registry,
    host: Physical,
    alias: &Alias,
    spec: Arc<FormatSpec>,
) -> Result<Physical, Code> {
    let (reader, writer) = match Directions::compile(registry, Arc::clone(&spec)) {
        Ok(pair) => (Some(pair.reader().clone()), Some(pair.writer().clone())),
        Err(Code::Capability) => match registry.compile(spec, Direction::Read) {
            Ok(reader) => (Some(reader), None),
            Err(Code::Capability) => (None, None),
            Err(code) => return Err(code),
        },
        Err(code) => return Err(code),
    };
    Ok(host.octets(alias.clone(), reader, writer))
}

fn install_reader(
    host: Physical,
    alias: &Alias,
    reader: Arc<isotrip_format::Plan>,
    limits: Amounts,
) -> Physical {
    let read = Arc::clone(&reader);
    let structural = reader
        .binding()
        .is_ok_and(|binding| binding.dialect.is_none())
        || !reader.columns().is_empty();
    let host = host.reading(alias.clone(), move |profile, bytes, stop| {
        let source = Source::from_bytes(profile.codec(), bytes);
        let projection = isotrip_columnar::read_with(&read, profile, source, limits, false, stop)?;
        let fields = profile.binding().columns.to_vec();
        let (rows, dataset) = projection.into_rows_and_dataset();
        Ok(Typed {
            fields,
            rows,
            dataset: Some(dataset),
        })
    });
    if !structural {
        return host;
    }
    host.inferring(alias.clone(), move |_, bytes, limits, stop| {
        let (fields, rows) = isotrip_columnar::describe(&reader, bytes, limits, stop)?;
        Ok(Typed {
            fields,
            rows,
            dataset: None,
        })
    })
}

fn install_writer(
    host: Physical,
    alias: &Alias,
    pair: Arc<Directions>,
    limits: Amounts,
) -> Physical {
    let plans = Arc::clone(&pair);
    host.writing(alias.clone(), move |profile, rows, stop| {
        Ok(isotrip_columnar::write_with(
            plans.writer(),
            plans.reader(),
            profile,
            rows,
            limits,
            false,
            stop,
        )?)
    })
    .structural(alias.clone(), move |_, fields, rows, limits, stop| {
        Ok(isotrip_columnar::write_table(
            pair.writer(),
            pair.reader(),
            fields,
            rows,
            limits,
            stop,
        )?)
    })
}

/// Link a receiver's physical operations to its registered definitions and ceilings.
/// Withdrawn directions remain unavailable.
/// # Errors
/// Reject a registration that shadows a document format or an invalid declaration.
pub fn physical(registry: Registry, limits: Amounts) -> Result<Physical, Code> {
    validate(&registry)?;
    Local {
        registry,
        limits,
        tree_limits: limits,
        matrix_limits: limits,
        document_limits: limits,
        part_limits: limits,
        dataset_limits: limits,
        storage: Vec::new(),
    }
    .physical()
}

pub(crate) fn reserved_endpoint(name: &str) -> bool {
    crate::routes::ASSETS.contains(&name)
        || name == crate::routes::VALUE_ENDPOINT
        || crate::convert::Endpoint::reserved(name)
}

pub(crate) fn validate(registry: &Registry) -> Result<(), Code> {
    let endpoints = isotrip_wire::UnitFile::installed().endpoints();
    for (alias, spec) in registry.carriers() {
        if std::iter::once(&alias.name)
            .chain(&alias.alternate)
            .any(|name| endpoints.iter().any(|(token, _)| token == name) || reserved_endpoint(name))
        {
            return Err(Code::Conflict);
        }
        if let isotrip_format::Storage::Dataset(rules) = &spec.storage {
            isotrip_rdf::grammar(rules)?;
        }
        match Directions::compile(registry, spec.clone()) {
            Ok(_) | Err(Code::Capability) => (),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[expect(
    clippy::expect_used,
    reason = "The embedded catalog is immutable and checked by the publication test."
)]
fn installed(limits: Amounts) -> Physical {
    Local::installed(limits)
        .physical()
        .expect("invalid embedded storage definitions")
}

/// Build the installed engine under the receiver's physical ceilings.
/// A binding can further restrict the allowed work.
/// # Panics
/// Panics if the embedded distribution is corrupt.
#[must_use]
pub fn engine(stop: &Cancellation, limits: Amounts) -> Engine<'_> {
    Engine::new(stop).with_physical(installed(limits))
}

/// Build the installed engine with a shared cancellation token for prepared
/// queries. Apply the receiver's physical ceilings and any tighter binding limits.
/// # Panics
/// Panics if the embedded distribution is corrupt.
#[must_use]
pub fn shared_engine(stop: &Arc<Cancellation>, limits: Amounts) -> Engine<'_> {
    Engine::shared(stop).with_physical(installed(limits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{Error, Format, Unit};
    use crate::convert::{Preset, portable_limits};
    use std::sync::Arc;
    /// The independent `PyArrow` file uses uncompressed PLAIN V2 pages with no
    /// dictionary. Rows distinguish a null from empty text and retain list nulls.
    #[test]
    fn parquet_rechecks_the_cached_projection_before_export() -> Result<(), Error> {
        let stop = Cancellation::default();
        let engine = engine(&stop, Amounts::PORTABLE);
        let data = include_bytes!("../tests/list-v2.parquet");
        let origin = engine.endpoint("parquet")?;
        let unit = engine.read(origin.format.clone(), data)?;
        let target = Format::matrix().into();
        let product = engine.export(&unit, &target, Preset::Sidecar)?;
        assert_eq!(
            product.primary,
            b"region,comment\r\nAB,\"a, b\"\r\n\"\",\"\"\r\n\"\",\"y, \"\r\n"
        );
        for (loss, count) in [("null-cell-empty", 1), ("list-cell-joined", 3)] {
            assert_eq!(
                product.ledger.steps()[0]
                    .realized
                    .as_deref()
                    .ok_or("not observed")?
                    .entries()
                    .iter()
                    .filter(|entry| entry.code == loss)
                    .count(),
                count
            );
        }
        let restored = engine.recover(&product, &target)?;
        assert_eq!(
            engine.export(&restored, &origin, Preset::Strict)?.primary,
            data
        );
        let mut assets = unit.assets().to_vec();
        assets[1].source = b"region,comment\r\nAB,forged\r\n".to_vec();
        let forged = Unit::attach(
            Arc::clone(unit.explicit()),
            assets,
            portable_limits().2.unit,
            &stop,
        )?;
        let error = engine
            .export(&forged, &target, Preset::Useful)
            .expect_err("forged cached cells");
        assert!(error.to_string().contains("does not match"));
        Ok(())
    }
}
