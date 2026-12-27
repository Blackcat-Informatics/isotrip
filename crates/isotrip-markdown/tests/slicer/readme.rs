// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::anchorless_rows::slice_of;
use crate::common::{GUIDE_ID, integer, model, units, v1};
use crate::leading_indent::parses_whole;
use isotrip_markdown::{Profile, Vocabulary};

// --- the README ------------------------------------------------------------

/// The crate's front page, read from the crate: its emission examples
/// are output of the law, and this is what keeps them so.
const README: &str = include_str!("../fixtures/README.md");

/// The Markdown the README slices in its example.
const README_BOOK: &str = "# The Book\n\n\u{2042} *the crossing*\n\n1. The first verse crosses the socket whole.\n\n\
     2. Two sovereign stars share one trajectory.\n";

/// The concordance the README appends to it.
const README_CONCORDANCE: &str = "\n## Concordance\n\n| Verses | Canon source | Anchors |\n\
                                  |---|---|---|\n| 2 | `atlas/crossing.logic.ttl` | \
                                  `the-crossing` |\n";

/// Every run of exactly 64 lowercase hex digits shortened to its first
/// eight and an ellipsis: the abbreviation the README announces.
fn shorten_digests(text: &str) -> String {
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    let bytes: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let run = bytes[i..].iter().take_while(|c| hex(**c)).count();
        // A 64-digit run is a digest; a shorter or longer one is text.
        if run == 64 && !bytes[..i].last().is_some_and(|c| hex(*c)) {
            out.extend(&bytes[i..i + 8]);
            out.push('\u{2026}');
        } else {
            out.extend(&bytes[i..i + run.max(1)]);
        }
        i += run.max(1);
    }
    out
}

/// The `n`th fenced block of a language in the README, without its
/// fences.
fn readme_block(language: &str, n: usize) -> String {
    README
        .split(&format!("```{language}\n"))
        .skip(1)
        .map(|rest| {
            rest.split_once("```")
                .expect("a closing fence")
                .0
                .to_owned()
        })
        .nth(n)
        .expect("the block")
}

#[test]
fn the_readmes_emission_examples_are_the_claims_the_law_emits() {
    let profile = Profile::new(
        "example-v1",
        1,
        Vocabulary::under("urn:example:doc:").expect("a vocabulary"),
    );
    let verse_two = |text: &str| {
        let claims = slice_of(text, "urn:example:book", &profile).expect("slices");
        let two = *units(&claims)
            .iter()
            .find(|u| integer(u, &profile.vocabulary.verse) == Some(2))
            .expect("verse 2");
        (shorten_digests(&two.turtle), two.subject.clone())
    };

    // The README's own Markdown, sliced, is the README's own claim.
    assert_eq!(
        readme_block("markdown", 0).trim_end(),
        README_BOOK.trim_end()
    );
    let (plain, plain_subject) = verse_two(README_BOOK);
    assert_eq!(plain, readme_block("text", 0));

    // And with the concordance appended: the same node, five lines more.
    assert_eq!(
        readme_block("markdown", 1).trim(),
        README_CONCORDANCE.trim()
    );
    let with_rows = format!("{README_BOOK}{README_CONCORDANCE}");
    let (cited, cited_subject) = verse_two(&with_rows);
    assert_eq!(
        cited_subject, plain_subject,
        "the verse's bytes and span did not move, so its IRI did not either"
    );
    assert_eq!(cited.lines().count(), plain.lines().count() + 5);
    let added: Vec<&str> = cited
        .lines()
        .filter(|line| !plain.lines().any(|kept| kept == *line))
        .collect();
    assert_eq!(added, readme_block("text", 1).lines().collect::<Vec<_>>());
    assert!(
        added.iter().any(|line| line.contains("<<( ")),
        "one of the three is the reified edge"
    );
    parses_whole(&slice_of(&with_rows, "urn:example:book", &profile).expect("slices"));
}

