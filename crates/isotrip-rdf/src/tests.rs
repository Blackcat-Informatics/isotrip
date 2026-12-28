// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native adapter boundary and independently reproducible §N.3 witnesses.

use isotrip_model::{Side, datasets_equal};
use purrdf_core::term_fixture::BudgetedView;
use purrdf_core::{
    CanonicalizationControl, DatasetView, GraphMatch, PackBuilder, PackView, QuadIds,
    RdfStoreCapabilities, SearchPolicy, TermId, TermRef, TermValue, TripleDatasetBuilder,
    ViewOperationStatus,
};
use std::cell::Cell;
use std::convert::Infallible;

use super::*;

const MODEL: Limits = Limits {
    items: 512,
    bytes: 16_384,
};
const LIMITS: RdfLimits = RdfLimits {
    input: 8192,
    output: 8192,
    parser_memory: 2_097_152,
    parser_work: 1_000_000,
    model: MODEL,
    comparison: ComparisonLimits {
        input: MODEL,
        label_bytes: 65_536,
        credit: 1_000_000,
    },
};

fn grammar(name: &str) -> &'static Binding {
    installed()
        .iter()
        .find(|b| b.alias().recognizes(name))
        .expect("published grammar")
}
fn source<'a>(syntax: &'a Binding, text: &'a str) -> Source<'a> {
    Source {
        syntax,
        bytes: text.as_bytes(),
        base: None,
    }
}

macro_rules! witness {
    ($suffix:literal) => {
        (
            grammar($suffix),
            include_str!(concat!("../../../vectors/rdf/1.0.0/source.", $suffix)),
            include_str!(concat!("../../../vectors/rdf/1.0.0/target.", $suffix)),
        )
    };
}

#[test]
fn independent_native_documents_preserve_direction_and_quoted_graph_scope() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    for (syntax, input, output) in [
        witness!("ttl"),
        witness!("trig"),
        witness!("nt"),
        witness!("nq"),
    ] {
        let data = adapter
            .read(source(syntax, input))
            .expect("independent input");
        let emitted = adapter.write(&data, syntax).expect("staged output");
        // Pin only the actual artifacts exercised by the separate native reader.
        assert_eq!(str::from_utf8(&emitted).expect("text"), output);
        let invalid = input.replace("--rtl", "--down");
        assert!(adapter.read(source(syntax, &invalid)).is_err());
        let changed = output.replace("--rtl", "--ltr");
        let different = adapter.read(source(syntax, &changed)).expect("valid edit");
        assert!(!datasets_equal(&data, &different, LIMITS.comparison, &stop).expect("verdict"));
        let short = Adapter {
            limits: RdfLimits {
                output: emitted.len() - 1,
                ..LIMITS
            },
            stop: &stop,
        };
        assert!(matches!(
            short.write(&data, syntax),
            Err(Error::Interrupted(Interrupt::Bytes))
        ));
    }
}

/// Each blank node is written under its Archive key, so two sources that
/// differ only in their blank labels write the same bytes in every target,
/// and no source label reaches the output.
#[test]
fn written_blank_labels_do_not_depend_on_source_labels() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let texts = [
        r#"_:z <urn:p> _:a . _:a <urn:q> <<( _:z <urn:p> "7"^^<urn:t> )>> ."#,
        r#"_:a <urn:p> _:z . _:z <urn:q> <<( _:a <urn:p> "7"^^<urn:t> )>> ."#,
    ];
    for target in [
        grammar("trig"),
        grammar("ttl"),
        grammar("nq"),
        grammar("nt"),
    ] {
        let [first, second] = texts.map(|text| {
            let data = adapter
                .read(source(grammar("trig"), text))
                .expect("fixture");
            adapter.write(&data, target).expect("written")
        });
        assert_eq!(first, second, "{target:?}");
        let text = String::from_utf8(first).expect("text");
        assert!(!text.contains("_:a") && !text.contains("_:z"), "{text}");
    }
}

