// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Publish portable definitions for the public command into a new directory.
//! Each artifact comes with its exact, canonical CBOR pin.
use isotrip_core as _;
use isotrip_format::{
    Algorithm, Alias, Catalog, Code, Column, Dialect, Epoch, Feature, FieldBinding, FieldTerm,
    FormatSpec, IMAGE, ImageBinding, Inverse, Kind, Loss, MappingSpec, Pin, Registration, Scalar,
    Storage, StorageBinding, TermForm, TermSpelling, TimeDisplay, Width, artifact, canonical,
    definition, records,
};
use isotrip_value::Encode;
use isotrip_value::layout::{
    DictionarySpec, EntrySpec, FieldSpec, KindSpec, LayoutSpec, PhysicalSpec, PlacementSpec,
    SchemaSpec,
};
use purrdf_lex as _;
use std::{collections::BTreeSet, env, fs, path::Path};
use thin_rust_sha2 as _;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn publish(path: &Path, name: &str, id: &str, revision: &str, value: &impl Encode) -> Result<Pin> {
    let (key, bytes) = artifact(id, revision, value)?;
    fs::write(path.join(format!("{name}.cbor")), bytes)?;
    fs::write(path.join(format!("{name}.pin")), canonical(&key)?)?;
    Ok(key)
}

fn store(path: &Path, name: &str, spec: &FormatSpec) -> Result<Pin> {
    publish(path, name, &spec.id, &spec.revision, spec)
}

/// The rows storage of a definition that holds the rows model.
fn rows(spec: &mut FormatSpec) -> Result<&mut StorageBinding> {
    let Storage::Rows(binding) = &mut spec.storage else {
        return Err(Code::Capability.into());
    };
    Ok(binding)
}

fn mapping(
    path: &Path,
    name: &str,
    source: &Pin,
    target: Pin,
    selection: &[&str],
    loss: Loss,
    inverse: Inverse,
) -> Result<()> {
    let fields = selection
        .iter()
        .map(|&field| FieldBinding {
            source: field.into(),
            target: field.into(),
        })
        .collect();
    let spec = MappingSpec {
        language: 1,
        id: format!("urn:example:mapping:{name}"),
        revision: "1".into(),
        source: source.clone(),
        target,
        fields,
        loss,
        inverse,
    };
    publish(path, name, &spec.id, &spec.revision, &spec)?;
    Ok(())
}

