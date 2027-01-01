// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{
    Algorithm, Alias, Amounts, Cancellation, Code, Column, Direction, Directions, Disposition,
    Expression, FormatSpec, MappingSpec, MemberSequence, Part, Pin, Quantity, Registry, Storage,
    artifact, canonical, definition, unpack,
};
use isotrip_value::Model;
use thin_rust_sha2::Sha256;

fn shipped(name: &str) -> FormatSpec {
    definition(&Alias::lookup(name).expect("shipped carrier")).expect("shipped definition")
}

fn octets_registry() -> Registry {
    Registry::new([Algorithm::WholeExtent, Algorithm::Members, Algorithm::Lines])
}

/// A definition of a model that no edition of the language states, in the
/// stored form that such a definition would have: the same members, and a
/// member list of `storage` that nothing here knows.
#[derive(Model)]
struct Foreign {
    language: u8,
    id: String,
    revision: String,
    edition: String,
    model: String,
    parts: Vec<Part>,
    columns: Vec<Column>,
    storage: Vec<String>,
}

/// A receiver that lacks a model refuses its definition as a missing
/// capability, from the stored form and from memory, and not as a malformed
/// definition. A known model with another model's members is malformed.
#[test]
fn a_definition_of_a_model_the_receiver_lacks_is_a_missing_capability() {
    let lines = shipped("lines");
    let foreign = Foreign {
        language: 1,
        id: "urn:example:graph".into(),
        revision: "1".into(),
        edition: "graph-1".into(),
        model: "https://example.org/model/graph/1".into(),
        parts: lines.parts.clone(),
        columns: Vec::new(),
        storage: vec!["triples".into()],
    };
    let (pin, bytes) = artifact(&foreign.id, &foreign.revision, &foreign).expect("artifact");
    let stop = Cancellation::default();
    let store = [(pin.clone(), bytes.clone())].into();
    let opened = octets_registry().open(&pin, &store, Direction::Read, Amounts::PORTABLE, &stop);
    assert_eq!(opened.map(drop), Err(Code::Capability));
    assert_eq!(
        unpack::<FormatSpec>(&bytes, bytes.len()).map(drop),
        Err(Code::Capability)
    );
    // From memory, whichever variant of the storage the definition holds.
    for storage in [shipped("parquet").storage, lines.storage.clone()] {
        let mut spec = lines.clone();
        spec.model = foreign.model.clone();
        spec.storage = storage;
        let registry = Registry::default();
        assert_eq!(
            registry.compile(spec.clone(), Direction::Read).map(drop),
            Err(Code::Capability)
        );
        assert_eq!(
            Directions::compile(&registry, spec).map(drop),
            Err(Code::Capability)
        );
    }
    // A known model whose storage is another model's is malformed.
    let mut disagreeing = lines;
    disagreeing.model = crate::ROWS.into();
    assert_eq!(
        octets_registry()
            .compile(disagreeing, Direction::Read)
            .map(drop),
        Err(Code::Schema)
    );
}

/// The operands of each model are checked when the plan is compiled, and the
/// operands of a member sequence belong exactly where the chain holds it. A
/// chain of the lines model holds the framing alone.
#[test]
fn operands_out_of_range_and_stray_member_operands_are_refused_at_compilation() {
    let registry = octets_registry();
    let compress = |edit: &dyn Fn(&mut Option<MemberSequence>, &mut Vec<Algorithm>)| {
        let mut spec = shipped("gzip");
        if let Storage::Octets(binding) = &mut spec.storage {
            edit(&mut binding.members, &mut binding.read);
        }
        registry.compile(spec, Direction::Read).map(drop)
    };
    assert_eq!(compress(&|_, _| ()), Ok(()));
    assert_eq!(
        compress(&|members, _| members.as_mut().expect("operands").level = 10),
        Err(Code::Schema)
    );
    // No operation reads the values of an optional header field.
    assert_eq!(
        compress(&|members, _| members.as_mut().expect("operands").metadata = Disposition::Read),
        Err(Code::Capability)
    );
    // Operands without the operation, and the operation without operands.
    assert_eq!(
        compress(&|_, read| *read = vec![Algorithm::WholeExtent]),
        Err(Code::Schema)
    );
    assert_eq!(compress(&|members, _| *members = None), Err(Code::Schema));
    let mut spec = shipped("lines");
    if let Storage::Lines(binding) = &mut spec.storage {
        binding.framing.separator = 0xe9;
    }
    assert_eq!(
        registry.compile(spec, Direction::Read).map(drop),
        Err(Code::Schema)
    );
    // The receiver lacks every composition of the lines model but the framing
    // alone, and only the compiled direction is held to it.
    let mut spec = shipped("lines");
    if let Storage::Lines(binding) = &mut spec.storage {
        binding.read = vec![Algorithm::WholeExtent, Algorithm::Lines];
    }
    assert_eq!(
        registry.compile(spec.clone(), Direction::Read).map(drop),
        Err(Code::Capability)
    );
    assert_eq!(registry.compile(spec, Direction::Write).map(drop), Ok(()));
}

