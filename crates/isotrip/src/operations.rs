// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Receiver-selected presets and bounded inspection.

use super::evidence::{Document, Inspected, Inspection};
use super::{Cancellation, Code, Context, Method, Observations, PriorStore, Result};
use super::{Failure, Open};
use crate::convert::Direction;
use crate::routes::ASSETS;
use purrdf_lex::json::{Object, Value};

/// Each physical direction that a `transcode` request can execute, and
/// whether the request must declare a binding in `roots` and `store`.
fn columnar(stop: &Cancellation, local: &crate::host::Local) -> Result<Vec<Value>> {
    // Every conversion states its report, so none runs without its definition.
    if !available(&local.report())? {
        return Ok(Vec::new());
    }
    let engine = crate::convert::Engine::new(stop).with_physical(local.physical()?);
    let served = engine.table_routes().map_err(|error| {
        let code = error.downcast_ref::<isotrip_format::Code>();
        code.map_or_else(|| Code::Bind.into(), |code| Failure::from(*code))
    })?;
    Ok(served
        .into_iter()
        .map(|route| {
            let direction = match route.direction {
                Direction::Read => "read",
                Direction::Write => "write",
                Direction::Edit => "edit",
            };
            let binding = if route.binding_required {
                "required"
            } else {
                "optional"
            };
            Value::from(
                Object::new()
                    .with("format", route.format.name())
                    .with("direction", direction)
                    .with("binding", binding),
            )
        })
        .collect())
}

/// Whether the receiver has a definition. One that it withdrew or excluded is
/// absent, and any other error refuses the discovery.
fn available<T>(definition: &std::result::Result<T, isotrip_format::Code>) -> Result<bool> {
    match definition {
        Ok(_) => Ok(true),
        Err(isotrip_format::Code::Capability | isotrip_format::Code::Excluded) => Ok(false),
        Err(code) => Err((*code).into()),
    }
}

/// Local budgets for a host command. Supply these independently of the request.
#[derive(Debug, Clone, Copy)]
pub struct CommandLimits<'a> {
    /// Maximum bytes per command and per successful reply.
    pub bytes: usize,
    /// Maximum nesting of the host command, control and evidence.
    pub depth: usize,
    /// Item and byte bounds for a control or evidence document.
    /// The item bound also applies to the containing command.
    pub document: super::Limits,
    /// Local wire operation ceilings and schema pins.
    pub file: crate::convert::ArchiveLimits<'a>,
    /// Native dataset operation ceilings.
    pub rdf: isotrip_rdf::RdfLimits,
    /// Additional limits on the optional interpreted exchange.
    pub exchange: super::DocumentLimits,
}

impl CommandLimits<'static> {
    /// Select the portable host budgets. Adjust the public fields before execution.
    #[must_use]
    pub fn portable() -> Self {
        let (document, rdf, file) = isotrip_convert::portable_limits();
        Self {
            bytes: 64 << 20,
            depth: 64,
            document,
            rdf,
            file: file.into(),
            exchange: super::DocumentLimits::portable(),
        }
    }
}

impl<'a> CommandLimits<'a> {
    pub(crate) fn context(
        &self,
        stop: &'a Cancellation,
        store: &'a PriorStore,
        methods: &'a [Method],
        waivers: &'a [&'a str],
    ) -> Context<'a> {
        let mut exchange = self.exchange;
        exchange.bytes = exchange.bytes.min(self.bytes);
        let mut file = self.file.wire();
        file.unit.tree = Some(isotrip_tree::installed());
        file.unit.matrix = Some(isotrip_matrix::installed());
        Context {
            limits: self.document,
            command_bytes: self.bytes,
            depth: self.depth,
            exchange,
            file,
            lines: crate::host::installed_lines(),
            unit_file: isotrip_wire::UnitFile::installed(),
            datasets: isotrip_rdf::installed(),
            batches: Ok(isotrip_columnar::Matrices::installed()),
            evidence: Ok(super::EvidenceDefinitions::installed()),
            replies: super::ReplyDefinition::installed(),
            rdf: self.rdf,
            store,
            methods,
            waivers,
            stop,
        }
    }
}

