// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each document crate mints the identities its `PurRDF` namesake mints.
//! One macro body runs per format, once with each crate, over the same input.

use purrdf_core::ir::RdfDataset;
use purrdf_rdf::{SerializeGraph, serialize_dataset};

/// The candidate ceiling of the overlap proof that these layouts need.
const CANDIDATES: u64 = 1 << 22;

const SOURCE: &str = "https://example.org/source";

/// Every statement of a projection, so equal text means equal node identities.
fn statements(graph: &RdfDataset) -> String {
    let bytes =
        serialize_dataset(graph, "application/n-quads", SerializeGraph::Dataset).expect("N-Quads");
    assert_ne!(bytes, b"");
    String::from_utf8(bytes).expect("UTF-8")
}

/// Profile identity, document identity, projection and recovered bytes.
macro_rules! document {
    ($codec:ident, $decode:ident, $bytes:expr $(, $stop:expr)?) => {{
        let profile = $codec::Profile::standard().unwrap();
        let source = $codec::SourceDocument {
            id: SOURCE,
            bytes: $bytes,
        };
        let document = $codec::analyze(source, &profile $(, $stop)?).unwrap();
        let graph = $codec::project(&document, &profile).unwrap();
        let recovered = $codec::$decode(&graph, document.id(), &profile $(, $stop)?).unwrap();
        assert_eq!(recovered.as_bytes(), $bytes);
        (
            profile.identity().to_hex(),
            document.id().to_owned(),
            statements(&graph),
        )
    }};
}

#[test]
fn json_profile_and_document() {
    let bytes = include_bytes!("../../../examples/ledgers/climate.request.json");
    assert_eq!(
        document!(isotrip_json, decode_document, bytes),
        document!(purrdf_json, decode_document, bytes)
    );
}

#[test]
fn toml_profile_and_document() {
    let bytes = include_bytes!("../../../vectors/dataset/1.0.0.toml");
    assert_eq!(
        document!(isotrip_toml, decode_document, bytes, &Default::default()),
        document!(purrdf_toml, decode_document, bytes)
    );
}

#[test]
fn yaml_profile_and_stream() {
    let bytes = include_bytes!("../../../CITATION.cff");
    assert_eq!(
        document!(isotrip_yaml, decode_stream, bytes, &Default::default()),
        document!(purrdf_yaml, decode_stream, bytes)
    );
}

/// The revision identity covers the profile identity, which has no accessor.
#[test]
fn org_profile_and_document() {
    const NOTEBOOK: &str = "#+title: Example\n* TODO [#A] Find λ  :work:\r\n\
        SCHEDULED: <2028-02-29 Tue>\n:PROPERTIES:\n:ID: abc\n:END:\n\
        - [ ] [[id:abc][up]]\n** DONE Next\n";
    macro_rules! org {
        ($org:ident) => {{
            let limits = $org::Limits {
                bytes: 65536,
                nodes: 4096,
                depth: 512,
            };
            let base = "https://example.org/org#";
            let profile = $org::Profile::new(base, &["TODO", "DONE"], limits).unwrap();
            let document = $org::analyze(SOURCE, NOTEBOOK.as_bytes(), &profile).unwrap();
            let graph = $org::project(&document, &profile).unwrap();
            let recovered = $org::decode_document(&graph, document.id(), &profile).unwrap();
            assert_eq!(recovered, NOTEBOOK);
            (document.id().to_owned(), statements(&graph))
        }};
    }
    assert_eq!(org!(isotrip_org), org!(purrdf_org));
}

