// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Receiver-selected presets and bounded inspection.

use super::{
    Cancellation, Code, ComparisonLimits, Context, FileLimits, Limits, Method, Observations,
    PriorStore, Result,
};
use crate::routes::{ASSETS, FILES, NATIVE};
use isotrip_rdf::RdfLimits;
use isotrip_wire::{BodyLimits, FrameLimits, assets::AssetLimits};
use serde_json::{Value, json};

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
        let limits = Limits {
            items: 250_000,
            bytes: 8 << 20,
        };
        let model = Limits {
            items: 1_000_000,
            bytes: 32 << 20,
        };
        let comparison = ComparisonLimits {
            input: model,
            label_bytes: 32 << 20,
            credit: 50_000_000,
        };
        let rdf = RdfLimits {
            input: limits.bytes,
            output: limits.bytes,
            parser_memory: 64 << 20,
            parser_work: 50_000_000,
            model,
            comparison,
        };
        let file = FileLimits {
            workspace: 1 << 30,
            frame: FrameLimits {
                wire: limits,
                raw_record: 8 << 20,
                raw_total: 16 << 20,
                scratch: 32 << 20,
                directory: 4 << 20,
                window: 8 << 20,
            },
            rdf: BodyLimits {
                fields: model,
                expanded: model,
                terms: 100_000,
                depth: 64,
                vector: 100_000,
                rows: 100_000,
                graphs: 10_000,
                memory: 64 << 20,
            },
            assets: AssetLimits {
                bodies: model,
                assets: limits,
                parts: 10_000,
                cells: 100_000,
                scratch: 32 << 20,
            },
            unit: model.into(),
            comparison,
        };
        Self {
            limits,
            file,
            rdf,
            store,
            methods,
            waivers,
            stop,
        }
    }

    /// Describe the current build, directed formats and receiver budget.
    /// Selections still require complete instance admission.
    ///
    /// # Errors
    /// Returns cancellation or a result exceeding the configured byte budget.
    pub fn discover(&self) -> Result<Vec<u8>> {
        let mut routes = Vec::new();
        let mut add = |route: &str, from: &str, to: &str| routes.push(json!([route, from, to]));
        add("csv-matrix-1", "csv-rect", "json-matrix");
        add("matrix-csv-1", "json-matrix", "csv-rect");
        add("matrix-arrow", "json-matrix", "arrow-matrix-1");
        add("matrix-arrow", "arrow-matrix-1", "json-matrix");
        for format in FILES {
            add("itp-copy-1", format, format);
            for target in FILES {
                add("itp-repack-1", format, target);
            }
            for syntax in NATIVE {
                add("rdf-dataset-1", format, syntax.token());
                add("rdf-dataset-1", syntax.token(), format);
            }
            if format != "itp-c" {
                for token in ASSETS {
                    add("itp-extract-1", format, token);
                    if token != "asset-04" {
                        add("itp-lift-1", token, format);
                    }
                }
                add("gpd-values", "gpd-values", format);
                add("gpd-values", format, "gpd-values");
            }
        }
        for from in NATIVE {
            for to in NATIVE {
                add("rdf-dataset-1", from.token(), to.token());
            }
        }
        self.json(&json!({"build":env!("CARGO_PKG_VERSION"),"revision":"0.3",
            "roles":["reader","writer","converter","verifier","predicate-1"],
            "routes":routes,"profile":isotrip_exchange::discover(),"methods":self.methods,"waivers":self.waivers,
            "dependencies":["prior"],"ledger":"isotrip-ledger-1",
            "limits":{"items":self.limits.items.to_string(),"document":self.limits.bytes.to_string(),
            "workspace":self.file.workspace.to_string(),"wire":self.file.frame.wire.bytes.to_string(),
            "raw":self.file.frame.raw_total.to_string(),"terms":self.file.rdf.terms.to_string(),
            "digits":self.file.unit.bounds.digits.to_string(),"depth":self.file.unit.bounds.depth.to_string(),
            "comparison":self.file.comparison.credit.to_string(),"native":self.rdf.input.to_string()}
        }))
    }

    /// Inspect the complete selected file without delivering any projection.
    /// The control supplies source format, required pins and allowed dependencies.
    ///
    /// # Errors
    /// Rejects non-file input formats, invalid controls and any admission failure.
    pub fn inspect(&self, control: &[u8], bytes: &[u8]) -> Result<Vec<u8>> {
        let request = self.request(control, bytes)?;
        let c = &request.control;
        c.route()?;
        if !c.input.is_null() && c.input != request.input {
            return Err(Code::Evidence.into());
        }
        let mut facts = Observations::default();
        let unit = self.open(c, &c.from, bytes, &mut facts)?;
        let assets:Vec<Value>=unit.assets().iter().map(|a|json!({
            "profile":a.profile.to_string(),"media":a.media,"bytes":a.source.len().to_string()
        })).collect();
        self.json(&json!({"status":"complete","verified":["unit"],"omitted":[],
            "input":request.input,"assets":assets,"dependencies":facts.dependencies,"types":facts.types,
            "explicit":unit.explicit().rdf_row_count().to_string(),
            "expanded":unit.expanded().rdf_row_count().to_string()}))
    }
}
