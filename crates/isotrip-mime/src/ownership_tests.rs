// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Repeated access must use the analyzed owner rather than parse its source again.

use std::cell::Cell;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};

use crate::{Limits, Profile, SourceDocument, Vocabulary, analyze, project};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

thread_local! {
    static ANALYSIS_WORK: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

pub(crate) fn record_analysis(source_bytes: usize) {
    ANALYSIS_WORK.with(|work| {
        let (calls, bytes) = work.get();
        work.set((calls + 1, bytes + source_bytes));
    });
}

fn take_work() -> (usize, usize) {
    ANALYSIS_WORK.with(|work| work.replace((0, 0)))
}

pub(crate) fn profile() -> Profile {
    Profile::new(
        "original",
        Vocabulary::under("https://example.org/mime#").unwrap(),
        Limits {
            source_bytes: None,
            line_bytes: None,
            headers: None,
            parts: None,
            depth: None,
        },
    )
    .unwrap()
}

#[test]
fn repeated_part_access_and_projection_reuse_analyzed_source() {
    const ATTACHMENTS: usize = 32;
    let profile = profile();
    let mut bytes = b"Content-Type: multipart/mixed; boundary=x\r\n\r\n".to_vec();
    for _ in 0..ATTACHMENTS {
        bytes.extend_from_slice(
            b"--x\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n=41=00=FF\r\n",
        );
    }
    bytes.extend_from_slice(b"--x--\r\n");

    let _ = take_work();
    let window = CurrentThreadWindow::open();
    let document = analyze(
        SourceDocument {
            id: "urn:example:message",
            bytes: &bytes,
        },
        &profile,
    )
    .unwrap();
    let construction = window.close();
    assert_eq!(take_work(), (1, bytes.len()));
    assert_eq!(document.parts().len(), ATTACHMENTS + 1);

    let window = CurrentThreadWindow::open();
    for part in 1..=ATTACHMENTS {
        assert_eq!(document.decoded_attachment(part).unwrap().bytes, b"A\0\xff");
        let cover = document.part_cover(part).unwrap();
        assert_eq!(
            cover.reconstruct().unwrap(),
            &bytes[document.parts()[part].span.clone()]
        );
    }
    let extraction = window.close();
    assert_eq!(
        take_work(),
        (0, 0),
        "part access reanalyzed the whole message, {construction:?}, {extraction:?}"
    );

    let window = CurrentThreadWindow::open();
    let graph = project(&document, &profile).unwrap();
    let projection = window.close();
    assert!(graph.quads().next().is_some());
    assert_eq!(
        take_work(),
        (0, 0),
        "projection reanalyzed the whole message, {projection:?}"
    );
}

#[test]
fn transfer_allocation_tracks_outputs_rather_than_escape_density() {
    let profile = profile();
    for count in [32, 8192] {
        for (name, encoding, unit, decoded) in [
            (
                "sparse",
                "quoted-printable",
                b"AAAAAAAAAAAAAAA=41".as_slice(),
                b"AAAAAAAAAAAAAAAA".as_slice(),
            ),
            (
                "dense",
                "quoted-printable",
                b"=41".as_slice(),
                b"A".as_slice(),
            ),
            (
                "whitespace",
                "base64",
                b"Y \tW\r\nJj!?".as_slice(),
                b"abc".as_slice(),
            ),
            (
                "binary",
                "binary",
                b"\0\xff\n\r".as_slice(),
                b"\0\xff\n\r".as_slice(),
            ),
        ] {
            let mut source = format!("Content-Transfer-Encoding: {encoding}\r\n\r\n").into_bytes();
            source.extend(unit.repeat(count));
            let expected = decoded.repeat(count);
            let window = CurrentThreadWindow::open();
            let document = analyze(
                SourceDocument {
                    id: "urn:example:transfer",
                    bytes: &source,
                },
                &profile,
            )
            .unwrap();
            let analysis = window.close();
            assert_eq!(document.problems(), []);
            let window = CurrentThreadWindow::open();
            document.tree.visit(0, |_| {}).unwrap();
            let validation = window.close();
            assert_eq!(
                validation,
                Measurement::default(),
                "validation retained decoded output"
            );
            let window = CurrentThreadWindow::open();
            let attachment = document.decoded_attachment(0).unwrap();
            let extraction = window.close();
            assert_eq!(attachment.bytes, expected);
            assert!(
                extraction.allocations <= 2,
                "{name} added allocations, {analysis:?}, {extraction:?}"
            );
            assert!(extraction.requested_bytes <= 2 * u64::try_from(expected.len()).unwrap());
            let window = CurrentThreadWindow::open();
            let digest = document.decoded_digest(0).unwrap();
            let digest_work = window.close();
            assert_eq!(digest, attachment.digest);
            assert_eq!(
                digest_work,
                Measurement::default(),
                "digest retained decoded output"
            );
        }
    }
}

/// Validation and digests borrow a declaration they refuse.
#[test]
fn an_unsupported_declaration_is_refused_without_a_copy() {
    let profile = profile();
    let unknown = analyze(
        SourceDocument {
            id: "urn:example:unknown",
            bytes: b"Content-Transfer-Encoding:X-Unknown\r\n\r\nbody",
        },
        &profile,
    )
    .unwrap();
    let window = CurrentThreadWindow::open();
    let rejected = unknown.decoded_digest(0).unwrap_err();
    assert_eq!(window.close(), Measurement::default());
    assert!(matches!(
        rejected,
        isotrip_parts::DecodeError::Unsupported(_)
    ));
    assert!(
        unknown
            .problems()
            .iter()
            .any(|problem| problem.kind == crate::ProblemKind::InvalidTransferEncoding)
    );
}

#[test]
fn transfer_failures_discard_partial_payloads_and_digests_at_original_offsets() {
    use crate::{MimeError, TransferEncoding as Encoding};
    let profile = profile();
    for (encoding, body, at, reason) in [
        (
            Encoding::QuotedPrintable,
            b"ok=41=Z0".as_slice(),
            5,
            "invalid quoted-printable hexadecimal escape",
        ),
        (
            Encoding::QuotedPrintable,
            b"ok=\xff0",
            2,
            "non-ASCII quoted-printable escape",
        ),
        (
            Encoding::QuotedPrintable,
            b"x=",
            1,
            "truncated quoted-printable escape",
        ),
        (
            Encoding::QuotedPrintable,
            b"x\n",
            1,
            "illegal unencoded quoted-printable byte or bare line ending",
        ),
        (
            Encoding::Base64,
            b"YWJjAR==",
            0,
            "malformed base64 groups or padding",
        ),
        (
            Encoding::Base64,
            b"YWJjZg==AAAA",
            0,
            "malformed base64 groups or padding",
        ),
    ] {
        let mut source =
            format!("Content-Transfer-Encoding: {}\r\n\r\n", encoding.name()).into_bytes();
        source.extend_from_slice(body);
        let document = analyze(
            SourceDocument {
                id: "urn:example:transfer",
                bytes: &source,
            },
            &profile,
        )
        .unwrap();
        for failure in [
            document.decoded_attachment(0).map(|_| ()),
            document.decoded_digest(0).map(|_| ()).map_err(|error| {
                let (at, cause) = error.retain(document.parts()[0].body.start);
                MimeError::Transfer { part: 0, at, cause }
            }),
        ] {
            match failure.unwrap_err() {
                MimeError::Transfer {
                    at: actual, cause, ..
                } => assert_eq!(
                    (actual, cause.reason()),
                    (document.parts()[0].body.start + at, reason)
                ),
                other => panic!("unexpected transfer failure: {other}"),
            }
        }
    }
}

#[test]
fn quoted_printable_joins_soft_breaks_and_discards_trailing_space() {
    let profile = profile();
    for (body, decoded) in [
        (b"a=62=\r\nc \t\r\nx \t".as_slice(), b"abc\r\nx".as_slice()),
        (b"=3d=5F", b"=_"),
    ] {
        let mut bytes = b"Content-Transfer-Encoding: quoted-printable\r\n\r\n".to_vec();
        bytes.extend_from_slice(body);
        let document = analyze(
            SourceDocument {
                id: "urn:example:transfer",
                bytes: &bytes,
            },
            &profile,
        )
        .unwrap();
        assert_eq!(document.decoded_attachment(0).unwrap().bytes, decoded);
    }
}

/// A transfer refusal owns the declaration it refuses and exposes the decoder's
/// own failure as its source, after the message is gone.
#[test]
fn transfer_refusals_keep_the_original_token_and_the_native_cause() {
    use crate::{MimeError, TransferFailure as Failure};
    use std::error::Error as _;
    let profile = profile();
    let refuse = |bytes: &[u8]| {
        let source = SourceDocument {
            id: "urn:example:mail",
            bytes,
        };
        let refused = analyze(source, &profile)
            .unwrap()
            .decoded_attachment(0)
            .unwrap_err();
        assert!(refused.source().unwrap().is::<Failure>());
        match refused {
            MimeError::Transfer { part: 0, cause, .. } => cause,
            other => panic!("unexpected transfer failure: {other}"),
        }
    };
    let quoted = |body: &[u8]| {
        refuse(&[b"Content-Transfer-Encoding: quoted-printable\r\n\r\n", body].concat())
    };
    let hex = quoted(b"=ZZ");
    assert!(matches!(hex, Failure::Hex(_)) && hex.source().is_some());
    let utf8 = quoted(b"=\xffA");
    assert!(matches!(utf8, Failure::Utf8(_)) && utf8.source().is_some());
    assert!(matches!(quoted(b"a=4"), Failure::Truncated(1)));
    assert!(matches!(
        refuse(b"Content-Transfer-Encoding: base64\r\n\r\nA"),
        Failure::Base64(_)
    ));
    // An unsupported token keeps its case without its comments. A malformed
    // declaration has no token, so its whole unfolded value is kept.
    for (source, kept) in [
        (
            b"Content-Transfer-Encoding: (comment) X-Unknown\r\n\t(end)\r\n\r\nx".as_slice(),
            b"X-Unknown".as_slice(),
        ),
        (
            b"Content-Transfer-Encoding: X-Unknown extra\r\n\r\nx",
            b" X-Unknown extra",
        ),
    ] {
        assert!(matches!(refuse(source), Failure::Unknown(token) if token == kept));
    }
}

/// A profile refusal carries the operands the caller supplied.
#[test]
fn profile_refusals_keep_the_caller_operands() {
    use crate::MimeError;
    let selected = profile();
    assert!(matches!(
        Vocabulary::under("https://example.org/mime"),
        Err(MimeError::Namespace(base)) if base == "https://example.org/mime"
    ));
    assert!(matches!(
        selected.vocabulary().term("Missing"),
        Err(MimeError::UnknownTerm(local)) if local == "Missing"
    ));
    let limited = |headers| {
        let limits = Limits {
            headers: Some(headers),
            ..Limits {
                source_bytes: None,
                line_bytes: None,
                headers: None,
                parts: None,
                depth: None,
            }
        };
        Profile::new("limited", selected.vocabulary().clone(), limits).unwrap()
    };
    assert!(matches!(
        Profile::new(
            "",
            selected.vocabulary().clone(),
            Limits {
                source_bytes: None,
                line_bytes: None,
                headers: None,
                parts: None,
                depth: None
            }
        ),
        Err(MimeError::EmptyProfile)
    ));
    let source = SourceDocument {
        id: "urn:example:message",
        bytes: b"A: 1\r\nB: 2\r\n\r\n",
    };
    assert!(matches!(
        analyze(source, &limited(1)),
        Err(MimeError::Limit {
            resource: "headers",
            limit: 1,
            actual: 2
        })
    ));
    let other = limited(2);
    let document = analyze(source, &other).unwrap();
    assert!(matches!(
        project(&document, &selected),
        Err(MimeError::ProfileMismatch { expected, actual })
            if expected == selected.identity() && actual == other.identity()
    ));
}

/// Renders a structured error as its code and fields, with each nested cause
/// in parentheses. A letter marks the kind of a number, text or IRI.
struct Shape(String);

impl<'error> purrdf_hash::error::ErrorVisitor<'error> for Shape {
    fn variant(&mut self, code: &'static str) {
        self.0.push_str(code);
    }

    fn value(&mut self, name: Option<&'static str>, value: purrdf_hash::error::ErrorValue<'error>) {
        use purrdf_hash::error::ErrorValue as Value;
        use std::fmt::Write as _;
        write!(self.0, " {}=", name.unwrap_or("-")).unwrap();
        match value {
            Value::Unsigned(number) => write!(self.0, "u{number}").unwrap(),
            Value::ByteCount(number) => write!(self.0, "b{number}").unwrap(),
            Value::Text(text) => write!(self.0, "t{text:?}").unwrap(),
            Value::Iri(iri) => write!(self.0, "i{iri:?}").unwrap(),
            Value::Bytes(bytes) => {
                write!(self.0, "{:?}", bytes.escape_ascii().to_string()).unwrap();
            }
            Value::Cause(inner) => {
                self.0.push('(');
                inner.visit(self);
                self.0.push(')');
            }
            _ => self.0.push('?'),
        }
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}

    fn end_list(&mut self) {}

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}

    fn end_record(&mut self) {}
}