fn timeseries(path: &Path, mut stream: FormatSpec, mut pages: FormatSpec) -> Result<()> {
    let mut samples = records(
        "urn:example:samples".into(),
        Dialect {
            delimiter: b',',
            quote: b'"',
            crlf: false,
            utc_seconds: false,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    samples.columns = vec![
        Column {
            name: "instant".into(),
            nullable: false,
            kind: Kind::Utc,
        },
        Column {
            name: "amount".into(),
            nullable: true,
            kind: Kind::Scaled {
                scale: 3,
                low: -99_999_999,
                high: 99_999_999,
            },
        },
    ];
    let text = store(path, "samples", &samples)?;
    stream.id = "urn:example:timed".into();
    let timed = rows(&mut stream)?;
    timed.array_decimal = Width::I64;
    timed.epoch = Epoch::Microseconds;
    timed.zone = isotrip_format::Zone::EtcUtc;
    timed.types = [Scalar::Milliseconds, Scalar::Decimal].into();
    let types = timed.types.clone();
    rows(&mut pages)?.types = types;
    let arrays = store(path, "timed", &stream)?;
    pages.id = "urn:example:long".into();
    let long = rows(&mut pages)?;
    long.pages.as_mut().ok_or(Code::Schema)?.decimal = isotrip_format::Leaf::I64;
    long.epoch = Epoch::Microseconds;
    let integers = store(path, "long", &pages)?;
    for (id, src, dst) in [
        ("encode", &text, &arrays),
        ("repack", &arrays, &integers),
        ("render", &integers, &text),
    ] {
        mapping(
            path,
            id,
            src,
            dst.clone(),
            &[],
            Loss::Refuse,
            Inverse::Intrinsic,
        )?;
    }
    Ok(())
}

/// Three definitions of compressed members under one identity of their own. The
/// first reads every member, the second excludes a further member, and the third
/// writes its member stored, at level 0.
fn members(path: &Path) -> Result<()> {
    let mut spec = definition(&Alias::lookup("gzip")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:members".into();
    store(path, "members", &spec)?;
    spec.revision = "2".into();
    let Storage::Octets(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.insert(Feature::FurtherMember);
    store(path, "single-member", &spec)?;
    spec.revision = "3".into();
    let Storage::Octets(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.clear();
    binding.members.as_mut().ok_or(Code::Schema)?.level = 0;
    store(path, "stored-members", &spec)?;
    Ok(())
}

/// Two definitions of lines under one identity of their own. The first admits a
/// last line without a separator, and the second excludes it.
fn text_lines(path: &Path) -> Result<()> {
    let mut spec = definition(&Alias::lookup("lines")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:lines".into();
    store(path, "text-lines", &spec)?;
    spec.revision = "2".into();
    let Storage::Lines(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.insert(Feature::UnterminatedLine);
    store(path, "ended-lines", &spec)?;
    Ok(())
}

/// A publisher permits insertion, then excludes it while retaining replacement.
fn trees(path: &Path) -> Result<()> {
    let mut spec = definition(isotrip_format::tree_definition().0).ok_or(Code::Capability)?;
    spec.id = "urn:example:tree".into();
    spec.revision = "3".into();
    store(path, "tree", &spec)?;
    spec.revision = "4".into();
    let Storage::Tree(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.insert(Feature::Insertion);
    binding.exclusions.insert(Feature::RepeatedKey);
    store(path, "tree-narrow", &spec)?;
    Ok(())
}

/// Keep the source fixed and change the accepted endings, then change its dialect.
fn matrices(path: &Path) -> Result<()> {
    let mut spec = definition(&Alias::lookup("csv")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:matrix".into();
    store(path, "matrix", &spec)?;
    spec.revision = "2".into();
    let Storage::Matrix(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.insert(Feature::FinalRecord);
    binding.exclusions.insert(Feature::AlternateEnding);
    store(path, "matrix-narrow", &spec)?;
    spec.revision = "3".into();
    let Storage::Matrix(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.clear();
    binding.delimiter = b';';
    binding.quote = b'\'';
    binding.crlf = false;
    binding.quote_all = false;
    binding.mapping.spelling = "table-spelling".into();
    binding.mapping.witness = "table-witness".into();
    binding.mapping.forward = "table-project".into();
    binding.mapping.reverse = "table-render".into();
    binding.mapping.recovery = vec![
        isotrip_format::Recovery::Intrinsic,
        isotrip_format::Recovery::Residual,
    ];
    store(path, "matrix-dialect", &spec)?;
    Ok(())
}

fn parts(path: &Path) -> Result<()> {
    let mut spec = definition(&Alias::lookup("mime")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:parts".into();
    store(path, "parts", &spec)?;
    spec.revision = "2".into();
    let Storage::Parts(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions.insert(Feature::Base64Transfer);
    store(path, "parts-narrow", &spec)?;
    Ok(())
}

fn outlines(path: &Path) -> Result<()> {
    for name in ["markdown", "org"] {
        let mut spec = definition(&Alias::lookup(name)?).ok_or(Code::Capability)?;
        spec.id = format!("urn:example:{name}");
        store(path, name, &spec)?;
        spec.revision = "2".into();
        let Storage::Outline(binding) = &mut spec.storage else {
            return Err(Code::Schema.into());
        };
        binding.excluded_levels.insert(2);
        store(path, &format!("{name}-narrow"), &spec)?;
        if let Storage::Outline(binding) = &mut spec.storage
            && let isotrip_format::OutlineRules::Headings(h) = &mut binding.rules
        {
            spec.revision = "3".into();
            binding.excluded_levels.clear();
            h.tasks = vec!["NEXT".into()];
            store(path, "org-tasks", &spec)?;
        }
    }
    Ok(())
}

fn datasets(path: &Path) -> Result<()> {
    for name in ["trig12", "turtle12", "ntriples12", "nquads12"] {
        let mut spec = definition(&Alias::lookup(name)?).ok_or(Code::Bind)?;
        spec.id = format!("urn:example:{name}");
        store(path, name, &spec)?;
        let Storage::Dataset(binding) = &mut spec.storage else {
            return Err(Code::Schema.into());
        };
        binding.exclusions.insert(Feature::LiteralDirection);
        let narrow = format!("{name}-narrow");
        spec.id = format!("urn:example:{narrow}");
        store(path, &narrow, &spec)?;
    }
    Ok(())
}

/// The stream of records on lines, framed by their length instead.
fn record_stream(path: &Path) -> Result<()> {
    let mut spec = definition(&Alias::lookup("record-lines")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:record-lines".into();
    let Storage::Events(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.framing = Some(isotrip_format::RecordFraming::LengthPrefixed);
    store(path, "record-lines", &spec)?;
    Ok(())
}

/// The layout of a reading with `samples` temperatures and their presence.
fn reading_layout(samples: u64) -> LayoutSpec {
    let kinds = [
        ("temperature", KindSpec::Signed { bits: 16 }, Some(samples)),
        (
            "temperature-present",
            KindSpec::Presence { of: 1 },
            Some(samples),
        ),
        (
            "level",
            KindSpec::Enum {
                bits: 2,
                dictionary: 1,
            },
            None,
        ),
        (
            "load",
            KindSpec::Scaled {
                bits: 12,
                signed: true,
                exponent: -1,
                unit: "urn:example:unit:percent".into(),
            },
            None,
        ),
    ];
    let offsets = [0, 16 * samples, 17 * samples, 17 * samples + 2];
    let fields = (1..)
        .zip(kinds)
        .map(|(id, (name, kind, count))| FieldSpec::new(id, name.into(), kind, count));
    let placements = (1..).zip(offsets).map(|(field, bit_offset)| PlacementSpec {
        field,
        bit_offset,
        stride_bits: 0,
        big_endian: false,
    });
    let entries = (0..).zip(["low", "high"]).map(|(code, name)| EntrySpec {
        code,
        name: format!("urn:example:level:{name}"),
    });
    LayoutSpec {
        schema: SchemaSpec {
            fields: fields.collect(),
            records: Vec::new(),
            dictionaries: vec![DictionarySpec {
                id: 1,
                name: "level".into(),
                entries: entries.collect(),
            }],
            tables: Vec::new(),
        },
        physical: PhysicalSpec {
            size: (17 * samples + 14).div_ceil(8),
            placements: placements.collect(),
            reserved: Vec::new(),
        },
    }
}

/// Two layouts of one reading, the catalog that names them and two other
/// definitions of the first one.
fn layouts(path: &Path) -> Result<()> {
    let term = |field, datatype: Option<&str>| FieldTerm {
        field,
        form: datatype.map_or(TermForm::Reference, |name| TermForm::Literal {
            datatype: format!("http://www.w3.org/2001/XMLSchema#{name}"),
        }),
    };
    let steps = vec![Algorithm::PlacedFields, Algorithm::FieldTerms];
    let binding = ImageBinding {
        layout: reading_layout(2),
        terms: vec![
            term(1, Some("short")),
            term(3, None),
            term(4, Some("decimal")),
        ],
        spelling: TermSpelling::Exact,
        read: steps.clone(),
        write: steps,
        exclusions: BTreeSet::new(),
    };
    let mut spec = definition(&Alias::lookup("record-lines")?).ok_or(Code::Capability)?;
    spec.model = IMAGE.into();
    let define = |name: &str, binding: ImageBinding| {
        let mut spec = spec.clone();
        spec.id = format!("urn:example:{name}");
        // A definition that replaces a registered one keeps its edition.
        let layout = if name == "reading-wide" {
            name
        } else {
            "reading"
        };
        spec.edition = format!("{layout}-1");
        spec.storage = Storage::Image(binding);
        store(path, name, &spec)
    };
    let mut carriers = Vec::new();
    for (name, samples) in [("reading", 2), ("reading-wide", 3)] {
        let mut binding = binding.clone();
        binding.layout = reading_layout(samples);
        carriers.push(Registration {
            name: name.into(),
            alternate: None,
            token: name.into(),
            media: format!("application/vnd.example.{name}"),
            time: TimeDisplay::Rfc3339,
            pin: define(name, binding)?,
        });
    }
    let mut value = binding.clone();
    value.spelling = TermSpelling::Value;
    define("reading-value", value)?;
    let mut required = binding;
    required.exclusions.insert(Feature::OptionalValue);
    define("reading-required", required.clone())?;
    required.terms.retain(|term| term.field != 1);
    define("reading-unnamed", required)?;
    let catalog = Catalog {
        language: 1,
        carriers,
        imports: Vec::new(),
    };
    publish(
        path,
        "layouts-catalog",
        "urn:example:layouts",
        "1",
        &catalog,
    )?;
    Ok(())
}

fn event_mappings(path: &Path) -> Result<()> {
    use isotrip_events::elements::Element;
    for (name, feature) in [
        ("xml", Feature::CharacterRun),
        ("cbor", Feature::ByteString),
    ] {
        let mut spec = definition(&Alias::lookup(name)?).ok_or(Code::Capability)?;
        spec.id = format!("urn:example:{name}");
        let Storage::Events(binding) = &mut spec.storage else {
            return Err(Code::Schema.into());
        };
        if let isotrip_format::EventRules::Elements(layout) = &mut binding.rules {
            let Some(Element::Record { name, .. }) = layout.first_mut() else {
                return Err(Code::Schema.into());
            };
            name.local = "note".into();
            name.namespace = Some("urn:example:notes".into());
        }
        store(path, name, &spec)?;
        spec.revision = "2".into();
        let Storage::Events(binding) = &mut spec.storage else {
            return Err(Code::Schema.into());
        };
        binding.exclusions.insert(feature);
        store(path, &format!("{name}-narrow"), &spec)?;
    }
    Ok(())
}

/// The ledger of losses with no white space between its tokens, and the
/// documents of an exchange and a transfer with a line for each member and entry.
fn member_layouts(path: &Path) -> Result<()> {
    use isotrip_format::MemberLayout::{Compact, Lines};
    let lines = Lines {
        indent: 2,
        levels: 2,
    };
    for (name, layout) in [
        ("loss-ledger", Compact),
        ("conversion-report", lines),
        ("exchange-projection", lines),
        ("exchange-realization", lines),
        ("exchange-rows", lines),
        ("exchange-residual", lines),
        ("host-contract", lines),
        ("host-projection", lines),
        ("host-realization", lines),
        ("host-report", Compact),
        ("host-steps", lines),
        ("host-inspection", lines),
        ("host-reply", lines),
    ] {
        let mut spec = definition(&Alias::lookup(name)?).ok_or(Code::Capability)?;
        spec.id = format!("urn:example:{name}");
        let Storage::Events(binding) = &mut spec.storage else {
            return Err(Code::Schema.into());
        };
        binding.rules = isotrip_format::EventRules::Members(layout);
        store(path, name, &spec)?;
    }
    Ok(())
}

/// A control record without a compound value inside its members.
fn control(path: &Path) -> Result<()> {
    let name = "host-control";
    let mut spec = definition(&Alias::lookup(name)?).ok_or(Code::Capability)?;
    spec.id = format!("urn:example:{name}");
    let Storage::Events(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.depth = 2;
    store(path, &format!("{name}-flat"), &spec)?;
    Ok(())
}

fn configured_trees(path: &Path) -> Result<()> {
    for (name, feature) in [("toml", Feature::TemporalValue), ("yaml", Feature::Alias)] {
        let mut spec = definition(&Alias::lookup(name)?).ok_or(Code::Capability)?;
        spec.id = format!("urn:example:{name}");
        store(path, name, &spec)?;
        spec.revision = "2".into();
        let Storage::Documents(d) = &mut spec.storage else {
            return Err(Code::Schema.into());
        };
        d.exclusions.insert(feature);
        store(path, &format!("{name}-narrow"), &spec)?;
    }
    let mut spec = definition(&Alias::lookup("toml")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:toml".into();
    spec.revision = "3".into();
    let Storage::Documents(d) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    d.exclusions.remove(&Feature::WideInteger);
    store(path, "toml-wide", &spec)?;
    Ok(())
}

fn documents(path: &Path) -> Result<()> {
    // The shipped definitions of the models over octets.
    for name in ["bytes", "gzip", "lines"] {
        let shipped = definition(&Alias::lookup(name)?).ok_or(Code::Capability)?;
        store(path, name, &shipped)?;
    }
    members(path)?;
    text_lines(path)?;
    trees(path)?;
    matrices(path)?;
    parts(path)?;
    outlines(path)?;
    configured_trees(path)?;
    datasets(path)?;
    event_mappings(path)?;
    record_stream(path)?;
    layouts(path)?;
    member_layouts(path)?;
    control(path)?;
    let mut request = isotrip_format::ContractSpec::rows();
    request.fields.input = "sourceDigest".into();
    request.omit_empty_waivers = true;
    request.waivers.insert("Layout".into());
    for (label, method) in &mut request.vocabulary {
        if *method == isotrip_format::Method::Residual {
            *label = "joinByRow".into();
        }
    }
    let id = "urn:example:preservation-request";
    publish(path, "request", id, "1", &request)?;
    request.methods.remove(&isotrip_format::Method::Residual);
    publish(path, "request-narrow", id, "2", &request)?;
    let mut protocol = isotrip_format::ProtocolSpec::exchange();
    protocol.operation = "carry".into();
    protocol.source = "inputBytes".into();
    protocol.primary = "product".into();
    protocol.action = "perform".into();
    let id = "urn:example:exchange-protocol";
    for (name, action) in &mut protocol.actions {
        if *action == isotrip_format::ExchangeAction::Convert {
            *name = "deliver".into();
        }
    }
    publish(path, "protocol", id, "1", &protocol)?;
    protocol
        .actions
        .retain(|(_, a)| *a != isotrip_format::ExchangeAction::Convert);
    publish(path, "protocol-narrow", id, "2", &protocol)?;
    tables(path)?;
    losses(path)?;
    unit_files(path)?;
    Ok(())
}

/// The file of a unit under another identity, one that holds a directory alone
/// and one with the headers of an edition that no receiver implements.
fn unit_files(path: &Path) -> Result<()> {
    let mut spec = definition(&Alias::lookup("itp")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:unit-file".into();
    store(path, "itp", &spec)?;
    let wide = spec.clone();
    let mut named_modes = wide.clone();
    let Storage::Unit(modes) = &mut named_modes.storage else {
        return Err(Code::Schema.into());
    };
    modes.endpoints.chain = "linked".into();
    named_modes.revision = "8".into();
    store(path, "itp-linked", &named_modes)?;
    modes_read_only(path, named_modes)?;
    let Storage::Unit(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions = [Feature::RecordChain, Feature::SinglePayload].into();
    spec.revision = "2".into();
    store(path, "itp-narrow", &spec)?;
    let mut simple = wide.clone();
    let Storage::Unit(binding) = &mut simple.storage else {
        return Err(Code::Schema.into());
    };
    binding.exclusions = [
        Feature::MappedAsset,
        Feature::ColumnAsset,
        Feature::CompressedBody,
    ]
    .into();
    simple.revision = "7".into();
    store(path, "itp-simple", &simple)?;
    let mut spec = wide;
    let Storage::Unit(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    let headers = &mut binding.headers;
    for header in [
        &mut headers.directory,
        &mut headers.chain,
        &mut headers.single,
    ] {
        header[5] += 1;
    }
    spec.revision = "3".into();
    store(path, "itp-edition", &spec)?;
    unit_assets(path)?;

    // The same envelopes under a registration with a name of its own.
    let mut spec = definition(&Alias::lookup("itp")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:bundle".into();
    let pin = store(path, "bundle", &spec)?;
    named(path, "bundle", "application/vnd.example.bundle", pin)?;
    for (name, operation) in [
        ("chain", Algorithm::ChainedRecords),
        ("single", Algorithm::SinglePayload),
    ] {
        let mut file = spec.clone();
        file.id = format!("urn:example:{name}");
        let Storage::Unit(binding) = &mut file.storage else {
            return Err(Code::Schema.into());
        };
        binding.read = vec![operation];
        binding.write = vec![operation];
        let pin = store(path, name, &file)?;
        named(path, name, &format!("application/vnd.example.{name}"), pin)?;
    }

    // A second name for the installed octets, with a media type of its own.
    let spec = definition(&Alias::lookup("bytes")?).ok_or(Code::Capability)?;
    let pin = store(path, "opaque", &spec)?;
    named(path, "opaque", "application/vnd.example.opaque", pin)
}

fn modes_read_only(path: &Path, mut spec: FormatSpec) -> Result<()> {
    let Storage::Unit(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.write.clear();
    spec.revision = "9".into();
    store(path, "itp-read", &spec)?;
    Ok(())
}

/// Restrict the media of lines. Two invalid bindings also change the
/// profile of rows or the meaning of lines under the same headers.
fn unit_assets(path: &Path) -> Result<()> {
    use isotrip_format::AssetContent;
    let mut spec = definition(&Alias::lookup("itp")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:unit-file".into();
    let mut opaque = spec.clone();
    let mut restricted = spec.clone();
    let Storage::Unit(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    for rule in &mut binding.assets {
        match rule.content {
            AssetContent::Rows => {
                rule.profile = 7;
                rule.media = Some(vec!["application/vnd.example.rows".into()]);
            }
            AssetContent::Lines => {
                rule.media = Some(vec!["text/markdown".into()]);
                rule.mark = false;
            }
            _ => {}
        }
    }
    spec.revision = "4".into();
    store(path, "itp-assets", &spec)?;
    let Storage::Unit(binding) = &mut opaque.storage else {
        return Err(Code::Schema.into());
    };
    for rule in &mut binding.assets {
        if rule.content == AssetContent::Lines {
            rule.content = AssetContent::Opaque;
        }
    }
    opaque.revision = "5".into();
    store(path, "itp-opaque", &opaque)?;
    let Storage::Unit(binding) = &mut restricted.storage else {
        return Err(Code::Schema.into());
    };
    for rule in &mut binding.assets {
        if rule.content == AssetContent::Lines {
            rule.media = Some(vec!["text/markdown".into()]);
        }
    }
    restricted.revision = "6".into();
    store(path, "itp-markdown", &restricted)?;
    Ok(())
}

/// A catalog that registers one definition as `name`.
fn named(path: &Path, name: &str, media: &str, pin: Pin) -> Result<()> {
    let catalog = Catalog {
        language: 1,
        carriers: vec![Registration {
            name: name.into(),
            alternate: None,
            token: name.into(),
            media: media.into(),
            time: TimeDisplay::Rfc3339,
            pin,
        }],
        imports: Vec::new(),
    };
    let file = format!("{name}-catalog");
    publish(path, &file, &format!("urn:example:{file}"), "1", &catalog)?;
    Ok(())
}

/// The losses of a conversion under other codes, without a null in a text and
/// without an asset that a dataset omits.
fn losses(path: &Path) -> Result<()> {
    use isotrip_format::{ConversionLoss, Distinction, LossTarget};
    let id = "urn:example:losses";
    let installed = isotrip_format::Registry::default().losses().rules().clone();
    let mut spec = installed.clone();
    for rule in &mut spec.losses {
        rule.code = format!("example-{}", rule.code);
        rule.note = format!("Example: {}", rule.note);
        rule.distinction = Distinction::Contextual;
    }
    // The order of the declaration does not order a report.
    spec.losses.reverse();
    publish(path, "losses-renamed", id, "1", &spec)?;
    let mut spec = installed.clone();
    spec.losses.retain(|rule| rule.loss != ConversionLoss::Null);
    publish(path, "losses-present", id, "2", &spec)?;
    // The code of another loss is the plain name of the one that is left out.
    for rule in &mut spec.losses {
        if rule.loss == ConversionLoss::List {
            rule.code = "null".into();
        }
    }
    publish(path, "losses-misnamed", id, "4", &spec)?;
    let mut spec = installed;
    for rule in &mut spec.losses {
        rule.targets.remove(&LossTarget::Dataset);
    }
    publish(path, "losses-records", id, "3", &spec)?;
    Ok(())
}

/// Two units that hold a table by its source file alone, one with its records
/// first, two whose text may omit one distinction, one without a direct
/// transfer and one whose text follows a registration of its own.
fn tables(path: &Path) -> Result<()> {
    let id = "urn:example:table-unit";
    let installed = isotrip_format::Registry::default()
        .table()?
        .unit
        .rules()
        .clone();
    let mut unit = installed.clone();
    unit.assets
        .retain(|asset| matches!(asset, isotrip_format::TableAsset::Source { .. }));
    unit.direct = false;
    publish(path, "table-unit", id, "1", &unit)?;
    unit.columns = 3;
    publish(path, "table-unit-narrow", id, "2", &unit)?;
    let mut unit = installed.clone();
    unit.assets.reverse();
    for asset in &mut unit.assets {
        if let isotrip_format::TableAsset::Records { profile, .. } = asset {
            *profile = 0;
        }
    }
    unit.exact.insert(isotrip_format::ColumnProperty::Interval);
    publish(path, "table-unit-records", id, "3", &unit)?;
    for (name, revision, omission) in [
        ("table-unit-nulls", "4", isotrip_format::Omission::Null),
        ("table-unit-lists", "5", isotrip_format::Omission::List),
    ] {
        let mut unit = installed.clone();
        unit.omissions = [omission].into();
        publish(path, name, id, revision, &unit)?;
    }
    let mut unit = installed.clone();
    unit.direct = false;
    publish(path, "table-unit-indirect", id, "6", &unit)?;

    // Rows under the media type of a registration that only one receiver has.
    let mut spec = definition(&Alias::lookup("csv")?).ok_or(Code::Capability)?;
    spec.id = "urn:example:tabbed".into();
    spec.edition = "tabbed-1".into();
    let Storage::Matrix(binding) = &mut spec.storage else {
        return Err(Code::Schema.into());
    };
    binding.delimiter = b'\t';
    let pin = store(path, "tabbed", &spec)?;
    named(path, "tabbed", "text/tab-separated-values", pin)?;
    let mut unit = installed;
    for asset in &mut unit.assets {
        if let isotrip_format::TableAsset::Records { profile, writer } = asset {
            (*profile, *writer) = (0, "tabbed".into());
        }
    }
    publish(path, "table-unit-tabbed", id, "7", &unit)?;
    Ok(())
}

fn main() -> Result<()> {
    let folder = env::args_os()
        .nth(1)
        .ok_or("expected a new output directory")?;
    let path = Path::new(&folder);
    fs::create_dir(path)?;
    let mut pages = definition(&Alias::lookup("parquet")?).ok_or(Code::Capability)?;
    pages.id = "urn:example:pages".into();
    rows(&mut pages)?.group_rows = Some(2);
    let wide = store(path, "wide", &pages)?;
    pages.revision = "2".into();
    rows(&mut pages)?
        .read
        .retain(|op| *op != Algorithm::LevelsV2);
    let narrow = store(path, "narrow", &pages)?;
    let mut stream = definition(&Alias::lookup("arrow")?).ok_or(Code::Capability)?;
    stream.id = "urn:example:batches".into();
    rows(&mut stream)?.group_rows = Some(1);
    let batches = store(path, "stream", &stream)?;
    timeseries(path, stream, pages)?;
    documents(path)?;
    mapping(
        path,
        "forward",
        &wide,
        batches.clone(),
        &[],
        Loss::Refuse,
        Inverse::Intrinsic,
    )?;
    mapping(
        path,
        "restricted",
        &narrow,
        batches.clone(),
        &[],
        Loss::Refuse,
        Inverse::Intrinsic,
    )?;
    mapping(
        path,
        "reverse",
        &batches,
        wide.clone(),
        &[],
        Loss::Refuse,
        Inverse::Intrinsic,
    )?;
    let projected = records(
        "urn:example:regions".into(),
        Dialect {
            delimiter: b'|',
            quote: b'~',
            crlf: false,
            utc_seconds: false,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    let regions = store(path, "regions", &projected)?;
    for (name, source) in [("project", &wide), ("limited", &narrow)] {
        mapping(
            path,
            name,
            source,
            regions.clone(),
            &["region"],
            Loss::Witness,
            Inverse::Ordinal,
        )?;
    }
    observations(path, &regions)
}

fn observations(path: &Path, regions: &Pin) -> Result<()> {
    let mut source = records(
        "urn:example:observations".into(),
        Dialect {
            delimiter: b';',
            quote: b'\'',
            crlf: true,
            utc_seconds: false,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    source.columns = vec![
        Column {
            name: "station".into(),
            nullable: true,
            kind: Kind::Text,
        },
        Column {
            name: "unit".into(),
            nullable: false,
            kind: Kind::Text,
        },
        Column {
            name: "reading".into(),
            nullable: false,
            kind: Kind::Scaled {
                scale: 2,
                low: -9999,
                high: 9999,
            },
        },
    ];
    let observations = store(path, "observations", &source)?;
    for (id, first, loss, inverse) in [
        ("stations", "station", Loss::Witness, Inverse::Ordinal),
        ("units", "unit", Loss::Witness, Inverse::Ordinal),
        ("strict", "station", Loss::Refuse, Inverse::Intrinsic),
        ("conflict", "station", Loss::Witness, Inverse::Intrinsic),
    ] {
        mapping(
            path,
            id,
            &observations,
            regions.clone(),
            &[first, "reading"],
            loss,
            inverse,
        )?;
    }
    Ok(())
}