#[test]
fn source_syntax_masks_literal_regions_and_preserves_container_content() {
    use isotrip_markdown::syntax::{BlockKind, InlineKind, SyntaxLimits, syntax};
    let text = "## Real\r\n```text\r\n## Literal\r\n[hidden](hidden.md)\r\n```\r\n<!-- [comment](comment.md) -->\r\n`[code](code.md)` [live](live.md)\r\n> ~~~rust\r\n> let value = 1;\r\n> ~~~\r\n\r\n    [indented](hidden.md)\r\n\r\nα [Unicode](é.md)\r\n";
    let native = syntax(text, SyntaxLimits::unbounded()).unwrap();
    assert_eq!(
        native
            .blocks()
            .iter()
            .filter(|b| matches!(b.kind, BlockKind::Heading { .. }))
            .count(),
        1
    );
    assert_eq!(
        native
            .links()
            .iter()
            .map(|l| l.destination.decoded.as_ref())
            .collect::<Vec<_>>(),
        ["live.md", "é.md"]
    );
    let quoted = native.blocks().iter().find(|b| matches!(b.kind, BlockKind::FencedCode { info, .. } if native.spelling(info) == "rust")).unwrap();
    assert!(matches!(
        native.blocks()[quoted.parent.unwrap()].kind,
        BlockKind::Quote
    ));
    let lines = native.content_lines(quoted);
    assert_eq!(lines.len(), 1);
    assert_eq!(native.spelling(lines[0].content), "let value = 1;");
    assert_eq!(native.spelling(lines[0].newline), "\r\n");
    for prose in native.prose() {
        assert!(
            native
                .inlines()
                .iter()
                .filter(|i| matches!(i.kind, InlineKind::Code | InlineKind::Comment))
                .all(|i| !prose.intersects(i.source))
        );
    }
    let unicode = native.links().last().unwrap().destination.source;
    let position = native.position(unicode.start as usize).unwrap();
    assert_eq!(position.column, 13);
    assert_eq!(native.spelling(unicode), "é.md");
    let profile = v1();
    let model = isotrip_markdown::analyze_syntax(GUIDE_ID, &native, &profile).unwrap();
    assert_eq!(
        model.sections().len(),
        1,
        "the actual slicer consumes masked native headings"
    );
    let tabs = syntax(
        ">\t  code\n\n> ~~~\n>\tinside\n> ~~~\n",
        SyntaxLimits::unbounded(),
    )
    .unwrap();
    assert!(
        tabs.blocks()
            .iter()
            .any(|b| matches!(b.kind, BlockKind::IndentedCode))
    );
    let fence = tabs
        .blocks()
        .iter()
        .find(|b| matches!(b.kind, BlockKind::FencedCode { .. }))
        .unwrap();
    let content = tabs.content_lines(fence);
    assert_eq!(content[0].virtual_spaces, 2);
    assert_eq!(tabs.spelling(content[0].content), "inside");
    let unclosed = syntax("> - ~~~rust\n>   body\n", SyntaxLimits::unbounded()).unwrap();
    assert!(
        unclosed
            .blocks()
            .iter()
            .any(|b| matches!(b.kind, BlockKind::FencedCode { closed: false, .. }))
    );
}

