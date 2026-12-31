// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Generate the installed catalog in a new file and verify each pin.
use isotrip_core as _;
use isotrip_format::{
    Algorithm as A, Catalog, Column, Dialect, Disposition, Distribution, Epoch, Feature,
    FormatSpec, Import, Kind, LINES, LineFraming, LinesBinding, MemberSequence, Method, OCTETS,
    OctetsBinding, PageLayout, Part, Pin, ProjectionSpec, ROWS, Registration, Role, Scalar,
    Selected, Storage, StorageBinding, Store, Width, artifact, canonical, records, unpack,
};
use isotrip_value as _;
use purrdf_lex as _;
use std::{collections::BTreeSet, env, fs, io::Write};
use thin_rust_sha2 as _;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn arrays() -> FormatSpec {
    let traversal = vec![A::FlatSchema, A::Batches, A::Arrays];
    FormatSpec {
        language: 1,
        id: "https://isotrip.dev/format/arrow-ipc-1".into(),
        revision: "1".into(),
        edition: "arrow-ipc-1".into(),
        model: ROWS.into(),
        parts: vec![Part {
            name: "primary".into(),
            role: Role::Primary,
        }],
        columns: Vec::new(),
        storage: Storage::Rows(StorageBinding {
            read: traversal.clone(),
            write: traversal,
            literals: Vec::new(),
            array_decimal: Width::I128,
            epoch: Epoch::Milliseconds,
            zone: isotrip_format::Zone::Utc,
            pages: None,
            element: "element".into(),
            exclusions: [
                Feature::Dictionary,
                Feature::Compression,
                Feature::Extension,
                Feature::EarlierVersion,
                Feature::BigEndian,
                Feature::SchemaFeatures,
                Feature::Variadic,
                Feature::BufferGap,
                Feature::OffsetBase,
                Feature::ImplicitEnd,
                Feature::EmptyBatchSchema,
                Feature::LegacyFrame,
                Feature::NegativeScale,
            ]
            .into(),
            types: [
                Scalar::Text,
                Scalar::Decimal,
                Scalar::Milliseconds,
                Scalar::TextList,
            ]
            .into(),
            nullable: true,
            precision: 8,
            group_rows: None,
            embedded: Disposition::Refuse,
            metadata: Disposition::Skip,
            dialect: None,
        }),
    }
}

fn pages() -> Result<FormatSpec> {
    let mut spec = arrays();
    spec.id = "https://isotrip.dev/format/parquet-1".into();
    spec.edition = "parquet-1".into();
    let Storage::Rows(s) = &mut spec.storage else {
        return Err("the arrays definition holds the rows model".into());
    };
    s.literals = vec![b"PAR1".to_vec(), b"PAR1".to_vec()];
    s.read = vec![
        A::Prefix,
        A::Suffix,
        A::CompactFooter,
        A::UncompressedChunks,
        A::LevelsV1,
        A::LevelsV2,
        A::Plain,
    ];
    s.write = vec![
        A::Prefix,
        A::Suffix,
        A::CompactFooter,
        A::UncompressedChunks,
        A::LevelsV1,
        A::Plain,
    ];
    s.exclusions = [
        Feature::Dictionary,
        Feature::Compression,
        Feature::Extension,
        Feature::EarlierVersion,
        Feature::BigEndian,
        Feature::SchemaFeatures,
        Feature::Variadic,
        Feature::Protected,
        Feature::External,
        Feature::Index,
        Feature::ColumnMetadata,
        Feature::Checksum,
        Feature::ValueEncoding,
        Feature::LevelEncoding,
        Feature::ChunkGap,
        Feature::PagePadding,
        Feature::PageKind,
        Feature::ChunkOrder,
        Feature::Repeated,
        Feature::LegacyFrame,
        Feature::NegativeScale,
    ]
    .into();
    s.embedded = Disposition::Read;
    s.pages = Some(PageLayout {
        protected_marker: b"PARE".to_vec(),
        decimal: isotrip_format::Leaf::I32,
        text: isotrip_format::Leaf::ByteArray,
        instant: isotrip_format::Leaf::I64,
        adjusted_to_utc: true,
        versions: [1, 2].into(),
        version: 2,
        root: "schema".into(),
        repeated: "list".into(),
        legacy: Disposition::Skip,
        annotate: true,
    });
    Ok(spec)
}

