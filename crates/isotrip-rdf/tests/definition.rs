// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The graph form of stored definitions, against the committed portable bytes.
#![cfg(feature = "definition")]
#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "a test helper stops its test at the first unexpected result, and one table states every refusal"
)]

use std::{collections::BTreeMap, fmt::Write, fs, path::Path, sync::Arc};

use isotrip_format::{
    Amounts, Cancellation, Catalog, ContractSpec, FormatSpec, Kind, LossSpec, MappingSpec,
    ProtocolSpec, Quantity, Storage, TableSpec, canonical, unpack,
};
use isotrip_model::{ComparisonLimits, Limits};
use isotrip_rdf::definition::{Error, Fault, Vocabulary, accept, read};
use isotrip_rdf::{RdfLimits, Source, installed};
use isotrip_value::{
    Compound, Decode, Describe, Description, DescriptionFn, Encode, Event, ModelError, ModelPath,
    RecordMember, Scalar, Shape, ValueWriter, VariantPayload,
};
use purrdf_core::RdfDataset;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// A namespace for these tests alone. No published vocabulary has it.
const NAMESPACE: &str = "https://example.org/definition-test/";
const PREFIXES: &str = "@prefix : <https://example.org/definition-test/> .\n\
                        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";

fn vocabulary() -> Vocabulary<'static> {
    Vocabulary::new(NAMESPACE).expect("test namespace")
}

fn parse(text: &str) -> Arc<RdfDataset> {
    let model = Limits {
        items: 1 << 16,
        bytes: 1 << 20,
    };
    let limits = RdfLimits {
        input: 1 << 20,
        output: 1 << 20,
        parser_memory: 1 << 24,
        parser_work: 1 << 24,
        model,
        comparison: ComparisonLimits {
            input: model,
            label_bytes: 1 << 16,
            credit: 1 << 20,
        },
    };
    let syntax = installed()
        .iter()
        .find(|binding| binding.alias().recognizes("trig"))
        .expect("installed grammar");
    limits
        .adapter(&Cancellation::default())
        .read(Source {
            syntax,
            bytes: text.as_bytes(),
            base: None,
        })
        .unwrap_or_else(|refusal| panic!("{refusal}\n{text}"))
}

/// One encoded value, as the events of its own encoder state it.
#[derive(Debug)]
enum Node {
    Scalar(String),
    Absent,
    Present(Box<Node>),
    List(Vec<Node>),
    Record(Vec<(String, Node)>),
    Variant(String, Vec<(String, Node)>),
}

/// Collects the events of one encoded value.
#[derive(Default)]
struct Tree {
    open: Vec<(Node, Option<String>)>,
    root: Option<Node>,
}

impl Tree {
    fn place(&mut self, node: Node) {
        let Some((parent, name)) = self.open.last_mut() else {
            self.root = Some(node);
            return;
        };
        match parent {
            Node::Present(value) => **value = node,
            Node::List(items) => items.push(node),
            Node::Record(fields) | Node::Variant(_, fields) => {
                fields.push((name.take().unwrap_or_else(|| "payload".into()), node));
            }
            Node::Scalar(_) | Node::Absent => panic!("a member of a scalar"),
        }
    }
}

impl ValueWriter for Tree {
    fn write(&mut self, _: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        match event {
            Event::Scalar(Scalar::None) => self.place(Node::Absent),
            Event::Scalar(Scalar::Bool(value)) => self.place(Node::Scalar(value.to_string())),
            Event::Scalar(Scalar::Signed(value)) => self.place(Node::Scalar(value.to_string())),
            Event::Scalar(Scalar::Unsigned(value)) => self.place(Node::Scalar(value.to_string())),
            Event::Scalar(Scalar::Text(value)) => self.place(Node::Scalar(quoted(&value))),
            Event::Field(name) => {
                self.open.last_mut().expect("open record").1 = Some(name.into_owned());
            }
            Event::Begin { kind, .. } => {
                let node = match kind {
                    Compound::Some => Node::Present(Box::new(Node::Absent)),
                    Compound::Sequence | Compound::Tuple => Node::List(Vec::new()),
                    Compound::Record => Node::Record(Vec::new()),
                    Compound::Variant { name, .. } => Node::Variant(name.into_owned(), Vec::new()),
                    other => panic!("a stored definition holds {other:?}"),
                };
                self.open.push((node, None));
            }
            Event::End => {
                let (node, _) = self.open.pop().expect("open compound");
                self.place(node);
            }
            other => panic!("a stored definition holds {other:?}"),
        }
        Ok(())
    }