#[test]
fn named_graph_and_empty_graph_require_different_target_capabilities() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let input = source(
        grammar("trig"),
        "_:a {} _:b { _:a <urn:p> <<( _:b <urn:q> _:a )>> . }",
    );
    let data = adapter.read(input).expect("two named graphs");
    assert_eq!(data.named_graphs().count(), 2);
    adapter
        .write(&data, grammar("trig"))
        .expect("empty declaration retained");
    for target in [grammar("ttl"), grammar("nt")] {
        assert!(matches!(
            adapter.write(&data, target),
            Err(Error::Graphs {
                feature: "named-graph",
                count: 2
            })
        ));
    }
    assert!(matches!(
        adapter.write(&data, grammar("nq")),
        Err(Error::Graphs {
            feature: "empty-named-graph",
            count: 1
        })
    ));
    let occupied = source(
        grammar("trig"),
        r#"
        _:a { _:a <urn:p> <<( _:b <urn:q> <<( _:a <urn:p> "007"^^<urn:type> )>> )>> . }
        _:b { _:a <urn:p> "7"^^<urn:type> . }
    "#,
    );
    let result = adapter
        .transcode(occupied, grammar("nq"))
        .expect("shared blanks across graphs");
    assert_eq!(
        result.exclusions,
        [Exclusion::SourceBytes(occupied.bytes.len())]
    );
    let restored = adapter
        .transcode(
            Source {
                syntax: grammar("nq"),
                bytes: &result.value,
                base: None,
            },
            grammar("trig"),
        )
        .expect("reopen returned document");
    let original = adapter.read(occupied).expect("original");
    let final_data = adapter
        .read(Source {
            syntax: grammar("trig"),
            bytes: &restored.value,
            base: None,
        })
        .expect("final");
    assert!(datasets_equal(&original, &final_data, LIMITS.comparison, &stop).expect("verdict"));
}

#[test]
fn opaque_capture_preserves_exact_source_and_view_exclusions() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let mut doc = source(grammar("ttl"), "# spelling\r\n<s> <urn:p> \"dog\"@EN .\r\n");
    assert!(adapter.read(doc).is_err());
    doc.base = Some("relative");
    assert!(matches!(adapter.read(doc), Err(Error::Base(_))));
    doc.base = Some("https://example.org/");
    assert!(matches!(
        adapter.import(doc, Some("text/turtle; charset=utf8")),
        Err(Error::Unit(UnitError::Profile { .. }))
    ));
    let plain = adapter.import(doc, None).expect("import");
    assert_eq!(plain.exclusions, [Exclusion::SourceBytes(doc.bytes.len())]);
    assert_eq!(plain.value.assets(), []);
    let captured = adapter.import(doc, Some("text/turtle")).expect("capture");
    assert_eq!(captured.exclusions, [] as [Exclusion; 0]);
    let asset = captured.value.asset(1).expect("one source");
    assert_eq!(
        (asset.profile, asset.media.as_str(), asset.source.as_slice()),
        (0, "text/turtle", doc.bytes)
    );
    let explicit = adapter
        .export(&captured.value, View::Explicit, grammar("nt"))
        .expect("overlay");
    assert_eq!(
        explicit.exclusions,
        [Exclusion::View(View::Expanded), Exclusion::Assets(1)]
    );
    assert_eq!(
        explicit.value,
        b"<https://example.org/s> <urn:p> \"dog\"@en .\n"
    );
    let expanded = adapter
        .export(&captured.value, View::Expanded, grammar("nq"))
        .expect("generated graph");
    assert_eq!(
        expanded.exclusions,
        [Exclusion::View(View::Explicit), Exclusion::Assets(1)]
    );
    assert!(matches!(
        adapter.export(&captured.value, View::Expanded, grammar("ttl")),
        Err(Error::Graphs { .. })
    ));
    for syntax in [grammar("nt"), grammar("nq")] {
        let line = Source {
            syntax,
            base: doc.base,
            bytes: b"<s> <urn:p> <urn:o> .",
        };
        assert!(matches!(adapter.read(line), Err(Error::Syntax(_))));
        adapter
            .read(Source {
                bytes: b"<urn:s> <urn:p> <urn:o> .",
                ..line
            })
            .expect("absolute despite caller base");
    }
}