/// A chain of rows holds no operation of octets, though the joined registry
/// has it. The receiver runs no such composition, and the envelope operations
/// stay paired with their literals.
#[test]
fn a_chain_of_rows_refuses_an_operation_of_octets() {
    let spec = shipped("parquet");
    let binding = spec.storage.rows().expect("a definition of rows");
    let registry = Registry::new(
        binding
            .read
            .iter()
            .chain(&binding.write)
            .copied()
            .chain(binding.types.iter().map(|scalar| scalar.operation()))
            .chain([
                Algorithm::FlatSchema,
                Algorithm::WholeExtent,
                Algorithm::Members,
            ]),
    );
    assert!(registry.compile(spec.clone(), Direction::Read).is_ok());
    for operation in [Algorithm::Members, Algorithm::WholeExtent] {
        for direction in [Direction::Read, Direction::Write] {
            let mut layered = spec.clone();
            if let Storage::Rows(binding) = &mut layered.storage {
                binding.read.insert(0, operation);
                binding.write.insert(0, operation);
            }
            assert_eq!(
                registry.compile(layered, direction).map(drop),
                Err(Code::Capability),
                "{operation:?} {direction:?}"
            );
        }
    }
}

/// A reader of octets undoes each step of its writer, so the two chains of a
/// definition agree in number and order before a writer is published.
#[test]
fn chains_of_octets_that_differ_in_their_steps_publish_no_writer() {
    let registry = octets_registry();
    let pair = |read: usize, write: usize| {
        let mut spec = shipped("gzip");
        if let Storage::Octets(binding) = &mut spec.storage {
            binding.read = vec![Algorithm::Members; read];
            binding.write = vec![Algorithm::Members; write];
        }
        Directions::compile(&registry, spec).map(drop)
    };
    assert_eq!(pair(1, 1), Ok(()));
    assert_eq!(pair(2, 2), Ok(()));
    assert_eq!(pair(2, 1), Err(Code::Conflict));
    assert_eq!(pair(1, 2), Err(Code::Conflict));
}

/// A registry joins the operations of the packages that hold them, and two
/// packages cannot claim the same operation.
#[test]
fn joined_registries_refuse_an_operation_that_two_packages_claim() {
    let joined = Registry::new([Algorithm::WholeExtent])
        .join(Registry::new([Algorithm::Lines]))
        .expect("disjoint registries");
    for name in ["bytes", "lines"] {
        let spec = shipped(name);
        assert!(joined.compile(spec, Direction::Read).is_ok(), "{name}");
    }
    let claimed = Registry::new([Algorithm::Lines]).join(Registry::new([Algorithm::Lines]));
    assert_eq!(claimed.map(drop), Err(Code::Conflict));
}

/// Select a published table unit and give its stored form. A definition whose
/// writer only its own catalog registers resolves nowhere else.
fn table_unit(pin: &Pin, bytes: &[u8]) -> Result<Vec<u8>, Code> {
    let mut registry = Registry::default();
    let files = crate::Store::from([(pin.clone(), bytes.to_vec())]);
    registry.select_table(
        pin,
        &files,
        &mut Amounts::PORTABLE.clone(),
        &Cancellation::default(),
    )?;
    let spec: crate::TableSpec = unpack(bytes, bytes.len())?;
    let foreign = spec.assets.iter().any(
        |asset| matches!(asset, crate::TableAsset::Records { writer, .. } if writer == "tabbed"),
    );
    if foreign {
        assert_eq!(
            registry.table().expect_err("unregistered writer"),
            Code::Bind
        );
    } else {
        assert_eq!(registry.table()?.unit.explicit_pin(), Some(pin));
    }
    canonical(&spec)
}