    fn finish(&mut self, _: &ModelPath<'_>) -> Result<(), ModelError> {
        Ok(())
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        if character.is_control() || matches!(character, '"' | '\\') {
            write!(out, "\\u{:04X}", u32::from(character)).expect("text");
        } else {
            out.push(character);
        }
    }
    out.push('"');
    out
}

fn fields(shape: Shape) -> Vec<(&'static str, DescriptionFn)> {
    match shape {
        Shape::Record(fields) => fields.iter().map(|f| (f.name, f.value)).collect(),
        Shape::MappedRecord(members) => members
            .iter()
            .map(|member| match member {
                RecordMember::Field { description, .. } => (description.name, description.value),
                other => panic!("a stored definition holds {other:?}"),
            })
            .collect(),
        other => panic!("a stored definition holds {other:?}"),
    }
}

/// Whether the encoder of a record can leave this member out.
fn defaulted(shape: Shape, name: &str) -> bool {
    let Shape::MappedRecord(members) = shape else {
        return false;
    };
    members.iter().any(|member| {
        matches!(member, RecordMember::Field { description, required: false, .. }
            if description.name == name)
    })
}

/// Write the properties of one node, with the property of a field from `name`.
fn properties(
    out: &mut String,
    values: &[(String, Node)],
    declared: &[(&'static str, DescriptionFn)],
    name: impl Fn(&str) -> String,
) {
    for (field, value) in values {
        let (_, describe) = declared
            .iter()
            .find(|(declared, _)| declared == field)
            .expect("declared field");
        let value = match value {
            Node::Absent => continue,
            Node::Present(value) => value.as_ref(),
            value => value,
        };
        write!(out, " ;\n <{}> ", name(field)).expect("text");
        turtle(out, value, describe());
    }
}

/// Write one value in the graph form of its description.
fn turtle(out: &mut String, node: &Node, description: Description) {
    let terms = vocabulary();
    let model = description.name.unwrap_or_default();
    match (node, description.shape) {
        (value, Shape::Option(inner)) => turtle(out, value, inner()),
        (Node::Scalar(text), _) => out.push_str(text),
        (Node::List(items), Shape::Sequence(item))
            if matches!(item().shape, Shape::Unsigned(8)) =>
        {
            out.push('"');
            for item in items {
                let Node::Scalar(octet) = item else {
                    panic!("an octet is a scalar");
                };
                write!(out, "{:02X}", octet.parse::<u8>().expect("octet")).expect("text");
            }
            out.push_str("\"^^xsd:hexBinary");
        }
        (Node::List(items), shape) => {
            out.push('(');
            for (index, item) in items.iter().enumerate() {
                out.push(' ');
                let describe = match shape {
                    Shape::Sequence(item) => item,
                    Shape::Tuple(members) => members[index],
                    other => panic!("a list of {other:?}"),
                };
                turtle(out, item, describe());
            }
            out.push_str(" )");
        }
        (Node::Record(values), Shape::TaggedEnum { variants, .. }) => {
            let payload = variants
                .iter()
                .filter_map(|variant| match variant.payload {
                    VariantPayload::Newtype(payload) => Some(payload()),
                    _ => None,
                })
                .find(|payload| {
                    // The encoder leaves out an optional member at its default.
                    let names = fields(payload.shape);
                    let stated = |name: &str| values.iter().any(|value| value.0 == name);
                    names
                        .iter()
                        .filter(|(name, _)| stated(name) || !defaulted(payload.shape, name))
                        .map(|(name, _)| *name)
                        .eq(values.iter().map(|value| value.0.as_str()))
                })
                .expect("the variant with these members");
            turtle(out, node, payload);
        }
        (Node::Record(values), shape) => {
            write!(out, "[ a <{}>", terms.class(model)).expect("text");
            properties(out, values, &fields(shape), |field| {
                terms.member(model, field)
            });
            out.push_str(" ]");
        }
        (Node::Variant(name, values), Shape::Enum(variants)) => {
            let individual = terms.member(model, name);
            let variant = variants
                .iter()
                .find(|variant| variant.name == name)
                .expect("declared variant");
            let declared = match variant.payload {
                VariantPayload::Unit => {
                    write!(out, "<{individual}>").expect("text");
                    return;
                }
                VariantPayload::Newtype(payload) => vec![("payload", payload)],
                VariantPayload::Record(fields) => {
                    fields.iter().map(|f| (f.name, f.value)).collect()
                }
                other => panic!("a stored definition holds {other:?}"),
            };
            write!(
                out,
                "[ a <{}> ;\n <{}> <{individual}>",
                terms.class(model),
                terms.variant()
            )
            .expect("text");
            properties(out, values, &declared, |field| {
                terms.variant_member(model, name, field)
            });
            out.push_str(" ]");
        }
        (node, shape) => panic!("{node:?} is no {shape:?}"),
    }
}

/// Carry committed bytes through a graph, if they hold a value of type `T`.
fn carried<T>(bytes: &[u8]) -> bool
where
    T: for<'de> Decode<'de> + Encode + Describe,
{
    let Ok(value) = unpack::<T>(bytes, bytes.len()) else {
        return false;
    };
    let mut tree = Tree::default();
    value
        .encode(&ModelPath::root(), &mut tree)
        .expect("model events");
    let mut text = String::from(PREFIXES);
    turtle(&mut text, &tree.root.expect("one value"), T::describe());
    text.push_str(" .\n");
    let data = parse(&text);
    accept::<T>(
        &data,
        vocabulary(),
        bytes,
        &mut Amounts::default(),
        &Cancellation::default(),
    )
    .unwrap_or_else(|refusal| panic!("{refusal}\n{text}"));
    true
}

fn committed(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/definitions");
    fs::read(folder.join(name)).expect("committed definition")
}

/// Every committed definition has a graph that regenerates its exact bytes.
#[test]
fn every_committed_definition_regenerates_its_bytes_from_a_graph() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/definitions");
    let mut count = 0;
    for entry in fs::read_dir(folder).expect("committed definitions") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|extension| extension != "cbor") {
            continue;
        }
        let bytes = fs::read(&path).expect("committed definition");
        let kinds = [
            carried::<FormatSpec>(&bytes),
            carried::<MappingSpec>(&bytes),
            carried::<Catalog>(&bytes),
            carried::<ContractSpec>(&bytes),
            carried::<ProtocolSpec>(&bytes),
            carried::<TableSpec>(&bytes),
            carried::<LossSpec>(&bytes),
        ];
        assert_eq!(
            kinds.iter().filter(|kind| **kind).count(),
            1,
            "{} has one stored type",
            path.display()
        );
        count += 1;
    }
    assert_eq!(count, 113);
}