#[test]
fn shared_assertions_spend_one_quad_across_statement_layers() {
    use isotrip_format::{Amounts, Quantity};
    let stop = Cancellation::default();
    let adapter = LIMITS.adapter(&stop);
    let mut b = RdfDatasetBuilder::new();
    let s = b.intern_iri("urn:s").expect("subject");
    let p = b.intern_iri("urn:p").expect("predicate");
    let reifies = b
        .intern_iri(purrdf_iri::vocab::rdf::REIFIES)
        .expect("reifies");
    let triple = b.intern_triple(s, p, s).expect("triple");
    b.push_quad(s, reifies, triple, None).expect("ordinary");
    b.push_reifier_in_graph(s, triple, None).expect("reifier");
    b.push_quad(s, p, s, None).expect("ordinary");
    b.push_annotation_in_graph(s, p, s, None)
        .expect("annotation");
    let data = b.freeze().expect("overlap");
    let mut bindings = [grammar("trig").clone()];
    for n in [2, 1] {
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Quads, n);
        Binding::constrain(&mut bindings, limits);
        let result = adapter.admit(data.as_ref(), Some(&bindings[0]));
        if n == 2 {
            result.expect("two distinct assertions");
        } else {
            assert!(matches!(result, Err(Error::Interrupted(Interrupt::Items))));
        }
    }
}

#[test]
fn dataset_permissions_apply_to_bases_capture_graph_declarations_and_reopening() {
    use isotrip_format::{Algorithm, Amounts, Quantity};
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let mut host = registry();
    for op in [
        Algorithm::DocumentBase,
        Algorithm::GraphName,
        Algorithm::RetainSource,
    ] {
        host.remove(op);
    }
    let mut selected = bindings(&host, &[], Amounts::PORTABLE).expect("available grammars");
    let line = selected
        .iter()
        .find(|b| b.alias().recognizes("nt"))
        .expect("line grammar");
    let doc = source(line, "<urn:s> <urn:p> <urn:o> .");
    assert!(matches!(
        adapter.read(Source {
            base: Some("https://example.org/"),
            ..doc
        }),
        Err(Error::Registration(Code::Capability))
    ));
    assert!(matches!(
        adapter.import(doc, Some("application/n-triples")),
        Err(Error::Registration(Code::Capability))
    ));
    let dataset = selected
        .iter()
        .find(|b| b.alias().recognizes("trig"))
        .expect("dataset grammar");
    assert!(matches!(
        adapter.read(source(dataset, "<urn:g> {}")),
        Err(Error::Registration(Code::Capability))
    ));
    let data = adapter.read(doc).expect("plain statements");
    let mut limits = Amounts::PORTABLE;
    limits.set(Quantity::Input, 0);
    Binding::constrain(&mut selected, limits);
    let target = &selected[0];
    let bytes = adapter.write(&data, target).expect("product budget");
    assert!(
        adapter
            .read(Source {
                bytes: &bytes,
                syntax: target,
                base: None
            })
            .is_err()
    );
    adapter.reopen(target, &bytes).expect("verification budget");
}