fn shape(error: &dyn purrdf_hash::error::StructuredError) -> String {
    let mut shape = Shape(String::new());
    error.visit(&mut shape);
    shape.0
}

/// Refusals report stable codes and typed fields without rendering a message.
#[test]
fn refusals_report_their_codes_and_fields() {
    let profile = profile();
    let refuse = |bytes: &[u8]| {
        let source = SourceDocument {
            id: "urn:example:mail",
            bytes,
        };
        let refused = analyze(source, &profile)
            .unwrap()
            .decoded_attachment(0)
            .unwrap_err();
        shape(&refused)
    };
    // The decoder's own refusal follows its code with fields of its own.
    assert!(
        refuse(b"Content-Transfer-Encoding: base64\r\n\r\nY===").starts_with(
            "mime-transfer part=u0 at=b37 reason=t\"malformed base64 groups or padding\" \
             cause=(mime-transfer-base64 cause=(base64-misplaced-padding offset=b1))"
        )
    );
    assert!(
        refuse(b"Content-Transfer-Encoding: quoted-printable\r\n\r\n=ZZ")
            .contains("cause=(mime-transfer-hex cause=(hex-invalid-digit")
    );
    // The offset in the refusal is that of the digit within its pair.
    assert!(
        refuse(b"Content-Transfer-Encoding: quoted-printable\r\n\r\nab=AZ")
            .ends_with("cause=(mime-transfer-hex cause=(hex-invalid-digit offset=b1 byte=u90))")
    );
    assert!(
        refuse(b"Content-Transfer-Encoding: quoted-printable\r\n\r\n=\xffA")
            .contains("cause=(mime-transfer-utf8 cause=(std-utf8")
    );
    assert!(
        refuse(b"Content-Transfer-Encoding: X-Unknown\r\n\r\nx")
            .ends_with("cause=(mime-transfer-unknown token=\"X-Unknown\")")
    );
    assert_eq!(
        shape(&Vocabulary::under("https://example.org/mime").unwrap_err()),
        "mime-profile-namespace base=i\"https://example.org/mime\""
    );
    assert_eq!(
        shape(&profile.vocabulary().term("Missing").unwrap_err()),
        "mime-profile-term local=t\"Missing\""
    );
}