/// Rows with a scaled column, written by hand from the graph form.
const ROWS: &str = r#"
<urn:example:samples> a :DefinitionFormatSpec ;
    :definitionFormatSpec-language 1 ;
    :definitionFormatSpec-id "urn:example:samples" ;
    :definitionFormatSpec-revision "1" ;
    :definitionFormatSpec-edition "doubled-quote-1" ;
    :definitionFormatSpec-model "https://isotrip.dev/model/ordered-rows/1" ;
    :definitionFormatSpec-parts (
        [ a :DefinitionPart ; :definitionPart-name "primary" ;
          :definitionPart-role :definitionRole-Primary ]
    ) ;
    :definitionFormatSpec-columns (
        [ a :DefinitionColumn ; :definitionColumn-name "instant" ;
          :definitionColumn-nullable false ;
          :definitionColumn-kind :definitionKind-Utc ]
        [ a :DefinitionColumn ; :definitionColumn-name "amount" ;
          :definitionColumn-nullable true ;
          :definitionColumn-kind [ a :DefinitionKind ;
              :definitionVariant :definitionKind-Scaled ;
              :definitionKind-Scaled-scale 3 ;
              :definitionKind-Scaled-low -99999999 ;
              :definitionKind-Scaled-high 99999999 ] ]
    ) ;
    :definitionFormatSpec-storage [ a :DefinitionStorageBinding ;
        :definitionStorageBinding-read ( :definitionAlgorithm-Delimited ) ;
        :definitionStorageBinding-write ( :definitionAlgorithm-Delimited ) ;
        :definitionStorageBinding-literals () ;
        :definitionStorageBinding-array_decimal :definitionWidth-I128 ;
        :definitionStorageBinding-epoch :definitionEpoch-Milliseconds ;
        :definitionStorageBinding-zone :definitionZone-Utc ;
        :definitionStorageBinding-element "element" ;
        :definitionStorageBinding-exclusions ( :definitionFeature-FinalRecord ) ;
        :definitionStorageBinding-types ( :definitionScalar-Text
            :definitionScalar-Decimal :definitionScalar-Milliseconds ) ;
        :definitionStorageBinding-nullable true ;
        :definitionStorageBinding-precision 8 ;
        :definitionStorageBinding-embedded :definitionDisposition-Refuse ;
        :definitionStorageBinding-metadata :definitionDisposition-Refuse ;
        :definitionStorageBinding-dialect [ a :DefinitionDialect ;
            :definitionDialect-delimiter 44 ;
            :definitionDialect-quote 34 ;
            :definitionDialect-crlf false ;
            :definitionDialect-utc_seconds false ;
            :definitionDialect-decimal :definitionDecimalSpelling-Fixed ;
            :definitionDialect-allow_plus false ] ] .