#[test]
fn stop_limits_and_bad_terms_refuse_the_whole_document() {
    let stop = Cancellation::default();
    let input = source(grammar("trig"), r#"<urn:s> <urn:p> "cat"@fr ."#);
    let parse = |limits| {
        Adapter {
            limits,
            stop: &stop,
        }
        .read(input)
    };
    assert!(matches!(
        parse(RdfLimits { input: 3, ..LIMITS }),
        Err(Error::Interrupted(Interrupt::Bytes))
    ));
    assert!(matches!(
        parse(RdfLimits {
            parser_memory: 1,
            ..LIMITS
        }),
        Err(Error::Storage(_))
    ));
    assert!(matches!(
        parse(RdfLimits {
            parser_work: 0,
            ..LIMITS
        }),
        Err(Error::Interrupted(Interrupt::Items))
    ));
    assert!(matches!(
        parse(RdfLimits {
            model: Limits { items: 1, ..MODEL },
            ..LIMITS
        }),
        Err(Error::Interrupted(Interrupt::Items))
    ));
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    assert!(matches!(
        adapter.read(Source {
            bytes: &[0xff],
            ..input
        }),
        Err(Error::Utf8(_))
    ));
    assert!(
        adapter
            .read(source(grammar("trig"), r#"<urn:s> <urn:p> "cat"@fr-a ."#))
            .is_err()
    );
    let data = parse(LIMITS).expect("within budget");
    stop.cancel();
    assert!(matches!(
        parse(LIMITS),
        Err(Error::Interrupted(Interrupt::Cancelled))
    ));
    assert!(matches!(
        adapter.write(&data, grammar("ttl")),
        Err(Error::Interrupted(Interrupt::Cancelled))
    ));
}

/// A view that ends early after admission, a refused output sink and a
/// cancellation each return an error and no bytes, and no frozen dataset.
#[test]
fn late_view_failure_refused_sink_and_cancellation_publish_nothing() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let data = adapter
        .read(source(
            grammar("trig"),
            r#"<urn:empty> {} <urn:g> { <urn:s> <urn:p> "o"@en--ltr . } <urn:s> <urn:p> <urn:o> ."#,
        ))
        .expect("fixture");
    let rows = data.quads().count();
    // Admission reads every row; the next pass finds the view exhausted.
    let late = || BudgetedView::new(Arc::clone(&data), rows);
    assert!(matches!(
        adapter.write(&late(), grammar("trig")),
        Err(Error::Read {
            checkpoint: Some(DrainCheckpoint::After),
            ..
        })
    ));
    assert!(matches!(
        adapter.freeze(&late()),
        Err(Error::Read {
            checkpoint: Some(DrainCheckpoint::After),
            ..
        })
    ));
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let packed = PackBuilder::build_bytes(&data, &mut control).expect("pack");
    let pack = PackView::from_bytes(&packed).expect("open pack");
    let emitted = adapter.write(&pack, grammar("trig")).expect("pack view");
    let short = Adapter {
        limits: RdfLimits {
            output: emitted.len() - 1,
            ..LIMITS
        },
        stop: &stop,
    };
    assert!(matches!(
        short.write(&pack, grammar("trig")),
        Err(Error::Interrupted(Interrupt::Bytes))
    ));
    stop.cancel();
    assert!(matches!(
        adapter.write(&pack, grammar("trig")),
        Err(Error::Interrupted(Interrupt::Cancelled))
    ));
}

/// A dataset that cancels `stop` when a read reaches row `at`, counted over
/// every row and declaration that any read yields, and counts the reads that
/// follow the one that cancels.
struct Cancelling<'a> {
    data: Arc<RdfDataset>,
    at: Cell<usize>,
    stop: &'a Cancellation,
    after: Cell<usize>,
}

impl Cancelling<'_> {
    fn tick<T>(&self, item: T) -> T {
        match self.at.get().checked_sub(1) {
            Some(at) => self.at.set(at),
            None if self.stop.requested() => self.after.set(self.after.get() + 1),
            None => self.stop.cancel(),
        }
        item
    }
}

impl DatasetView for Cancelling<'_> {
    type Id = TermId;
    type ReadError = Infallible;
    type TermGuard<'g>
        = TermRef<'g, TermId>
    where
        Self: 'g;
    type ProbePlan = ();

    fn quads(&self) -> impl Iterator<Item = QuadIds> + '_ {
        DatasetView::quads(self.data.as_ref()).map(|row| self.tick(row))
    }

    fn reifier_quads(&self) -> impl Iterator<Item = QuadIds> + '_ {
        DatasetView::reifier_quads(self.data.as_ref()).map(|row| self.tick(row))
    }

    fn annotation_quads(&self) -> impl Iterator<Item = QuadIds> + '_ {
        DatasetView::annotation_quads(self.data.as_ref()).map(|row| self.tick(row))
    }

    fn named_graphs(&self) -> impl Iterator<Item = TermId> + '_ {
        DatasetView::named_graphs(self.data.as_ref()).map(|graph| self.tick(graph))
    }

    fn resolve(&self, id: TermId) -> Result<TermRef<'_, TermId>, Infallible> {
        DatasetView::resolve(self.data.as_ref(), id)
    }

    fn term_id_by_value(&self, value: &TermValue) -> Result<Option<TermId>, Infallible> {
        DatasetView::term_id_by_value(self.data.as_ref(), value)
    }

    fn capabilities(&self) -> RdfStoreCapabilities {
        DatasetView::capabilities(self.data.as_ref())
    }

    fn probe_plan(&self, _s: bool, _p: bool, _o: bool, _g: GraphMatch) {}

    fn quads_for_pattern_with_plan(
        &self,
        _plan: &(),
        s: Option<TermId>,
        p: Option<TermId>,
        o: Option<TermId>,
        g: GraphMatch,
    ) -> impl Iterator<Item = QuadIds> + '_ {
        DatasetView::quads_for_pattern(self.data.as_ref(), s, p, o, g)
    }

    fn term_count(&self) -> u64 {
        DatasetView::term_count(self.data.as_ref())
    }
}