impl<'a> Context<'a> {
    /// Select the portable preset with explicit caller permissions and prior store.
    /// Each document is limited to 8 MiB. Adjust the public limits before use.
    #[must_use]
    pub fn portable(
        stop: &'a Cancellation,
        store: &'a PriorStore,
        methods: &'a [Method],
        waivers: &'a [&'a str],
    ) -> Self {
        CommandLimits::portable().context(stop, store, methods, waivers)
    }

    /// Describe the current build, directed formats and receiver budget.
    /// The installed physical directions use the default [`isotrip_format::Amounts`].
    /// The `columnar` member lists each physical direction that a
    /// `transcode` request can execute, and whether the request must declare
    /// a binding in its `roots` and `store` members.
    /// Selections still require complete instance admission.
    ///
    /// # Errors
    /// Returns a binding conflict, an invalid definition, cancellation or a result
    /// exceeding the configured byte budget.
    pub fn discover(&self) -> Result<Vec<u8>> {
        self.discover_with(&crate::host::Local::installed(
            isotrip_format::Amounts::default(),
        ))
    }

    fn advertised_limits(&self) -> Result<Object> {
        let mut native = 0;
        for b in self.datasets {
            if b.plan(Direction::Write).is_ok() {
                native = native.max(b.restrict(self.rdf)?.input);
            }
        }
        Ok(Object::new()
            .with("items", self.limits.items.to_string())
            .with("document", self.limits.bytes.to_string())
            .with("workspace", self.file.workspace.to_string())
            .with("wire", self.file.frame.wire.bytes.to_string())
            .with("raw", self.file.frame.raw_total.to_string())
            .with("terms", self.file.rdf.terms.to_string())
            .with("digits", self.file.unit.bounds.digits.to_string())
            .with("depth", self.file.unit.bounds.depth.to_string())
            .with("comparison", self.file.comparison.credit.to_string())
            .with("native", native.to_string()))
    }

    fn file_routes(&self, add: &mut impl FnMut(&str, &str, &str), rows: bool, values: bool) {
        use isotrip_format::{AssetContent, AssetRule};
        let file = self.unit_file;
        let rules = file.asset_rules();
        let typed = AssetRule::reading(rules, AssetContent::Typed).is_some();
        let values = values && AssetRule::reading(rules, AssetContent::Values).is_some();
        let rows = rows && AssetRule::reading(rules, AssetContent::Rows).is_some();
        for (format, mode) in file.endpoints() {
            if file.require_mode(mode, Direction::Read).is_err() {
                continue;
            }
            add("itp-copy-1", format, format);
            let writes = file.require_mode(mode, Direction::Write).is_ok();
            if writes {
                for (target, other) in file.endpoints() {
                    if file.require_mode(other, Direction::Write).is_ok() {
                        add("itp-repack-1", format, target);
                    }
                }
            }
            for syntax in self
                .datasets
                .iter()
                .filter(|b| b.plan(Direction::Write).is_ok())
            {
                add(syntax.route(), format, &syntax.alias().name);
                if writes {
                    add(syntax.route(), &syntax.alias().name, format);
                }
            }
            if !mode.carries_assets() {
                continue;
            }
            for rule in rules.iter() {
                let Some(&token) = ASSETS.get(usize::from(rule.profile)) else {
                    continue;
                };
                let available = match rule.content {
                    AssetContent::Typed => values || rows,
                    AssetContent::Values => values,
                    AssetContent::Rows => rows,
                    AssetContent::Lines => self.file.unit.lines.is_some() || self.lines.is_ok(),
                    AssetContent::Opaque => true,
                };
                if !available {
                    continue;
                }
                add("itp-extract-1", format, token);
                if writes && rule.content != AssetContent::Typed {
                    add("itp-lift-1", token, format);
                }
            }
            if writes && typed && values {
                add("gpd-values", "gpd-values", format);
                add("gpd-values", format, "gpd-values");
            }
        }
    }

    pub(crate) fn discover_with(&self, local: &crate::host::Local) -> Result<Vec<u8>> {
        self.check_file_endpoints()?;
        let mut routes = Vec::new();
        let mut add =
            |route: &str, from: &str, to: &str| routes.push(Value::array([route, from, to]));
        let tree = self.file.unit.tree;
        let matrix = self.file.unit.matrix;
        let values = tree.is_some_and(|t| t.plan(Direction::Read).is_ok());
        let rows = matrix.is_some_and(|m| m.asset().and_then(|b| b.plan(Direction::Read)).is_ok());
        // Reversible transfers need both the outgoing traversal and its inverse.
        if let Some(matrix) = matrix
            && values
            && tree.is_some_and(|t| t.plan(Direction::Write).is_ok())
        {
            let mapping = &matrix.controls().mapping;
            if matrix.plan(Direction::Write).is_ok() {
                add(&mapping.forward, &mapping.text, &mapping.sequences);
                add(&mapping.reverse, &mapping.sequences, &mapping.text);
            }
            if available(&self.batches)? {
                add(&mapping.columns, &mapping.sequences, &mapping.batches);
                add(&mapping.columns, &mapping.batches, &mapping.sequences);
            }
        }
        let native = self
            .datasets
            .iter()
            .filter(|b| b.plan(Direction::Write).is_ok());
        self.file_routes(&mut add, rows, values);
        for from in native.clone() {
            for to in native.clone().filter(|to| to.route() == from.route()) {
                add(from.route(), &from.alias().name, &to.alias().name);
            }
        }
        // Every route reads a control and states its evidence.
        if !available(&self.evidence)? {
            routes.clear();
        }
        let roles = ["reader", "writer", "converter", "verifier", "predicate-1"];
        let reply = Object::new()
            .with("build", env!("CARGO_PKG_VERSION"))
            .with("revision", "0.3")
            .with("roles", Value::array(roles))
            .with("routes", routes)
            .with("columnar", Value::array(columnar(self.stop, local)?))
            .with("profile", local.receiver(self.exchange).discover())
            .with(
                "methods",
                Value::array(self.methods.iter().map(|m| m.name())),
            )
            .with("waivers", Value::array(self.waivers.iter().copied()))
            .with("dependencies", Value::array(["prior"]))
            .with("ledger", "isotrip-ledger-1")
            .with("limits", self.advertised_limits()?);
        let mut reply = Value::from(reply);
        reply.sort_keys();
        let bytes = self
            .replies
            .write(&Open(&reply), self.limits.bytes, self.depth, self.stop)
            .map_err(|error| Failure::from(&error));
        self.check()?;
        let bytes = bytes?;
        self.hold_document(&bytes, Code::Evidence)?;
        Ok(bytes)
    }

    /// Inspect the complete selected file without delivering any projection.
    /// The control supplies source format, required pins and allowed dependencies.
    ///
    /// # Errors
    /// Rejects non-file input formats, invalid controls and any admission failure.
    pub fn inspect(&self, control: &[u8], bytes: &[u8]) -> Result<Vec<u8>> {
        let request = self.request(control, bytes)?;
        let c = &request.control;
        c.route(self)?;
        if !c.input.is_null() && c.input != request.input {
            return Err(Code::Evidence.into());
        }
        let mut facts = Observations::default();
        let unit = self.open(c, &c.from, bytes, &mut facts)?;
        let assets = unit.assets().iter().map(|a| Inspected {
            bytes: a.source.len().to_string(),
            media: a.media.as_str().into(),
            profile: a.profile.to_string(),
        });
        let reply = Inspection {
            assets: assets.collect(),
            dependencies: facts
                .dependencies
                .iter()
                .map(|d| d.as_str().into())
                .collect(),
            expanded: unit.expanded().rdf_row_count().to_string(),
            explicit: unit.explicit().rdf_row_count().to_string(),
            input: request.input.as_str().into(),
            omitted: Vec::new(),
            status: "complete".into(),
            types: facts.types,
            verified: vec!["unit".into()],
        };
        self.document(Document::Inspection, &reply)
    }
}