"#;

fn graph(body: &str) -> Arc<RdfDataset> {
    parse(&format!("{PREFIXES}{body}"))
}

/// A preservation request with a list of pairs, written by hand.
const REQUEST: &str = r#"
[] a :DefinitionContractSpec ;
    :definitionContractSpec-language 1 ;
    :definitionContractSpec-read :definitionAlgorithm-ClosedRecord ;
    :definitionContractSpec-fields [ a :DefinitionContractFields ;
        :definitionContractFields-language "language" ;
        :definitionContractFields-stage "stage" ;
        :definitionContractFields-mapping "mapping" ;
        :definitionContractFields-input "sourceDigest" ;
        :definitionContractFields-context "context" ;
        :definitionContractFields-scope "scope" ;
        :definitionContractFields-forward "forward" ;
        :definitionContractFields-recover "recover" ;
        :definitionContractFields-methods "methods" ;
        :definitionContractFields-allow_loss "allowLoss" ;
        :definitionContractFields-exclusions "exclusions" ;
        :definitionContractFields-control "control" ] ;
    :definitionContractSpec-discriminator "isotrip-ledger-1" ;
    :definitionContractSpec-stage "stageContract" ;
    :definitionContractSpec-scope "rows" ;
    :definitionContractSpec-exclusions ( "Physical" "Lexical" ) ;
    :definitionContractSpec-vocabulary (
        ( "intrinsic" :definitionMethod-intrinsic )
        ( "joinByRow" :definitionMethod-residual )
        ( "archival" :definitionMethod-archival )
    ) ;
    :definitionContractSpec-methods ( :definitionMethod-intrinsic
        :definitionMethod-residual :definitionMethod-archival ) ;
    :definitionContractSpec-omit_empty_waivers true ;
    :definitionContractSpec-waivers ( "Layout" ) .