fn part() -> Vec<Part> {
    vec![Part {
        name: "primary".into(),
        role: Role::Primary,
    }]
}

/// The assets of a unit: opaque octets, an ordered tree, rows of text, lines
/// and the types of an earlier asset.
fn assets() -> Vec<isotrip_format::AssetRule> {
    use isotrip_format::AssetContent as C;
    let named = |names: &[&str]| Some(names.iter().map(|&name| name.to_owned()).collect());
    [
        (None, C::Opaque, true),
        (named(&["application/json"]), C::Values, false),
        (named(&["text/csv"]), C::Rows, false),
        (named(&["text/plain", "text/markdown"]), C::Lines, true),
        (named(&["application/json"]), C::Typed, false),
    ]
    .into_iter()
    .zip(0..)
    .map(
        |((media, content, mark), profile)| isotrip_format::AssetRule {
            profile,
            media,
            content,
            mark,
        },
    )
    .collect()
}

/// A complete unit in one of three envelopes. A writer emits the directory.
fn unit() -> FormatSpec {
    let header = |envelope| [b"ISOT".as_slice(), &[0, 2, envelope, 0]].concat();
    let mut spec = octets();
    spec.id = "https://isotrip.dev/format/unit-file-1".into();
    spec.edition = "isotrip-0.3".into();
    spec.model = isotrip_format::UNIT.into();
    spec.storage = Storage::Unit(isotrip_format::UnitBinding {
        headers: isotrip_format::EnvelopeHeaders {
            directory: header(0),
            chain: header(1),
            single: header(2),
        },
        endpoints: isotrip_format::EnvelopeNames {
            directory: "itp-a".into(),
            chain: "itp-s".into(),
            single: "itp-c".into(),
        },
        assets: assets(),
        read: vec![A::DirectoryRecords],
        write: vec![A::DirectoryRecords],
        exclusions: BTreeSet::new(),
    });
    spec
}

/// Opaque octets: the whole extent in both directions.
fn octets() -> FormatSpec {
    FormatSpec {
        language: 1,
        id: "https://isotrip.dev/format/octets-1".into(),
        revision: "1".into(),
        edition: "octets-1".into(),
        model: OCTETS.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Octets(OctetsBinding {
            read: vec![A::WholeExtent],
            write: vec![A::WholeExtent],
            exclusions: BTreeSet::new(),
            members: None,
        }),
    }
}

/// The compression layer: a sequence of members in both directions. A reader
/// admits further members and skips the optional header fields, and a writer
/// uses the default level.
fn members() -> FormatSpec {
    let mut spec = octets();
    spec.id = "https://isotrip.dev/format/gzip-1".into();
    spec.edition = "gzip-1".into();
    spec.storage = Storage::Octets(OctetsBinding {
        read: vec![A::Members],
        write: vec![A::Members],
        exclusions: BTreeSet::new(),
        members: Some(MemberSequence {
            level: 6,
            metadata: Disposition::Skip,
        }),
    });
    spec
}

/// Ordered lines: the line feed ends a line and stays part of it, and nothing
/// is excluded.
fn lines() -> FormatSpec {
    let mut spec = octets();
    spec.id = "https://isotrip.dev/format/lines-1".into();
    spec.edition = "lines-1".into();
    spec.model = LINES.into();
    spec.storage = Storage::Lines(LinesBinding {
        read: vec![A::Lines],
        write: vec![A::Lines],
        exclusions: BTreeSet::new(),
        framing: LineFraming { separator: b'\n' },
    });
    spec
}

fn outline(name: &str, namespace: &str, rules: isotrip_format::OutlineRules) -> FormatSpec {
    let (scan, edit) = match rules {
        isotrip_format::OutlineRules::Blocks(_) => (A::BlockSpans, Vec::new()),
        isotrip_format::OutlineRules::Headings(_) => {
            (A::HeadingLines, vec![A::HeadingLines, A::ChangeLines])
        }
    };
    FormatSpec {
        language: 1,
        id: format!("https://isotrip.dev/format/{name}-1"),
        revision: "1".into(),
        edition: format!("{name}-1"),
        model: isotrip_format::OUTLINE.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Outline(isotrip_format::OutlineBinding {
            source: "urn:isotrip:source".into(),
            namespace: namespace.into(),
            rules,
            excluded_levels: BTreeSet::new(),
            read: vec![scan],
            write: vec![scan],
            edit,
            exclusions: BTreeSet::new(),
        }),
    }
}