/// A multipart message with folded, repeated and encoded parts, and a transfer
/// declaration no decoder admits.
#[test]
fn mime_profile_document_and_attachment() {
    const MESSAGE: &[u8] = b"Subject: one\r\n two\r\nX-Note: a\r\nX-Note: a\r\n\
        Content-Type: multipart/mixed; boundary=x\r\n\r\n\
        --x\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n=41=00=FF\r\n\
        --x\r\nContent-Transfer-Encoding: base64\r\n\r\nYWJj\r\n\
        --x\r\nContent-Transfer-Encoding: X-Unknown\r\n\r\nraw\r\n--x--\r\n";
    macro_rules! mime {
        ($mime:ident) => {{
            let limits = $mime::Limits {
                parts: Some(8),
                source_bytes:None, line_bytes:None, headers:None, depth:None,
            };
            let vocabulary = $mime::Vocabulary::standard().unwrap();
            let profile = $mime::Profile::new("comparison", vocabulary, limits).unwrap();
            let source = $mime::SourceDocument {
                id: SOURCE,
                bytes: MESSAGE,
            };
            let document = $mime::analyze(source, &profile).unwrap();
            let graph = $mime::project(&document, &profile).unwrap();
            let recovered = $mime::decode_document(&graph, document.id(), &profile).unwrap();
            assert_eq!(recovered, MESSAGE);
            let attachments = [1, 2].map(|part| {
                let attachment = document.decoded_attachment(part).unwrap();
                (attachment.bytes, attachment.digest.to_hex())
            });
            assert!(document.decoded_attachment(3).is_err());
            (
                profile.identity().to_hex(),
                document.id().to_owned(),
                statements(&graph),
                attachments,
            )
        }};
    }
    assert_eq!(mime!(isotrip_mime), mime!(purrdf_mime));
}

/// The claims carry every node identity. The concordance row mints a citation.
#[test]
fn markdown_section_unit_structure_and_citation() {
    const GUIDE: &str = "# Guide\n\n1. The first verse.\n\n2. The second verse.\n\n---\n\n\
        ## Concordance\n\n| Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
        | 1-2 | canon/a.md | reef, pan |\n";
    macro_rules! markdown {
        ($markdown:ident, $text:expr) => {{
            let vocabulary = $markdown::Vocabulary::standard().unwrap();
            let profile = $markdown::Profile::new("comparison", 1, vocabulary);
            let source = $markdown::SourceDocument {
                id: SOURCE,
                bytes: $text.as_bytes(),
            };
            let claims: Vec<_> = $markdown::slice_markdown(&source, &profile)
                .unwrap()
                .into_iter()
                .map(|claim| (claim.subject, claim.span, claim.turtle))
                .collect();
            (
                profile.chunking_id().to_hex(),
                profile.contract_id().to_hex(),
                claims,
            )
        }};
    }
    let minted = markdown!(isotrip_markdown, GUIDE);
    for kind in ["section", "unit", "structure", "citation"] {
        let node = format!("{kind}:sha256:");
        assert!(
            minted.2.iter().any(|(_, _, turtle)| turtle.contains(&node)),
            "no {kind} identity in the comparison"
        );
    }
    assert_eq!(minted, markdown!(purrdf_markdown, GUIDE));
    let example = include_str!("../../../examples/climate.md");
    assert_eq!(
        markdown!(isotrip_markdown, example),
        markdown!(purrdf_markdown, example)
    );
}

/// The schema pin and the physical pin of a layout with a presence bitmap.
#[test]
fn layout_schema_and_physical_pins() {
    macro_rules! pins {
        ($model:ident $(, $checks:expr)?) => {{
            use $model::layout::{
                FieldSpec, KindSpec, Layout, LayoutSpec, PhysicalSpec, PlacementSpec, SchemaSpec,
            };
            let place = |field, bit_offset| PlacementSpec {
                field,
                bit_offset,
                stride_bits: 0,
                big_endian: false,
            };
            let field = |id, name: &str, kind| FieldSpec::new(id, name.to_owned(), kind, Some(8));
            let layout = Layout::compile(LayoutSpec {
                schema: SchemaSpec {
                    fields: vec![
                        field(1, "temperature", KindSpec::Signed { bits: 16 }),
                        field(2, "temperature-present", KindSpec::Presence { of: 1 }),
                    ],
                    records: vec![],
                    dictionaries: vec![],
                    tables: vec![],
                },
                physical: PhysicalSpec {
                    size: 17,
                    placements: vec![place(1, 0), place(2, 128)],
                    reserved: vec![],
                },
            } $(, $checks)?)
            .unwrap();
            let pins = layout.pins();
            (pins.schema.to_string(), pins.layout.to_string())
        }};
    }
    let minted = pins!(isotrip_value, CANDIDATES);
    assert_ne!(minted.0, minted.1);
    assert_eq!(minted, pins!(purrdf_model));
}