"#;

fn refusal<T: for<'de> Decode<'de> + Describe + std::fmt::Debug>(body: &str) -> (Fault, String) {
    let refused = read::<T>(
        &graph(body),
        vocabulary(),
        &mut Amounts::default(),
        &Cancellation::default(),
    );
    match refused {
        Err(Error::Refused { fault, term, .. }) => (fault, term),
        other => panic!("{other:?}"),
    }
}

/// The hand-written graph shares no code with the writer of these tests. A
/// changed value still states a definition, but not the committed one.
#[test]
fn a_graph_written_by_hand_is_accepted_for_its_committed_bytes_alone() {
    let bytes = committed("samples.cbor");
    let stop = Cancellation::default();
    let data = graph(ROWS);
    let spec: FormatSpec = accept(&data, vocabulary(), &bytes, &mut Amounts::default(), &stop)
        .expect("the committed definition");
    assert_eq!(canonical(&spec).expect("portable form"), bytes);
    let changed = graph(&ROWS.replace("precision 8", "precision 9"));
    assert!(matches!(
        accept::<FormatSpec>(
            &changed,
            vocabulary(),
            &bytes,
            &mut Amounts::default(),
            &stop
        ),
        Err(Error::Regenerated)
    ));
    let request = committed("request.cbor");
    accept::<ContractSpec>(
        &graph(REQUEST),
        vocabulary(),
        &request,
        &mut Amounts::default(),
        &stop,
    )
    .expect("the committed request");
    // The same rows with octets and with the single value of a variant.
    let varied = ROWS
        .replace("literals ()", "literals ( \"00FF\"^^xsd:hexBinary )")
        .replace(
            "kind :definitionKind-Utc",
            "kind [ a :DefinitionKind ; :definitionVariant :definitionKind-Enum ;
                :definitionKind-Enum-payload ( \"low\" \"high\" ) ]",
        );
    let spec: FormatSpec = read(
        &graph(&varied),
        vocabulary(),
        &mut Amounts::default(),
        &stop,
    )
    .expect("a definition with octets and a single value");
    assert_eq!(
        spec.columns[0].kind,
        Kind::Enum(vec!["low".into(), "high".into()])
    );
    assert!(matches!(spec.storage, Storage::Rows(rows) if rows.literals == [[0x00, 0xFF]]));
}

/// Each case changes one place of the valid graph above. The refusal names
/// the rule and the offending term.
#[test]
fn a_graph_outside_the_form_is_refused_at_the_offending_term() {
    let term = |name: &str| format!("<{NAMESPACE}{name}>");
    let precision = term("definitionStorageBinding-precision");
    let part = "[ a :DefinitionPart ; :definitionPart-name \"primary\" ;
          :definitionPart-role :definitionRole-Primary ]";
    let cases: Vec<(&str, &str, Fault, String)> = vec![
        (
            "-precision 8",
            "-precisions 8",
            Fault::UnknownTerm,
            term("definitionStorageBinding-precisions"),
        ),
        (
            "Role-Primary",
            "Role-Principal",
            Fault::UnknownTerm,
            term("definitionRole-Principal"),
        ),
        (
            ":definitionStorageBinding-precision 8 ;",
            "",
            Fault::MissingMember,
            precision.clone(),
        ),
        (
            "-precision 8",
            "-precision 8, 9",
            Fault::RepeatedMember,
            precision,
        ),
        (
            "-precision 8",
            "-precision \"8\"",
            Fault::WrongType,
            "\"8\"".into(),
        ),
        (
            "-precision 8",
            "-precision 08",
            Fault::Literal,
            "\"08\"".into(),
        ),
        (
            "-precision 8",
            "-precision 256",
            Fault::Value,
            "\"256\"".into(),
        ),
        (
            "-precision 8",
            "-precision -8",
            Fault::Value,
            "\"-8\"".into(),
        ),
        (
            "Role-Primary",
            "Width-I128",
            Fault::WrongType,
            term("definitionWidth-I128"),
        ),
        (
            "kind :definitionKind-Utc",
            "kind :definitionKind-Scaled",
            Fault::WrongType,
            term("definitionKind-Scaled"),
        ),
        (
            "a :DefinitionDialect",
            "a :DefinitionPart",
            Fault::WrongType,
            term("DefinitionPart"),
        ),
        // A model that the receiver lacks reads no storage.
        (
            "ordered-rows/1",
            "graph/1",
            Fault::Value,
            "<urn:example:samples>".into(),
        ),
        // The class and the model of the definition name different storage.
        (
            "ordered-rows/1",
            "ordered-lines/1",
            Fault::WrongType,
            term("DefinitionStorageBinding"),
        ),
        (
            "samples> a :DefinitionFormatSpec",
            "samples> a :DefinitionPart",
            Fault::MissingRoot,
            term("DefinitionFormatSpec"),
        ),
        (
            "<urn:example:samples> a",
            "<urn:example:further> a :DefinitionFormatSpec .\n<urn:example:samples> a",
            Fault::FurtherRoot,
            "<urn:example:samples>".into(),
        ),
        (
            "<urn:example:samples> a",
            "<urn:example:note> :note 1 .\n<urn:example:samples> a",
            Fault::Unused,
            format!("<urn:example:note> {}", term("note")),
        ),
        (
            "<urn:example:samples> a",
            "<urn:example:graph> { <urn:example:note> :note 1 }\n<urn:example:samples> a",
            Fault::NamedGraph,
            "<urn:example:graph>".into(),
        ),
        (
            "<urn:example:samples> a",
            "<urn:example:claim> <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies> <<( :a :b :c )>> .\n<urn:example:samples> a",
            Fault::Statement,
            "<urn:example:claim>".into(),
        ),
        // A list cell without a tail, one with a second tail and one node in
        // two places. A list that returns to its own cell follows the table.
        (
            "literals ()",
            "literals _:cell",
            Fault::List,
            "_:cell".into(),
        ),
        (
            "literals ()",
            "literals <urn:example:cell>",
            Fault::List,
            "<urn:example:cell>".into(),
        ),
        (
            part,
            "<urn:example:samples>",
            Fault::Shared,
            "<urn:example:samples>".into(),
        ),
        (
            part,
            "<urn:example:part> <urn:example:part>",
            Fault::Shared,
            "<urn:example:part>".into(),
        ),
    ];
    assert_eq!(
        refusal::<FormatSpec>(&format!("{ROWS}:a :b :c .")).0,
        Fault::Unused
    );
    for (from, to, fault, offending) in cases {
        assert!(ROWS.contains(from), "{from}");
        let mut body = ROWS.replacen(from, to, 1);
        if to.contains("example:part") {
            body.push_str(
                "<urn:example:part> a :DefinitionPart ; :definitionPart-name \"primary\" ;
                 :definitionPart-role :definitionRole-Primary .",
            );
        }
        if to.contains("_:cell") {
            body.push_str(
                "_:cell <http://www.w3.org/1999/02/22-rdf-syntax-ns#first> \"00\"^^xsd:hexBinary .",
            );
        }
        if to.contains("example:cell") {
            body.push_str(
                "<urn:example:cell> <http://www.w3.org/1999/02/22-rdf-syntax-ns#first> \"00\"^^xsd:hexBinary ;
                 <http://www.w3.org/1999/02/22-rdf-syntax-ns#rest> (), <urn:example:tail> .",
            );
        }
        assert_eq!(refusal::<FormatSpec>(&body), (fault, offending), "{to}");
    }
    // A pair with one member and a pair with three.
    let pair = "\"joinByRow\" :definitionMethod-residual";
    assert!(REQUEST.contains(pair));
    for wrong in ["\"joinByRow\"".to_owned(), format!("{pair} true")] {
        let (fault, _) = refusal::<ContractSpec>(&REQUEST.replace(pair, &wrong));
        assert_eq!(fault, Fault::List, "{wrong}");
    }
    let cycle = ROWS.replace("literals ()", "literals _:cell")
        + "_:cell <http://www.w3.org/1999/02/22-rdf-syntax-ns#first> \"00\"^^xsd:hexBinary ;
             <http://www.w3.org/1999/02/22-rdf-syntax-ns#rest> _:cell .";
    assert_eq!(refusal::<FormatSpec>(&cycle).0, Fault::Shared);
    assert!(matches!(
        Vocabulary::new("definition#"),
        Err(Error::Refused {
            fault: Fault::Namespace,
            ..
        })
    ));
}