fn parts() -> FormatSpec {
    use isotrip_format::{PartBinding, PartExtent, TransferRule};
    FormatSpec {
        language: 1,
        id: "https://isotrip.dev/format/mime-1".into(),
        revision: "1".into(),
        edition: "mime-1".into(),
        model: isotrip_format::PARTS.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Parts(PartBinding {
            source: "urn:isotrip:source".into(),
            profile: "isotrip".into(),
            namespace: "https://w3id.org/purrdf/mime#".into(),
            extent: PartExtent {
                source_bytes: Some(8 << 20),
                headers: Some(100_000),
                parts: Some(10_000),
                depth: Some(64),
                line_bytes: Some(8 << 20),
            },
            implicit: A::SevenBitBody,
            transfers: [
                ("7bit", A::SevenBitBody),
                ("8bit", A::EightBitBody),
                ("binary", A::BinaryBody),
                ("base64", A::Base64Body),
                ("quoted-printable", A::PrintableBody),
            ]
            .into_iter()
            .map(|(name, operation)| TransferRule {
                name: name.into(),
                operation,
            })
            .collect(),
            read: vec![A::HeaderParts],
            write: vec![A::HeaderParts],
            exclusions: BTreeSet::new(),
        }),
    }
}

/// A unit that holds a table by its source file and its rows as text.
fn table(writer: String) -> isotrip_format::TableSpec {
    use isotrip_format::{ColumnProperty, Omission, TableAsset, TableSpec};
    TableSpec {
        language: 1,
        assets: vec![
            TableAsset::Source { profile: 0 },
            TableAsset::Records { profile: 2, writer },
        ],
        columns: 1,
        exact: [
            ColumnProperty::Name,
            ColumnProperty::Kind,
            ColumnProperty::Scale,
        ]
        .into(),
        omissions: [Omission::Null, Omission::List].into(),
        text: None,
        direct: true,
    }
}

use isotrip_format::{ConversionLoss as L, Distinction as D, LossTarget as T};

const ANY_TARGET: &[T] = &[T::Rows, T::Records, T::Dataset];
const TABLE_TARGETS: &[T] = &[T::Rows, T::Records];
const RECORD_TARGETS: &[T] = &[T::Records];
const ROW_TARGETS: &[T] = &[T::Rows];

/// Each loss of a conversion with its code, its note, its distinction and the
/// targets that can realize it.
const LOSSES: [(L, &str, &str, D, &[T]); 14] = [
    (
        L::Asset,
        "source-cover-omitted",
        "Source bytes and asset membership are absent from the projection.",
        D::Physical,
        ANY_TARGET,
    ),
    (
        L::Term,
        "rdf-term-spelling",
        "Readable cells cannot distinguish all RDF term kinds.",
        D::Lexical,
        TABLE_TARGETS,
    ),
    (
        L::Datatype,
        "rdf-datatype-omitted",
        "A literal loses its datatype.",
        D::Datatype,
        TABLE_TARGETS,
    ),
    (
        L::Language,
        "rdf-language-omitted",
        "A literal loses its language tag.",
        D::Contextual,
        TABLE_TARGETS,
    ),
    (
        L::Direction,
        "rdf-direction-omitted",
        "A literal loses its base direction.",
        D::Contextual,
        TABLE_TARGETS,
    ),
    (
        L::EmptyGraph,
        "rdf-empty-graph-omitted",
        "No assertion represents this named graph.",
        D::Structural,
        TABLE_TARGETS,
    ),
    (
        L::TripleTerm,
        "rdf-triple-display",
        "A triple term becomes display text.",
        D::Structural,
        TABLE_TARGETS,
    ),
    (
        L::Unmapped,
        "unmapped-assertion",
        "No selected field carries this assertion.",
        D::Structural,
        TABLE_TARGETS,
    ),
    (
        L::Identity,
        "record-identity-omitted",
        "The record omits its subject and graph identity.",
        D::Structural,
        TABLE_TARGETS,
    ),
    (
        L::Missing,
        "missing-field-empty",
        "An absent value becomes an empty string.",
        D::Structural,
        RECORD_TARGETS,
    ),
    (
        L::Schema,
        "record-schema-omitted",
        "Field types and nullability are absent from the record projection.",
        D::Datatype,
        RECORD_TARGETS,
    ),
    (
        L::Null,
        "null-cell-empty",
        "A null cell becomes an empty string.",
        D::Structural,
        RECORD_TARGETS,
    ),
    (
        L::List,
        "list-cell-joined",
        "A list becomes comma-separated display text.",
        D::Structural,
        RECORD_TARGETS,
    ),
    (
        L::Scale,
        "decimal-spelling-normalized",
        "A decimal value keeps its number at the field's fixed scale and loses its literal spelling.",
        D::Lexical,
        ROW_TARGETS,
    ),
];