/// Select published losses and give their stored form.
fn stated_losses(pin: &Pin, bytes: &[u8]) -> Result<Vec<u8>, Code> {
    let mut registry = Registry::default();
    let files = crate::Store::from([(pin.clone(), bytes.to_vec())]);
    let mut left = Amounts::PORTABLE;
    registry.select_losses(pin, &files, &mut left, &Cancellation::default())?;
    let plan = registry.losses();
    assert_eq!(plan.explicit_pin(), Some(pin));
    canonical(plan.rules())
}

/// Every published definition and mapping decodes, writes the bytes that it was
/// read from and matches its pin. The files are fixtures that the publisher
/// wrote, so the stored form of a definition must not change them.
#[test]
fn every_published_definition_decodes_reencodes_and_matches_its_pin() {
    use isotrip_value::{Describe, EnumTag, Shape};

    // The model selects the stored payload. A consumer of the description
    // must not look for an extra variant wrapper around that record.
    let Shape::Record(fields) = FormatSpec::describe().shape else {
        panic!("expected a definition record");
    };
    let storage = fields
        .iter()
        .find(|field| field.name == "storage")
        .expect("storage field");
    let Shape::TaggedEnum {
        tag: EnumTag::Untagged,
        variants,
        ..
    } = (storage.value)().shape
    else {
        panic!("expected untagged storage alternatives");
    };
    for name in ["Image", "Unit"] {
        assert!(
            variants.iter().any(|variant| variant.name == name),
            "{name}"
        );
    }
    let folder =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/definitions");
    let mut checked = 0;
    for entry in std::fs::read_dir(&folder).expect("the published definitions") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_none_or(|extension| extension != "cbor") {
            continue;
        }
        let bytes = std::fs::read(&path).expect("a definition");
        let held = std::fs::read(path.with_extension("pin")).expect("its pin");
        let pin: Pin = unpack(&held, held.len()).expect("a canonical pin");
        assert_eq!(pin.digest, Sha256::digest(&bytes), "{path:?}");
        let name = path.file_name().expect("a file name");
        let written = if pin.id.starts_with("urn:example:mapping:") {
            let spec: MappingSpec = unpack(&bytes, bytes.len()).expect("a mapping");
            canonical(&spec)
        } else if pin.id == "urn:example:layouts" || pin.id.ends_with("-catalog") {
            let catalog: crate::Catalog = unpack(&bytes, bytes.len()).expect("a catalog");
            canonical(&catalog)
        } else if pin.id == "urn:example:table-unit" {
            table_unit(&pin, &bytes)
        } else if pin.id == "urn:example:losses" {
            stated_losses(&pin, &bytes)
        } else if matches!(
            pin.id.as_str(),
            "urn:example:preservation-request" | "urn:example:exchange-protocol"
        ) {
            let mut registry = Registry::new([Algorithm::ClosedRecord, Algorithm::WriteRecord]);
            let mut budget = Amounts::PORTABLE;
            let files = crate::Store::from([(pin.clone(), bytes.clone())]);
            let stop = Cancellation::default();
            if pin.id == "urn:example:exchange-protocol" {
                registry
                    .select_protocol(&pin, &files, &mut budget, &stop)
                    .expect("protocol declaration");
                canonical(
                    &registry
                        .exchange_protocol()
                        .expect("selected protocol")
                        .rules,
                )
            } else {
                registry
                    .select_contract(&pin, &files, &mut budget, &stop)
                    .expect("contract declaration");
                canonical(&registry.row_contract().expect("selected contract").rules)
            }
        } else {
            let spec: FormatSpec = unpack(&bytes, bytes.len()).expect("a definition");
            canonical(&spec)
        };
        assert_eq!(written.expect("a stored form"), bytes, "{name:?}");
        checked += 1;
    }
    assert!(checked > 0, "no definition was found in {folder:?}");
}