/// Each charged quantity stops the read by its own name, and so does the caller.
#[test]
fn an_exhausted_account_and_a_cancellation_stop_the_read() {
    let data = graph(ROWS);
    let stop = Cancellation::default();
    for (quantity, ceiling) in [
        (Quantity::Quads, 50),
        (Quantity::Values, 20),
        (Quantity::Text, 100),
        (Quantity::Scratch, 1000),
        (Quantity::Depth, 2),
        (Quantity::Digits, 7),
    ] {
        let mut left = Amounts::default();
        left.set(quantity, ceiling);
        assert!(matches!(
            read::<FormatSpec>(&data, vocabulary(), &mut left, &stop),
            Err(Error::Limit(exhausted)) if exhausted == quantity
        ));
    }
    stop.cancel();
    assert!(matches!(
        read::<FormatSpec>(&data, vocabulary(), &mut Amounts::default(), &stop),
        Err(Error::Cancelled)
    ));
}

/// The dataset builds an index of four bytes for each triple when a lookup
/// needs one, and panics if the host refuses the storage. The read
/// needs none: without scratch it stops before the first value, and with
/// enough for one value and one node it stops at the first triple of the root.
#[test]
fn an_exhausted_scratch_account_stops_the_read_before_any_index() {
    const TRIPLES: usize = 2048;
    let mut body = format!("{ROWS}<urn:example:note> :note 0");
    for number in 1..TRIPLES {
        write!(body, ", {number}").expect("text");
    }
    body.push_str(" .");
    for scratch in [0, 160] {
        // An index stays with its dataset, so each read has its own.
        let data = graph(&body);
        let mut left = Amounts::default();
        left.set(Quantity::Scratch, scratch);
        let stop = Cancellation::default();
        let window = CurrentThreadWindow::open();
        let refused = read::<FormatSpec>(&data, vocabulary(), &mut left, &stop);
        let used = window.close();
        assert!(matches!(refused, Err(Error::Limit(Quantity::Scratch))));
        assert!(used.requested_bytes < TRIPLES as u64, "{scratch}: {used:?}");
    }
}