/// The losses of a conversion and the targets that can realize them.
fn conversion_losses() -> isotrip_format::LossSpec {
    use isotrip_format::{LossRule, LossSpec};
    LossSpec {
        language: 1,
        losses: LOSSES
            .into_iter()
            .map(|(loss, code, note, distinction, targets)| LossRule {
                loss,
                code: code.into(),
                note: note.into(),
                distinction,
                targets: targets.iter().copied().collect(),
            })
            .collect(),
    }
}

fn matrix() -> FormatSpec {
    use isotrip_format::{MatrixBinding, MatrixMapping, Recovery};
    FormatSpec {
        language: 1,
        id: "https://isotrip.dev/format/csv-1".into(),
        revision: "1".into(),
        edition: "csv-rect".into(),
        model: isotrip_format::MATRIX.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Matrix(MatrixBinding {
            delimiter: b',',
            quote: b'"',
            crlf: true,
            quote_all: true,
            quote_empty: true,
            mapping: MatrixMapping {
                text: "csv-rect".into(),
                sequences: "json-matrix".into(),
                batches: "arrow-matrix-1".into(),
                forward: "csv-matrix-1".into(),
                reverse: "matrix-csv-1".into(),
                columns: "matrix-arrow".into(),
                cells: "cells".into(),
                spelling: "csv-syntax".into(),
                witness: "csv-shape-1".into(),
                recovery: vec![
                    Recovery::Intrinsic,
                    Recovery::Residual,
                    Recovery::Archival,
                    Recovery::Irreversible,
                ],
            },
            read: vec![A::TextRecords],
            write: vec![A::TextRecords],
            exclusions: BTreeSet::new(),
        }),
    }
}

fn tree() -> FormatSpec {
    use Feature::{
        ByteString, NonFiniteNumber, NonTextKey, OtherTag, PresentNull, SurrogateName,
        TemporalValue,
    };
    FormatSpec {
        language: 1,
        id: "https://isotrip.dev/format/json-1".into(),
        revision: "2".into(),
        edition: "rfc8259".into(),
        model: isotrip_format::TREE.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Tree(isotrip_format::TreeBinding {
            source: "urn:isotrip:source".into(),
            extent: isotrip_format::TreeExtent {
                max_source_bytes: 16 * 1024 * 1024,
                max_values: 1_048_576,
                max_depth: 128,
                max_pointer_bytes: 64 * 1024 * 1024,
            },
            profile_name_bytes: 1024,
            read: vec![A::OrderedValues],
            write: vec![A::OrderedValues],
            edit: vec![A::OrderedValues, A::ReplaceScalar],
            exclusions: [
                ByteString,
                TemporalValue,
                NonTextKey,
                PresentNull,
                OtherTag,
                NonFiniteNumber,
                SurrogateName,
            ]
            .into(),
        }),
    }
}

fn add(store: &mut Store, spec: &FormatSpec) -> Result<Pin> {
    let (pin, data) = artifact(&spec.id, &spec.revision, spec)?;
    store.insert(pin.clone(), data);
    Ok(pin)
}