#[test]
fn source_syntax_resolves_decoded_multiline_links_and_refuses_exact_limits() {
    use isotrip_markdown::syntax::{BlockKind, SyntaxError, SyntaxLimits, syntax};
    let text = "[one][STRASSE]\n\n[straße]: <a\\(b\\).md>\n  \"a &amp; title\"\n[next]: other.md\n\n![pic](img.png 'two\nlines') <a disabled href='a&amp;b' src=raw.png>\n";
    let native = syntax(text, SyntaxLimits::unbounded()).unwrap();
    assert_eq!(native.definitions().len(), 2);
    let reference = &native.links()[0];
    assert_eq!(reference.definition, Some(0));
    assert_eq!(reference.destination.decoded, "a(b).md");
    assert_eq!(reference.title.as_ref().unwrap().decoded, "a & title");
    assert!(
        native
            .spelling(native.definitions()[0].source)
            .contains('\n')
    );
    let nested = syntax(
        "[outer [inner](i)](o) ![outer [inner](i)](img)",
        SyntaxLimits::unbounded(),
    )
    .unwrap();
    assert_eq!(
        nested
            .links()
            .iter()
            .map(|l| l.destination.decoded.as_ref())
            .collect::<Vec<_>>(),
        ["i", "i", "img"]
    );
    let setext = syntax("alpha\nbeta\n---\n", SyntaxLimits::unbounded()).unwrap();
    let heading = setext
        .blocks()
        .iter()
        .find_map(|b| match b.kind {
            BlockKind::Heading { text, .. } => Some(text),
            _ => None,
        })
        .unwrap();
    assert_eq!(setext.spelling(heading), "alpha\nbeta");
    let setext_model = isotrip_markdown::analyze_syntax(GUIDE_ID, &setext, &v1()).unwrap();
    assert_eq!(setext_model.sections()[0].heading(), "alpha\nbeta");
    for prefix in ["<div-data>x", "<div:other>x"] {
        let source = format!("{prefix}\n## real\n");
        let native = syntax(&source, SyntaxLimits::unbounded()).unwrap();
        assert!(
            native
                .blocks()
                .iter()
                .any(|b| matches!(b.kind, BlockKind::Heading { .. }))
        );
    }
    let tail = syntax(
        "before <!--\nhidden text\n--> after [live](tail)\n",
        SyntaxLimits::unbounded(),
    )
    .unwrap();
    assert_eq!(tail.links()[0].destination.decoded, "tail");
    let unfinished_inline = syntax("before <!-- [live](x)", SyntaxLimits::unbounded()).unwrap();
    assert_eq!(unfinished_inline.links()[0].destination.decoded, "x");
    for source in [
        "text <?pi [hidden](x)?> [live](y)",
        "text <!NAME [hidden](x)> [live](y)",
        "text <![CDATA[[hidden](x)]]> [live](y)",
    ] {
        let parsed = syntax(source, SyntaxLimits::unbounded()).unwrap();
        assert_eq!(parsed.links().len(), 1);
        assert_eq!(parsed.links()[0].destination.decoded, "y");
        assert!(matches!(
            parsed.inlines()[0].kind,
            isotrip_markdown::syntax::InlineKind::Html { .. }
        ));
    }
    let heading_link = syntax("alpha\n[beta](target)\n---\n", SyntaxLimits::unbounded()).unwrap();
    assert_eq!(heading_link.links()[0].destination.decoded, "target");
    let short_heading = syntax("abc\n-\n", SyntaxLimits::unbounded()).unwrap();
    assert!(
        matches!(short_heading.blocks()[0].kind, BlockKind::Heading { level: 2, text } if short_heading.spelling(text) == "abc")
    );

    assert!(
        tail.prose()
            .iter()
            .any(|s| tail.spelling(*s).contains("after"))
    );
    let raw_labels = syntax(
        "[bar][foo\\!] [a][x\u{a0}y] [b][x y]\n\n[foo!]: /no\n[x y]: /yes\n",
        SyntaxLimits::unbounded(),
    )
    .unwrap();
    assert_eq!(raw_labels.links().len(), 1);
    assert_eq!(raw_labels.links()[0].destination.decoded, "/yes");
    for (source, title, definitions) in [
        ("[foo]: /url\nbar\n===\n[foo]", Some("bar"), 1),
        ("[foo]: /url\n===\n[foo]", None, 1),
        (
            "[foo]: /url\n\n[foo]: /later\nbar\n===\n[foo]",
            Some("bar"),
            2,
        ),
    ] {
        let parsed = syntax(source, SyntaxLimits::unbounded()).unwrap();
        assert_eq!(parsed.definitions().len(), definitions);
        assert_eq!(parsed.links().len(), 1);
        assert_eq!(parsed.links()[0].destination.decoded, "/url");
        let heading = parsed.blocks().iter().find_map(|block| match block.kind {
            BlockKind::Heading { text, .. } => Some(parsed.spelling(text)),
            _ => None,
        });
        assert_eq!(heading, title);
        assert_eq!(
            model(source, &v1()).sections().len(),
            usize::from(title.is_some())
        );
    }
    assert!(purrdf_lex::html::tag("<a\n\n href=x>").is_none());
    assert!(purrdf_lex::html::tag("<a\u{c}href=x>").is_none());
    let single_break = syntax("prefix <a\n href=x> tail", SyntaxLimits::unbounded()).unwrap();
    assert_eq!(single_break.html_attributes().len(), 1);
    for malformed in ["prefix <a\n\n href=x> tail", "prefix <a\u{c}href=x> tail"] {
        assert_eq!(
            syntax(malformed, SyntaxLimits::unbounded())
                .unwrap()
                .html_attributes(),
            []
        );
    }
    let escaped = syntax(
        r"[x](a\&amp;b) [y](a&#92;&amp;b)",
        SyntaxLimits::unbounded(),
    )
    .unwrap();
    assert_eq!(escaped.links()[0].destination.decoded, "a&amp;b");
    assert_eq!(escaped.links()[1].destination.decoded, r"a\&b");
    let attributes = syntax(
        "<a _x=y :x=y x.y=z href='value > text'>",
        SyntaxLimits::unbounded(),
    )
    .unwrap();
    assert_eq!(
        attributes.html_attributes()[0].value.decoded,
        "value > text"
    );
    let malformed = syntax("prefix <a !x=y> suffix", SyntaxLimits::unbounded()).unwrap();
    assert_eq!(malformed.inlines(), []);
    let image = native.links().iter().find(|l| l.image).unwrap();
    assert_eq!(image.title.as_ref().unwrap().decoded, "two\nlines");
    assert_eq!(
        native
            .html_attributes()
            .iter()
            .map(|a| a.value.decoded.as_ref())
            .collect::<Vec<_>>(),
        ["a&b", "raw.png"]
    );
    let mut limits = SyntaxLimits {
        source_bytes: 8,
        link_part_bytes: 4,
        ..SyntaxLimits::unbounded()
    };
    assert!(syntax("[x](abcd)", limits).is_err());
    limits.source_bytes = 9;
    assert_eq!(
        syntax("[x](abcd)", limits).unwrap().links()[0]
            .destination
            .decoded,
        "abcd"
    );
    limits.link_part_bytes = 3;
    assert!(matches!(
        syntax("[x](abcd)", limits),
        Err(SyntaxError::Limit {
            resource: "link part bytes",
            ..
        })
    ));
    let nested = format!("{}x\n", "> ".repeat(64));
    limits = SyntaxLimits {
        containers: 64,
        ..SyntaxLimits::unbounded()
    };
    assert!(syntax(&nested, limits).is_ok());
    limits.containers = 63;
    assert!(matches!(
        syntax(&nested, limits),
        Err(SyntaxError::Limit {
            resource: "containers",
            ..
        })
    ));
    limits = SyntaxLimits {
        work: 0,
        ..SyntaxLimits::unbounded()
    };
    assert!(matches!(
        syntax("α", limits),
        Err(SyntaxError::Limit {
            resource: "work",
            ..
        })
    ));
    limits = SyntaxLimits {
        auxiliary_bytes: 0,
        ..SyntaxLimits::unbounded()
    };
    assert!(matches!(
        syntax("x", limits),
        Err(SyntaxError::Limit {
            resource: "auxiliary bytes",
            ..
        })
    ));
}