/// A target that differs in a property which every definition compares would
/// give a cell another meaning. The other properties narrow admission.
#[test]
fn a_table_definition_compares_the_columns_it_names() {
    use crate::{ColumnProperty, TableAsset, TableSpec};
    let column = |scale, high, nullable| crate::Column {
        name: "v".into(),
        nullable,
        kind: crate::Kind::Scaled {
            scale,
            low: 0,
            high,
        },
    };
    let source = [column(1, 9, false)];
    let mut rules = Registry::default()
        .table()
        .expect("the installed table definition")
        .unit
        .rules()
        .clone();
    assert_eq!(rules.mismatch(&source, &[column(1, 5, true)]), None);
    assert!(rules.mismatch(&source, &[column(2, 9, false)]).is_some());
    assert!(rules.mismatch(&source, &[]).is_some());
    rules.exact.insert(ColumnProperty::Interval);
    assert!(rules.mismatch(&source, &[column(1, 5, false)]).is_some());

    let select = |rules: &TableSpec| {
        let (pin, bytes) = crate::artifact("urn:example:t", "1", rules)?;
        let mut left = Amounts::PORTABLE;
        let mut registry = Registry::default();
        registry.select_table(
            &pin,
            &crate::Store::from([(pin.clone(), bytes)]),
            &mut left,
            &Cancellation::default(),
        )?;
        registry.table().map(drop)
    };
    assert_eq!(select(&rules), Ok(()));
    let mut silent = rules.clone();
    silent.exact.remove(&ColumnProperty::Scale);
    assert_eq!(select(&silent), Err(Code::Schema));
    // A list that is read needs a separator, and no null can hold it.
    for (separator, null) in [("", ""), ("|", "a|b")] {
        let mut ambiguous = rules.clone();
        ambiguous.text = Some(crate::CellText {
            null: String::new(),
            list: crate::ListText {
                separator: separator.into(),
                null: null.into(),
                read: true,
            },
        });
        assert_eq!(select(&ambiguous), Err(Code::Schema));
    }
    let mut double = rules.clone();
    double.assets.push(TableAsset::Source { profile: 0 });
    assert_eq!(select(&double), Err(Code::Schema));
    rules.assets.pop();
    rules.assets.push(TableAsset::Records {
        profile: 0,
        writer: "gzip".into(),
    });
    assert_eq!(select(&rules), Err(Code::Capability));
}

/// INVARIANT: a text that reads as a list spells back to itself, and the text
/// that a definition adds to the values stays within the given extent.
#[test]
fn a_stated_text_divides_a_list_and_joins_it_again() {
    use crate::Cell;
    let text = crate::CellText {
        null: "NA".into(),
        list: crate::ListText {
            separator: "||".into(),
            null: "-".into(),
            read: true,
        },
    };
    let some = |item: &str| Some(item.to_owned());
    for (value, items, added) in [
        ("", vec![], 0),
        ("-", vec![None], 1),
        ("a||-||||b|", vec![some("a"), None, some(""), some("b|")], 7),
    ] {
        assert_eq!(text.list.elements(value), items);
        let cell = Cell::List(items);
        let mut left = added;
        assert_eq!(text.spell(&cell, &mut left), Ok(Some(value.to_owned())));
        assert_eq!(left, 0);
        if let Some(mut short) = added.checked_sub(1) {
            assert_eq!(text.spell(&cell, &mut short), Err(Code::Limit));
        }
    }
    assert_eq!(text.spell(&Cell::Null, &mut 2), Ok(Some("NA".into())));
    assert_eq!(text.spell(&Cell::Text("a".into()), &mut 0), Ok(None));
}

/// A single envelope must admit its own writer and cannot exclude itself.
#[test]
fn unit_envelopes_cannot_conflict_with_their_reader() {
    let registry = Registry::new([Algorithm::ChainedRecords, Algorithm::SinglePayload]);
    let mut spec = shipped("itp");
    let Storage::Unit(binding) = &mut spec.storage else {
        panic!("the storage of a unit");
    };
    binding.read = vec![Algorithm::ChainedRecords];
    binding.write = vec![Algorithm::SinglePayload];
    assert_eq!(
        Directions::compile(&registry, spec.clone()).map(drop),
        Err(Code::Conflict)
    );
    let Storage::Unit(binding) = &mut spec.storage else {
        panic!("the storage of a unit");
    };
    binding.write = binding.read.clone();
    binding.exclusions.insert(crate::Feature::RecordChain);
    assert_eq!(
        Directions::compile(&registry, spec).map(drop),
        Err(Code::Schema)
    );
}