fn projection(store: &mut Store) -> Result<Import> {
    let spec = records(
        "https://isotrip.dev/format/climate-flat-1".into(),
        Dialect {
            delimiter: b',',
            quote: b'"',
            crlf: false,
            utc_seconds: true,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    let field = |name: &str, kind| Selected {
        column: Column {
            name: name.into(),
            nullable: false,
            kind,
        },
        predicate: format!("https://example.org/climate/{name}"),
    };
    Ok(Import {
        name: "climate-flat-1".into(),
        roots: vec!["parquet".into()],
        methods: vec![Method::Residual, Method::Archival],
        projection: Some(ProjectionSpec {
            target: add(store, &spec)?,
            fields: vec![
                field("start", Kind::Utc),
                field(
                    "temperature",
                    Kind::Scaled {
                        scale: 3,
                        low: -99_999_999,
                        high: 99_999_999,
                    },
                ),
            ],
            property: "https://example.org/climate/temperatureUnit".into(),
            unit: "http://qudt.org/vocab/unit/K".into(),
            residual: "climate-context-1".into(),
            archive: "climate-rows-1".into(),
        }),
    })
}

fn markdown() -> FormatSpec {
    outline(
        "markdown",
        "https://w3id.org/purrdf/markdown#",
        isotrip_format::OutlineRules::Blocks(isotrip_format::BlockRules {
            profile: "isotrip".into(),
            version: 1,
            max_bytes: 2048,
            overlap: 128,
            context_bytes: 32,
        }),
    )
}

fn org() -> FormatSpec {
    outline(
        "org",
        "urn:isotrip:org#",
        isotrip_format::OutlineRules::Headings(isotrip_format::HeadingRules {
            tasks: vec!["TODO".into(), "DONE".into()],
            bytes: 8 << 20,
            nodes: 100_000,
            depth: 64,
            namespace_bytes: 2048,
            source_id_bytes: 8192,
            task_count: 256,
            task_bytes: 128,
        }),
    )
}

fn documents(name: &str, profile: &str, rules: isotrip_format::DocumentRules) -> FormatSpec {
    use isotrip_format::{DocumentBinding, DocumentRules};
    let (scan, depth, model_bytes, excluded) = match rules {
        DocumentRules::Assignments => (A::TableAssignments, 256, 256 << 20, Feature::NonTextKey),
        DocumentRules::Stream(_) => (A::DocumentStream, 128, 128 << 20, Feature::TemporalValue),
    };
    let mut exclusions = BTreeSet::from([
        Feature::ByteString,
        Feature::OtherTag,
        Feature::PresentNull,
        excluded,
    ]);
    if matches!(rules, DocumentRules::Stream(_)) {
        exclusions.extend([Feature::NonFiniteNumber, Feature::CollectionKey]);
    } else {
        exclusions.extend([
            Feature::NullValue,
            Feature::WideInteger,
            Feature::NonTableRoot,
        ]);
    }
    FormatSpec {
        language: 1,
        id: format!("https://isotrip.dev/format/{name}-1"),
        revision: "1".into(),
        edition: format!("{name}-1"),
        model: isotrip_format::DOCUMENTS.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Documents(DocumentBinding {
            source: "urn:isotrip:source".into(),
            namespace: format!("https://w3id.org/purrdf/{name}#"),
            profile: profile.into(),
            version: 1,
            identifier_bytes: 4096,
            namespace_bytes: 2048,
            profile_bytes: 1024,
            bytes: 16 << 20,
            nodes: 1 << 20,
            depth,
            model_bytes,
            rules,
            read: vec![scan],
            write: vec![scan],
            edit: vec![scan, A::ReplaceScalar],
            exclusions,
        }),
    }
}

fn stream() -> FormatSpec {
    documents(
        "yaml",
        "purrdf-yaml-source",
        isotrip_format::DocumentRules::Stream(isotrip_format::StreamExtent {
            documents: 1 << 20,
            typed_documents: 1024,
            aliases: true,
            spans: (2 << 20) + 1,
            partition_bytes: 64 << 20,
            statements: 2 << 20,
            payload_bytes: 512 << 20,
            projection_bytes: 512 << 20,
            decode_bytes: 256 << 20,
            numeric_work: 1 << 26,
            numeric_bytes: 32 << 20,
        }),
    )
}

fn events(name: &str, rules: isotrip_format::EventRules) -> FormatSpec {
    let (operation, exclusions) = match rules {
        isotrip_format::EventRules::Items(_) => (
            A::TypedItems,
            [
                Feature::OtherTag,
                Feature::SimpleValue,
                Feature::TemporalValue,
            ],
        ),
        isotrip_format::EventRules::Members(_) => (
            A::NamedMembers,
            [
                Feature::ByteString,
                Feature::TemporalValue,
                Feature::OtherTag,
            ],
        ),
        isotrip_format::EventRules::Elements(_) => (
            A::NamedElements,
            [
                Feature::DocumentType,
                Feature::ByteString,
                Feature::TemporalValue,
            ],
        ),
    };
    FormatSpec {
        language: 1,
        id: format!("https://isotrip.dev/format/{name}-1"),
        revision: "1".into(),
        edition: format!("{name}-1"),
        model: isotrip_format::EVENTS.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Events(isotrip_format::EventBinding {
            bytes: 16 << 20,
            depth: 128,
            events: 1 << 20,
            model_bytes: 128 << 20,
            read: vec![operation],
            write: vec![operation],
            exclusions: BTreeSet::from(exclusions),
            rules,
            framing: None,
        }),
    }
}

/// Named members with two spaces for each of the `levels` that break.
fn broken_lines(levels: u8) -> isotrip_format::EventRules {
    isotrip_format::EventRules::Members(isotrip_format::MemberLayout::Lines { indent: 2, levels })
}

fn elements() -> FormatSpec {
    use isotrip_events::elements::{Attribute, Content, Element, Item, Name};
    let name = |local: &str| Name {
        namespace: None,
        local: local.into(),
    };
    events(
        "xml",
        isotrip_format::EventRules::Elements(vec![
            Element::Record {
                name: name("document"),
                attributes: vec![Attribute {
                    field: "id".into(),
                    name: name("id"),
                }],
                content: Content::Ordered {
                    field: "body".into(),
                    items: vec![
                        Item::Text {
                            variant: "Text".into(),
                        },
                        Item::Child {
                            variant: "Entry".into(),
                            element: 1,
                        },
                    ],
                },
            },
            Element::Scalar(name("item")),
        ]),
    )
}

fn dataset(
    name: &str,
    grammar: &str,
    relative: bool,
    graphs: isotrip_format::Graphs,
    usage: Option<isotrip_format::DatasetUse>,
) -> FormatSpec {
    FormatSpec {
        language: 1,
        id: format!("https://isotrip.dev/format/{name}"),
        revision: "1".into(),
        edition: name.into(),
        model: isotrip_format::DATASET.into(),
        parts: part(),
        columns: Vec::new(),
        storage: Storage::Dataset(isotrip_format::DatasetBinding {
            grammar: grammar.into(),
            route: "rdf-dataset-1".into(),
            usage,
            relative,
            graphs,
            bytes: 16 << 20,
            parser_memory: relative.then_some(64 << 20),
            work: 50_000_000,
            graphs_limit: 10_000,
            read: vec![A::DatasetText],
            write: vec![A::DatasetText],
            exclusions: BTreeSet::new(),
        }),
    }
}

fn datasets() -> impl Iterator<Item = (&'static str, Option<&'static str>, &'static str, FormatSpec)>
{
    use isotrip_format::{DatasetUse, Graphs};
    [
        (
            "trig12",
            "trig",
            "application/trig",
            true,
            Graphs::Declared,
            Some(DatasetUse::Exchange),
        ),
        (
            "turtle12",
            "ttl",
            "text/turtle",
            true,
            Graphs::Default,
            None,
        ),
        (
            "nquads12",
            "nq",
            "application/n-quads",
            false,
            Graphs::Occupied,
            None,
        ),
        (
            "ntriples12",
            "nt",
            "application/n-triples",
            false,
            Graphs::Default,
            Some(DatasetUse::Claims),
        ),
    ]
    .into_iter()
    .map(|(name, short, media, relative, graphs, usage)| {
        (
            name,
            Some(short),
            media,
            dataset(name, media, relative, graphs, usage),
        )
    })
}

/// A definition of loss records, broken into lines down to `levels`.
fn loss_records(name: &str, levels: u8) -> FormatSpec {
    let rules = if levels == 0 {
        isotrip_format::EventRules::Members(isotrip_format::MemberLayout::Compact)
    } else {
        broken_lines(levels)
    };
    member_records(name, rules)
}

/// A definition of records with an extent for one row of each loss of a large
/// source.
fn member_records(name: &str, rules: isotrip_format::EventRules) -> FormatSpec {
    let mut spec = events(name, rules);
    if let Storage::Events(binding) = &mut spec.storage {
        binding.bytes = 1 << 30;
        binding.events = 1 << 27;
        binding.model_bytes = 1 << 30;
    }
    spec
}

/// The published account of loss: the registered pairs and one conversion.
fn losses() -> [(&'static str, Option<&'static str>, &'static str, FormatSpec); 3] {
    [
        (
            "conversion-report",
            None,
            "application/vnd.isotrip.conversion-report+json",
            loss_records("conversion-report", 0),
        ),
        (
            "loss-matrix",
            None,
            "application/vnd.isotrip.loss-matrix+json",
            loss_records("loss-matrix", 2),
        ),
        (
            "loss-ledger",
            None,
            "application/vnd.isotrip.loss-ledger+json",
            loss_records("loss-ledger", 3),
        ),
    ]
}

/// The published documents of a host: the ledgers and report of a transfer, the
/// step digests of a composed path, the replies to commands and the commands.
fn host_evidence() -> [(&'static str, Option<&'static str>, &'static str, FormatSpec); 8] {
    use isotrip_format::MemberLayout::{Compact, Indented};
    [
        (
            "host-contract",
            "application/vnd.isotrip.host-contract+json",
            Compact,
        ),
        (
            "host-projection",
            "application/vnd.isotrip.host-projection+json",
            Compact,
        ),
        (
            "host-realization",
            "application/vnd.isotrip.host-realization+json",
            Compact,
        ),
        (
            "host-report",
            "application/vnd.isotrip.host-report+json",
            Indented { indent: 2 },
        ),
        (
            "host-steps",
            "application/vnd.isotrip.host-steps+json",
            Compact,
        ),
        (
            "host-inspection",
            "application/vnd.isotrip.host-inspection+json",
            Compact,
        ),
        (
            "host-reply",
            "application/vnd.isotrip.host-reply+json",
            Compact,
        ),
        (
            "host-command",
            "application/vnd.isotrip.host-command+json",
            Compact,
        ),
    ]
    .map(|(name, media, layout)| {
        let rules = isotrip_format::EventRules::Members(layout);
        (name, None, media, member_records(name, rules))
    })
}

/// The published control of a transfer. Its edition states the revision that a
/// control record names.
fn host_control() -> (&'static str, Option<&'static str>, &'static str, FormatSpec) {
    let name = "host-control";
    let mut spec = loss_records(name, 0);
    spec.id = "https://isotrip.dev/format/host-control-0.3".into();
    spec.edition = "host-control-0.3".into();
    (
        name,
        None,
        "application/vnd.isotrip.host-control+json",
        spec,
    )
}

/// The published streams of records: named members on lines, and typed items
/// after their length.
fn record_streams() -> [(&'static str, Option<&'static str>, &'static str, FormatSpec); 2] {
    use isotrip_format::{EventRules, MemberLayout, Presence, RecordFraming};
    [
        (
            "record-lines",
            "application/vnd.isotrip.record-lines",
            EventRules::Members(MemberLayout::Compact),
            RecordFraming::Lines,
        ),
        (
            "record-frames",
            "application/vnd.isotrip.record-frames",
            EventRules::Items(Presence::Array),
            RecordFraming::LengthPrefixed,
        ),
    ]
    .map(|(name, media, rules, framing)| {
        let mut spec = events(name, rules);
        if let Storage::Events(binding) = &mut spec.storage {
            binding.framing = Some(framing);
            for steps in [&mut binding.read, &mut binding.write] {
                steps.insert(0, A::FramedRecords);
            }
        }
        (name, None, media, spec)
    })
}

/// The published documents of a table exchange.
fn exchange() -> [(&'static str, Option<&'static str>, &'static str, FormatSpec); 6] {
    [
        (
            "exchange-command",
            "application/vnd.isotrip.exchange-command+json",
        ),
        (
            "exchange-contract",
            "application/vnd.isotrip.exchange-contract+json",
        ),
        (
            "exchange-projection",
            "application/vnd.isotrip.exchange-projection+json",
        ),
        (
            "exchange-realization",
            "application/vnd.isotrip.exchange-realization+json",
        ),
        (
            "exchange-rows",
            "application/vnd.isotrip.exchange-rows+json",
        ),
        (
            "exchange-residual",
            "application/vnd.isotrip.exchange-residual+json",
        ),
    ]
    .map(|(name, media)| (name, None, media, loss_records(name, 0)))
}

#[expect(
    clippy::too_many_lines,
    reason = "The catalog lists each carrier once, in publication order."
)]
fn publication() -> Result<Vec<u8>> {
    let mut store = Store::new();
    let mut carriers = Vec::new();
    for (name, alternate, media, spec) in [
        ("parquet", None, "application/vnd.apache.parquet", pages()?),
        (
            "arrow",
            Some("arrow-ipc"),
            "application/vnd.apache.arrow.stream",
            arrays(),
        ),
        ("bytes", None, "application/octet-stream", octets()),
        ("gzip", Some("gz"), "application/gzip", members()),
        ("itp", None, "application/vnd.isotrip.unit", unit()),
        ("lines", None, "text/plain", lines()),
        ("json", None, "application/json", tree()),
        ("csv", None, "text/csv", matrix()),
        ("markdown", Some("md"), "text/markdown", markdown()),
        ("org", None, "text/org", org()),
        ("mime", Some("eml"), "message/rfc822", parts()),
        (
            "toml",
            None,
            "application/toml",
            documents(
                "toml",
                "purrdf-toml-lossless",
                isotrip_format::DocumentRules::Assignments,
            ),
        ),
        ("yaml", Some("yml"), "application/yaml", stream()),
        ("xml", None, "application/xml", elements()),
        (
            "cbor",
            None,
            "application/cbor",
            events(
                "cbor",
                isotrip_format::EventRules::Items(isotrip_format::Presence::Array),
            ),
        ),
    ]
    .into_iter()
    .chain(losses())
    .chain(exchange())
    .chain(host_evidence())
    .chain([host_control()])
    .chain(record_streams())
    .chain(datasets())
    {
        carriers.push(Registration {
            time: isotrip_format::TimeDisplay::Rfc3339,
            name: name.into(),
            alternate: alternate.map(Into::into),
            token: spec.edition.clone(),
            media: media.into(),
            pin: add(&mut store, &spec)?,
        });
    }
    let transfer = |from: &str, to: &str| Import {
        name: format!("{from}-{to}-1"),
        roots: vec![from.into(), to.into()],
        methods: vec![Method::Intrinsic],
        projection: None,
    };
    let catalog = Catalog {
        language: 1,
        carriers,
        imports: vec![
            transfer("parquet", "arrow"),
            transfer("arrow", "parquet"),
            projection(&mut store)?,
        ],
    };
    let text = matrix().id;
    let writer = catalog
        .carriers
        .iter()
        .find(|entry| entry.pin.id == text)
        .map(|entry| entry.name.clone())
        .ok_or("the catalog registers no text matrix")?;
    let (root, data) = artifact("https://isotrip.dev/catalog/tables", "9", &catalog)?;
    store.insert(root.clone(), data);
    let (unit, data) = artifact("https://isotrip.dev/unit/table", "1", &table(writer))?;
    store.insert(unit.clone(), data);
    let (stated, data) = artifact(
        "https://isotrip.dev/losses/conversion",
        "1",
        &conversion_losses(),
    )?;
    store.insert(stated.clone(), data);
    let distribution = Distribution {
        root,
        store,
        matrix: "arrow".into(),
        table: unit,
        losses: stated,
    };
    let bytes = canonical(&distribution)?;
    if unpack::<Distribution>(&bytes, bytes.len())? != distribution {
        return Err("the distribution did not reopen".into());
    }
    Ok(bytes)
}

fn main() -> Result<()> {
    let path = env::args_os().nth(1).ok_or("expected a new output file")?;
    fs::File::create_new(path)?.write_all(&publication()?)?;
    Ok(())
}

#[test]
fn installed_catalog_matches_the_publisher() -> Result<()> {
    assert_eq!(publication()?, include_bytes!("../tables.cbor").as_slice());
    Ok(())
}