impl FallibleDatasetView for Cancelling<'_> {
    type Error = Infallible;
    type Evidence = ();

    fn operation_status(&self) -> ViewOperationStatus<Infallible, ()> {
        ViewOperationStatus::Ready { evidence: () }
    }
}

/// A cancellation that arrives while the admission, the listing of statement
/// rows, the numbering of the blank nodes, the serializer or the comparison
/// reads the view returns a cancellation and no bytes. The admission, the
/// listing and the numbering read no row after the one that cancels. The
/// serializer and the comparison of `PurRDF` poll the signal on their own
/// schedule, and stop within one pass over the view.
#[test]
fn cancellation_in_each_read_phase_returns_no_bytes() {
    let fixture = Cancellation::default();
    let data = Adapter {
        limits: LIMITS,
        stop: &fixture,
    }
    .read(source(
        grammar("trig"),
        r#"<urn:empty> {} <urn:g> { _:b <urn:p> "o"@en ~ <urn:r> {| <urn:q> _:b |} . }"#,
    ))
    .expect("fixture");
    // The rows and declarations a write reads, and whether it was cancelled.
    let write = |at: usize| {
        let stop = Cancellation::default();
        let view = Cancelling {
            data: Arc::clone(&data),
            at: Cell::new(at),
            stop: &stop,
            after: Cell::new(0),
        };
        let written = Adapter {
            limits: LIMITS,
            stop: &stop,
        }
        .write(&view, grammar("trig"));
        let cancelled = stop.check().is_err();
        (written, at - view.at.get(), view.after.get(), cancelled)
    };
    // Admission reads every row and declaration first, the listing of
    // statement rows reads every row, and the numbering of the blank nodes
    // reads every row and declaration. The serializer reads next, and the
    // comparison reads every row and declaration last.
    let rows = DatasetView::quads(data.as_ref()).count()
        + DatasetView::reifier_quads(data.as_ref()).count()
        + DatasetView::annotation_quads(data.as_ref()).count();
    let whole = rows + DatasetView::named_graphs(data.as_ref()).count();
    let serialization = 2 * whole + rows;
    let (written, reads, _, cancelled) = write(usize::MAX);
    assert!(
        written.is_ok() && !cancelled,
        "an uncancelled write succeeds"
    );
    assert!(reads > serialization + whole, "{reads} reads of {whole}");
    for (phase, at, most) in [
        ("admission", 0, 0),
        ("statement rows", whole, 0),
        ("numbering", whole + rows, 0),
        ("serialization", serialization, whole - 1),
        ("comparison", reads - whole, whole - 1),
    ] {
        let (written, _, after, cancelled) = write(at);
        assert!(cancelled, "{phase}");
        assert!(
            after <= most,
            "{phase}: {after} reads follow the cancellation"
        );
        assert!(
            matches!(
                written,
                Err(Error::Interrupted(Interrupt::Cancelled)
                    | Error::Comparison(ComparisonError::Interrupted(Interrupt::Cancelled)))
            ),
            "{phase}: {written:?}"
        );
    }
}

/// A view that cannot enumerate its graph declarations is refused before an
/// equality claim, while the same triple in a dataset is written.
#[test]
fn a_view_without_graph_declarations_is_refused() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let mut builder = TripleDatasetBuilder::default();
    let s = builder.intern_iri("urn:s").expect("subject");
    let p = builder.intern_iri("urn:p").expect("predicate");
    builder.push_triple(s, p, s).expect("triple");
    let triples = builder.freeze().expect("triples");
    let view = triples.read().expect("read session");
    assert!(matches!(
        adapter.write(&view, grammar("nt")),
        Err(Error::Comparison(ComparisonError::GraphsUnavailable(
            Side::Left
        )))
    ));
    assert!(matches!(
        adapter.freeze(&view),
        Err(Error::Comparison(ComparisonError::GraphsUnavailable(
            Side::Left
        )))
    ));
    let data = adapter
        .read(source(grammar("nt"), "<urn:s> <urn:p> <urn:s> .\n"))
        .expect("dataset");
    adapter
        .write(&data, grammar("nt"))
        .expect("declarations enumerable");
}
