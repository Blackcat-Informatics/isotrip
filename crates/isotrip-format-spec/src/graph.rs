// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Build the publication graph with `PurRDF`. Read the exact literal columns back
//! from the frozen dataset in declaration order for the portable view.
use super::{Page, Result, Row, encode};
use purrdf_core::{RdfDatasetBuilder, RdfLiteral, RdfTerm};
use purrdf_rdf::{SerializeGraph, serialize_dataset};

const BASE: &str = "https://isotrip.dev/specification/";
const COLUMNS: [&str; 10] = [
    "id",
    "kind",
    "label",
    "text",
    "source",
    "start",
    "end",
    "parent",
    "authority",
    "links",
];

pub(super) fn compile(header: &Row, page: &Page) -> Result<(Vec<Row>, Vec<u8>)> {
    let mut builder = RdfDatasetBuilder::new();
    let base = format!("{}?revision={}", header[0], header[6]);
    let iri = |id: &str| format!("{base}#{}", encode(id.as_bytes()));
    let mut terms = Vec::new();
    for (i, n) in page.nodes.iter().enumerate() {
        let s = builder.intern_iri(&iri(&n.id))?;
        let mut values = Vec::new();
        for (name, value) in COLUMNS.into_iter().zip(n.row(&page.role)) {
            let p = builder.intern_iri(&format!("{BASE}{name}"))?;
            let o = builder.intern_literal(RdfLiteral::simple(value))?;
            builder.push_quad(s, p, o, None)?;
            values.push(o);
        }
        terms.push(values);
        let p = builder.intern_iri(&format!("{BASE}ordinal"))?;
        let o = builder.intern_literal(RdfLiteral::simple(i.to_string()))?;
        builder.push_quad(s, p, o, None)?;
        for (rel, id) in &n.edges {
            let p = if rel == "cites" {
                builder.intern_iri("https://blackcatinformatics.ca/gmeow/cites")?
            } else {
                builder.intern_iri(&format!("{BASE}{rel}"))?
            };
            let o = builder.intern_iri(&iri(id))?;
            builder.push_quad(s, p, o, None)?;
        }
        if !n.parent.is_empty() {
            let p = builder.intern_iri(&format!("{BASE}within"))?;
            let o = builder.intern_iri(&iri(&n.parent))?;
            builder.push_quad(s, p, o, None)?;
        }
    }
    let data = builder.freeze()?;
    let mut rows = Vec::new();
    for values in terms {
        let mut row = Row::default();
        for (item, id) in row.iter_mut().zip(values) {
            let RdfTerm::Literal(literal) = data.to_owned_term(id) else {
                return Err("nonliteral column".into());
            };
            *item = literal.lexical_form;
        }
        rows.push(row);
    }
    let bytes = serialize_dataset(data.as_ref(), &header[7], SerializeGraph::Dataset)?;
    Ok((rows, bytes))
}