/// The type of a member: its name, or its shape down to the named types.
fn spelled(describe: DescriptionFn) -> String {
    let Description { name, shape } = describe();
    match (name, shape) {
        (Some(name), _) => name.into(),
        (None, Shape::Option(child)) => format!("optional {}", spelled(child)),
        (None, Shape::Sequence(child)) => format!("[{}]", spelled(child)),
        (None, Shape::Tuple(children)) => {
            let members: Vec<_> = children.iter().map(|child| spelled(*child)).collect();
            format!("({})", members.join(", "))
        }
        (None, shape) => format!("{shape:?}"),
    }
}

/// The members of each named type, each with its own type.
type Types = BTreeMap<&'static str, Vec<(&'static str, String)>>;

/// Record the members of each named type below `describe`. The names and types
/// of the members are the identity of a type here: one name with two member
/// lists names two types.
fn name_types(describe: DescriptionFn, seen: &mut Types) {
    let Description { name, shape } = describe();
    let typed = |fields: Vec<(&'static str, DescriptionFn)>| {
        let members = fields.iter().map(|(name, value)| (*name, spelled(*value)));
        (
            members.collect::<Vec<_>>(),
            fields.iter().map(|field| field.1).collect(),
        )
    };
    let (members, children): (Vec<_>, Vec<DescriptionFn>) = match shape {
        Shape::Option(child) | Shape::Sequence(child) => (Vec::new(), vec![child]),
        Shape::Tuple(children) => (Vec::new(), children.to_vec()),
        Shape::Record(_) | Shape::MappedRecord(_) => typed(fields(shape)),
        Shape::Enum(variants) | Shape::TaggedEnum { variants, .. } => {
            let mut all = (Vec::new(), Vec::new());
            for variant in variants {
                let (members, children) = typed(match variant.payload {
                    VariantPayload::Unit => Vec::new(),
                    VariantPayload::Newtype(payload) => vec![("payload", payload)],
                    VariantPayload::Record(fields) => {
                        fields.iter().map(|f| (f.name, f.value)).collect()
                    }
                    other => panic!("a stored definition holds {other:?}"),
                });
                all.0.push((variant.name, format!("{members:?}")));
                all.1.extend(children);
            }
            all
        }
        _ => (Vec::new(), Vec::new()),
    };
    if let Some(name) = name {
        if let Some(known) = seen.get(name) {
            assert_eq!(*known, members, "{name} names one type");
            return;
        }
        seen.insert(name, members);
    }
    for child in children {
        name_types(child, seen);
    }
}

