// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use isotrip_model::{ComparisonLimits, Limits};
use isotrip_rdf::RdfLimits;
use isotrip_wire::{BodyLimits, FileLimits, FrameLimits, assets::AssetLimits};

/// Shared portable admission policy for native, file and compound conversions.
/// # Panics
/// Panics if the embedded exchange registration is unavailable.
#[expect(
    clippy::expect_used,
    reason = "The publication check requires an exchange reader."
)]
#[must_use]
pub fn portable_limits() -> (Limits, RdfLimits, FileLimits<'static>) {
    let rules = isotrip_rdf::internal(isotrip_format::DatasetUse::Exchange)
        .rules()
        .expect("the installed exchange has a reader");
    let limits = Limits {
        items: 250_000,
        bytes: isotrip_matrix::DOCUMENT_BYTES,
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
        parser_memory: rules
            .parser_memory
            .expect("the exchange grammar has a controlled parser") as usize,
        parser_work: u64::from(rules.work),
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
            graphs: rules.graphs_limit as usize,
            memory: 64 << 20,
        },
        assets: AssetLimits {
            bodies: model,
            assets: limits,
            parts: 10_000,
            cells: 100_000,
            scratch: 32 << 20,
        },
        unit: isotrip_model::UnitOptions {
            tree: Some(isotrip_tree::installed()),
            matrix: Some(isotrip_matrix::installed()),
            ..model.into()
        },
        comparison,
    };
    (limits, rdf, file)
}

/// Archive budgets and required schema pins. The receiver selects asset readers
/// separately from these limits.
#[derive(Debug, Clone, Copy)]
pub struct ArchiveLimits<'a> {
    /// Combined reservation for staging, transport and verification.
    pub workspace: u64,
    /// Wire and decompression ceilings.
    pub frame: FrameLimits,
    /// Comparison allowance for the writer input and reopened product.
    pub comparison: ComparisonLimits,
    /// Dictionary, graph and assertion budgets.
    pub rdf: BodyLimits,
    /// Source, part and cell budgets.
    pub assets: AssetLimits,
    /// Cumulative model allowance.
    pub input: Limits,
    /// Numeric and structural bounds per component.
    pub bounds: isotrip_model::ComponentBounds,
    /// Required schema associations by asset index.
    pub expected: &'a [(usize, &'a str)],
}

impl<'a> From<FileLimits<'a>> for ArchiveLimits<'a> {
    fn from(file: FileLimits<'a>) -> Self {
        Self {
            workspace: file.workspace,
            frame: file.frame,
            comparison: file.comparison,
            rdf: file.rdf,
            assets: file.assets,
            input: file.unit.input,
            bounds: file.unit.bounds,
            expected: file.unit.expected,
        }
    }
}

impl<'a> ArchiveLimits<'a> {
    /// Assemble the wire budgets without granting asset readers.
    /// Install the selected operations on the returned unit options before use.
    #[must_use]
    pub fn wire(self) -> FileLimits<'a> {
        FileLimits {
            workspace: self.workspace,
            frame: self.frame,
            comparison: self.comparison,
            rdf: self.rdf,
            assets: self.assets,
            unit: isotrip_model::UnitOptions {
                input: self.input,
                bounds: self.bounds,
                expected: self.expected,
                profiles: isotrip_format::AssetRule::installed(),
                lines: None,
                tree: None,
                matrix: None,
            },
        }
    }
}