/// A unit definition states each profile once, gives well-formed media types
/// and refuses no mark in a source that nothing reads.
#[test]
fn a_unit_definition_with_ambiguous_asset_rules_is_refused() {
    let spec = shipped("itp");
    let crate::Storage::Unit(installed) = &spec.storage else {
        panic!("the storage of a unit");
    };
    assert_eq!(installed.check(), Ok(()));
    let changes: [fn(&mut Vec<crate::AssetRule>); 5] = [
        |rules| rules[1].profile = rules[0].profile,
        |rules| rules[0].mark = false,
        |rules| rules[1].media = Some(Vec::new()),
        |rules| rules[1].media = Some(vec!["Text/csv".into()]),
        |rules| rules[1].media = Some(vec!["text/csv".into(); 2]),
    ];
    for change in changes {
        let mut binding = installed.clone();
        change(&mut binding.assets);
        assert_eq!(binding.check(), Err(Code::Schema));
    }
}

#[test]
fn the_specification_states_the_portable_preset() {
    let text = include_str!("../../../spec/formats/README.md");
    let (_, section) = text
        .split_once("\n### Portable preset\n")
        .expect("the section of the preset");
    let stated: Vec<(&str, usize)> = section
        .lines()
        .skip_while(|line| !line.starts_with("| `"))
        .map_while(|line| {
            let (name, rest) = line.strip_prefix("| `")?.split_once("` | ")?;
            let ceiling = rest.strip_suffix(" |")?;
            Some((name, ceiling.parse().expect("a decimal ceiling")))
        })
        .collect();
    let held: Vec<(String, usize)> = Quantity::ALL
        .into_iter()
        .map(|key| (format!("{key:?}"), Amounts::PORTABLE[key]))
        .collect();
    assert_eq!(
        stated,
        held.iter()
            .map(|(name, ceiling)| (name.as_str(), *ceiling))
            .collect::<Vec<_>>()
    );
}

/// INVARIANT: a stored type expression has one text and one kind, and its
/// numbers obey the digit ceiling of the receiver before they are computed.
#[test]
fn a_stored_expression_is_canonical_and_obeys_the_digit_ceiling() {
    let read = |text: &str, digits: usize| {
        let bytes = canonical(&text.to_owned()).expect("text");
        let mut left = Amounts::PORTABLE;
        left.set(Quantity::Digits, digits);
        super::portable::unpack_with::<Expression>(&bytes, &mut left, &Cancellation::default())
    };
    let wide = format!(r#"["range","0","{}"]"#, "9".repeat(100));
    assert_eq!(read(&wide, 100).expect("at the ceiling").text(), wide);
    assert_eq!(read(&wide, 99), Err(Code::Limit));
    let inner = format!(r#"["sequence",["scaled","2","-{}","0"]]"#, "9".repeat(100));
    assert!(read(&inner, 100).is_ok());
    assert_eq!(read(&inner, 99), Err(Code::Limit));
    // The digits of a label are no number.
    let label = format!(r#"["sequence",["enum","{}"]]"#, "9".repeat(100));
    assert!(read(&label, 64).is_ok());
    // Another spelling meets the ceiling before its number is computed.
    let spaced = format!(r#" [ "range","0","{}"]"#, "9".repeat(100));
    assert_eq!(read(&spaced, 99), Err(Code::Limit));
    assert_eq!(read(&spaced, 100), Err(Code::Evidence));
    for refused in [
        r#"["range", "0","1"]"#,
        r#"["nullable",["integer"]]"#,
        r#"["text"]"#,
        r#"["scaled","2","0","1"]"#,
        "integer",
    ] {
        assert_eq!(read(refused, 64), Err(Code::Evidence), "{refused}");
    }
}

/// REGRESSION: the digit ceiling judges type expressions. A document also holds
/// the text of source cells, and one that looks like a type is still text.
#[test]
fn a_text_that_looks_like_a_type_is_no_number() {
    let text = format!(r#"["range","{}"]"#, "9".repeat(65));
    let bytes = canonical(&text).expect("text");
    let mut left = Amounts::PORTABLE;
    let read = super::portable::unpack_with::<String>(&bytes, &mut left, &Cancellation::default());
    assert_eq!(read, Ok(text));
}