/// The description of one root type, and whether bytes hold a value of it.
type Root = (DescriptionFn, fn(&[u8]) -> bool);

/// Whether committed bytes hold a value of type `T`.
fn holds<T: for<'de> Decode<'de> + Encode>(bytes: &[u8]) -> bool {
    unpack::<T>(bytes, bytes.len()).is_ok()
}

/// The class of a type comes from its name alone, so every stored type that
/// one vocabulary covers needs a name of its own.
///
/// No code names the root types: the publisher writes each file from a value
/// of any encodable type, and a file does not state its type. The table below
/// therefore lists them. Each committed file must decode as exactly one of
/// them, so a file of a missing root type fails this test. A listed type that
/// no file holds and no other listed type contains reaches a name that the
/// files do not, which fails it too. The test does not find a listed type
/// without a file that another listed type contains.
#[test]
fn every_stored_type_has_a_name_of_its_own() {
    let stored: [Root; 7] = [
        (FormatSpec::describe, holds::<FormatSpec>),
        (MappingSpec::describe, holds::<MappingSpec>),
        (Catalog::describe, holds::<Catalog>),
        (ContractSpec::describe, holds::<ContractSpec>),
        (ProtocolSpec::describe, holds::<ProtocolSpec>),
        (TableSpec::describe, holds::<TableSpec>),
        (LossSpec::describe, holds::<LossSpec>),
    ];
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/definitions");
    let mut published = BTreeMap::new();
    for entry in fs::read_dir(folder).expect("committed definitions") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|extension| extension != "cbor") {
            continue;
        }
        let bytes = fs::read(&path).expect("committed definition");
        let roots: Vec<_> = stored.iter().filter(|(_, holds)| holds(&bytes)).collect();
        let [(root, _)] = roots[..] else {
            panic!("{} has {} stored types", path.display(), roots.len());
        };
        name_types(*root, &mut published);
    }
    let mut seen = BTreeMap::new();
    for (root, _) in stored {
        name_types(root, &mut seen);
    }
    assert_eq!(seen, published, "the types that the committed files reach");
    assert_eq!(seen.len(), 99, "the types of the vocabulary");
    assert!(seen.keys().all(|name| !name.contains('-')));
}
