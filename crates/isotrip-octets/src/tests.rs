// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every case runs an entry function over a plan that a registry compiled from
//! a definition, as a caller does.

use crate::members::STEP;
use crate::{Error, read_lines, read_octets, registry, write_lines, write_octets};
use isotrip_core::Cancellation;
use isotrip_format::{
    Algorithm, Amounts, Code, Direction, Disposition, Feature, FormatSpec, Plan, Quantity,
    Registry, Storage, catalog,
};
use std::borrow::Cow;
use std::sync::Arc;
use thin_rust_deflate::{Level, gzip};

/// The registered definition of a carrier, shared with the installed catalog.
fn shipped(name: &str) -> Arc<FormatSpec> {
    let (_, spec) = catalog()
        .carriers()
        .find(|(alias, _)| alias.recognizes(name))
        .expect("shipped carrier");
    Arc::clone(spec)
}

/// A definition of another identity, so that a refusal can be told apart.
fn variant(name: &str, id: &str, edit: impl FnOnce(&mut Storage)) -> Arc<FormatSpec> {
    let mut spec = shipped(name);
    let copy = Arc::make_mut(&mut spec);
    copy.id = id.into();
    edit(&mut copy.storage);
    spec
}

fn compile(registry: &Registry, spec: &FormatSpec, direction: Direction) -> Plan {
    registry
        .compile(spec.clone(), direction)
        .expect("a compiled plan")
}

fn members(spec: &FormatSpec, input: &[u8], registry: &Registry) -> Result<Vec<u8>, Error> {
    let plan = compile(registry, spec, Direction::Read);
    let stop = Cancellation::default();
    read_octets(&plan, input, Amounts::default(), &stop).map(Cow::into_owned)
}

fn member(content: &[u8]) -> Vec<u8> {
    gzip::compress(content, Level::DEFAULT)
}

/// The exact ranges of the splitter that keeps each line feed with its line.
#[test]
fn shipped_lines_give_the_ranges_of_the_present_splitter() {
    let plan = compile(&registry(), &shipped("lines"), Direction::Read);
    let stop = Cancellation::default();
    for (input, expected) in [
        ("", &[][..]),
        ("one", &[(0, 3, "one")][..]),
        ("a\r\nb\n", &[(0, 3, "a\r\n"), (3, 5, "b\n")][..]),
        ("\u{feff}a\n", &[(0, 5, "\u{feff}a\n")][..]),
        ("é\n\n", &[(0, 3, "é\n"), (3, 4, "\n")][..]),
    ] {
        let lines =
            read_lines(&plan, input.as_bytes(), Amounts::default(), &stop).expect("admitted text");
        let found: Vec<_> = lines
            .iter()
            .map(|line| (line.range.start, line.range.end, line.value))
            .collect();
        assert_eq!(found, expected, "{input:?}");
    }
    let invalid = read_lines(&plan, b"a\n\xff", Amounts::default(), &stop);
    assert!(matches!(invalid, Err(Error::Text(_))));
}

/// What a definition excludes is refused with that definition's identity, and
/// the shipped definition, which excludes nothing, reads the same text.
#[test]
fn a_definition_that_excludes_a_feature_of_the_text_refuses_it_by_identity() {
    let shipped_plan = compile(&registry(), &shipped("lines"), Direction::Read);
    let stop = Cancellation::default();
    let shipped_writer = compile(&registry(), &shipped("lines"), Direction::Write);
    for (id, feature, held, neighbour) in [
        (
            "urn:example:no-last-line",
            Feature::UnterminatedLine,
            &["a\n", "b"][..],
            &["a\n", "b\n"][..],
        ),
        (
            "urn:example:no-mark",
            Feature::ByteOrderMark,
            &["\u{feff}a\n"][..],
            &["a\n", "\u{feff}b\n"][..],
        ),
    ] {
        let text = held.concat();
        let spec = variant("lines", id, |storage| {
            if let Storage::Lines(binding) = storage {
                binding.exclusions.insert(feature);
            }
        });
        let plan = compile(&registry(), &spec, Direction::Read);
        let refused = read_lines(&plan, text.as_bytes(), Amounts::default(), &stop)
            .expect_err("an excluded feature");
        assert_eq!(refused.code(), Code::Excluded, "{id}");
        assert!(
            matches!(&refused, Error::Excluded { definition, .. } if **definition == *plan.pin()),
            "{id}: {refused}"
        );
        assert!(read_lines(&shipped_plan, text.as_bytes(), Amounts::default(), &stop).is_ok());

        let writer = compile(&registry(), &spec, Direction::Write);
        let write = |plan: &Plan, lines: &[&str]| {
            write_lines(plan, lines.iter().copied(), Amounts::default(), &stop)
        };
        let refused = write(&writer, held).expect_err("an excluded feature");
        assert_eq!(refused.code(), Code::Excluded, "{id}");
        assert!(
            matches!(&refused, Error::Excluded { definition, .. } if **definition == *writer.pin()),
            "{id}: {refused}"
        );
        assert!(write(&writer, neighbour).is_ok(), "{id}");
        for lines in [held, neighbour] {
            let written = write(&shipped_writer, lines).expect("no exclusion");
            let read = read_lines(&shipped_plan, &written, Amounts::default(), &stop)
                .expect("the written text");
            assert!(
                read.iter().map(|line| line.value).eq(lines.iter().copied()),
                "{lines:?}"
            );
        }
    }
}

#[test]
fn written_lines_are_the_lines_that_are_read_back() {
    let plan = compile(&registry(), &shipped("lines"), Direction::Write);
    let stop = Cancellation::default();
    let write =
        |lines: &[&str]| write_lines(&plan, lines.iter().copied(), Amounts::default(), &stop);
    assert_eq!(
        write(&["a\r\n", "\n", "b"]).expect("framed lines"),
        b"a\r\n\nb"
    );
    for lines in [&[""][..], &["a\nb\n"], &["a", "b\n"]] {
        assert!(matches!(write(lines), Err(Error::Framing(_))), "{lines:?}");
    }
}

/// One input, three authorities. The stored first member holds the octets with
/// which a member begins, so its content must not be taken for a boundary.
#[test]
fn a_second_member_is_decided_by_the_definition_and_the_registry() {
    let first = [0x1f, 0x8b, 8, 0];
    let mut input = gzip::compress(&first, Level::NONE);
    let long = vec![b'x'; 100_000];
    input.extend(member(&long));
    input.extend(member(b"end"));
    let whole = [&first[..], &long, b"end"].concat();
    let spec = shipped("gzip");
    let further = variant("gzip", "urn:example:single-member", |storage| {
        if let Storage::Octets(binding) = storage {
            binding.exclusions.insert(Feature::FurtherMember);
        }
    });
    let lacking = Registry::new([Algorithm::WholeExtent, Algorithm::Members]);
    assert_eq!(members(&spec, &input, &registry()).ok(), Some(whole));
    let excluded = members(&further, &input, &registry()).expect_err("a second member");
    assert_eq!(excluded.code(), Code::Excluded);
    assert!(matches!(
        &excluded,
        Error::Excluded { definition, .. } if definition.id == "urn:example:single-member"
    ));
    assert_eq!(
        members(&spec, &input, &lacking)
            .expect_err("no continuation")
            .code(),
        Code::Capability
    );
    // The same definitions read the first member alone.
    let alone = gzip::compress(&first, Level::NONE);
    for (spec, host) in [
        (&spec, registry()),
        (&further, registry()),
        (&spec, lacking),
    ] {
        assert_eq!(members(spec, &alone, &host).ok(), Some(first.to_vec()));
    }
}

#[test]
fn cut_members_and_other_octets_are_corrupt_under_every_definition() {
    let one = member(b"content");
    let two = [one.clone(), one.clone()].concat();
    let followed = |tail: &[u8]| [&one[..], tail].concat();
    let single = variant("gzip", "urn:example:single-member", |storage| {
        if let Storage::Octets(binding) = storage {
            binding.exclusions.insert(Feature::FurtherMember);
        }
    });
    for spec in [shipped("gzip"), single] {
        for input in [
            Vec::new(),
            one[..one.len() - 1].to_vec(),
            two[..one.len() + 4].to_vec(),
            followed(b"\0"),
            followed(b"not a member"),
            followed(&[0x1f]),
            followed(&[0x1f, 0x8b, 8, 0xe0, 0, 0, 0, 0, 0, 0]),
        ] {
            let refused = members(&spec, &input, &registry()).expect_err("corrupt");
            assert_eq!(refused.code(), Code::Type, "{input:?}");
        }
    }
    let refused = members(&shipped("gzip"), &two[..two.len() - 1], &registry());
    assert_eq!(refused.expect_err("a cut member").code(), Code::Type);
}

/// A name or a time in any header is the choice of the definition, and a cut
/// header is corrupt whatever it chooses. The refusal names the definition.
#[test]
fn every_member_header_is_held_to_the_metadata_operand() {
    let plain = member(b"content");
    let mut named = plain.clone();
    named[3] = 1 << 3;
    named.splice(10..10, *b"name\0");
    // Even an empty optional field declares metadata.
    let mut extra = plain.clone();
    extra[3] = 1 << 2;
    extra.splice(10..10, [0, 0]);
    let mut comment = plain.clone();
    comment[3] = 1 << 4;
    comment.insert(10, 0);
    let mut timed = plain.clone();
    timed[4] = 1;
    // A name longer than one decoder input slice.
    let mut long = named.clone();
    long.splice(10..10, vec![b'n'; STEP]);
    let refusing = variant("gzip", "urn:example:bare-members", |storage| {
        if let Storage::Octets(binding) = storage
            && let Some(operands) = &mut binding.members
        {
            operands.metadata = Disposition::Refuse;
        }
    });
    let lenient = shipped("gzip");
    for first in [Vec::new(), plain] {
        for changed in [&named, &extra, &comment, &timed, &long] {
            let input = [&first[..], changed].concat();
            assert!(members(&lenient, &input, &registry()).is_ok());
            let refused = members(&refusing, &input, &registry()).expect_err("metadata");
            assert!(matches!(
                &refused,
                Error::Excluded { definition, .. } if definition.id == "urn:example:bare-members"
            ));
        }
        // Two octets into the name, and behind the first step of a long one.
        for header in [&named[..12], &long[..STEP + 12]] {
            let cut = [&first[..], header].concat();
            for spec in [&lenient, &refusing] {
                let refused = members(spec, &cut, &registry()).expect_err("a cut header");
                assert_eq!(refused.code(), Code::Type);
            }
        }
    }
}

/// The decoder reads a body one step at a time. Starting octets on either
/// side of the end of a step, or across it, stay content, and a member that
/// begins exactly there is still decided as a further member.
#[test]
fn the_end_of_a_step_neither_makes_nor_hides_a_member() {
    let spec = shipped("gzip");
    let further = variant("gzip", "urn:example:single-member", |storage| {
        if let Storage::Octets(binding) = storage {
            binding.exclusions.insert(Feature::FurtherMember);
        }
    });
    // The first slice of the body starts after the ten bytes of the header.
    let edge = 10 + STEP;
    let stored = |content: &[u8]| gzip::compress(content, Level::NONE);
    let planted = |offset: usize| {
        let mut content = vec![b'x'; STEP + 100];
        content[offset..offset + 3].copy_from_slice(&[0x1f, 0x8b, 8]);
        let member = stored(&content);
        let found = member[1..].windows(3).position(|w| w == [0x1f, 0x8b, 8]);
        (content, member, found.expect("the planted octets") + 1)
    };
    let probe = edge - 100;
    let shift = planted(probe).2 - probe;
    for place in edge - 3..=edge + 1 {
        let (content, member, found) = planted(place - shift);
        assert_eq!(found, place);
        assert_eq!(members(&further, &member, &registry()).ok(), Some(content));
    }
    let draft = stored(&vec![b'x'; STEP - 100]).len();
    let content = vec![b'x'; STEP - 100 + edge - draft];
    let mut input = stored(&content);
    assert_eq!(input.len(), edge);
    input.extend(member(b"end"));
    let joined = [&content[..], b"end"].concat();
    assert_eq!(members(&spec, &input, &registry()).ok(), Some(joined));
    let refused = members(&further, &input, &registry()).expect_err("a second member");
    assert_eq!(refused.code(), Code::Excluded);
}

/// The shipped writer reproduces the one-shot encoder at its level byte for
/// byte, over more than one step of input, and reads its own member back.
#[test]
fn the_shipped_compression_layer_writes_the_bytes_of_the_one_shot_encoder() {
    let content = b"the same words, ".repeat(5_000);
    let spec = shipped("gzip");
    let writer = compile(&registry(), &spec, Direction::Write);
    let stop = Cancellation::default();
    let written =
        write_octets(&writer, &content, Amounts::default(), &stop).expect("a written member");
    assert_eq!(written.as_ref(), gzip::compress(&content, Level::DEFAULT));
    assert_eq!(
        members(&spec, &written, &registry()).ok(),
        Some(content.clone())
    );
    // The whole extent passes through without a copy.
    let extent = compile(&registry(), &shipped("bytes"), Direction::Write);
    let passed = write_octets(&extent, &content, Amounts::default(), &stop).expect("octets");
    assert!(matches!(passed, Cow::Borrowed(octets) if octets == content));
}

/// An entry function takes a plan of its own model and direction and no other.
#[test]
fn an_entry_refuses_a_plan_of_another_model_or_direction_as_a_missing_capability() {
    let registry = registry();
    let stop = Cancellation::default();
    let limits = Amounts::default();
    let lines = compile(&registry, &shipped("lines"), Direction::Read);
    let octets = compile(&registry, &shipped("bytes"), Direction::Read);
    let writer = compile(&registry, &shipped("bytes"), Direction::Write);
    for refused in [
        read_octets(&lines, b"a\n", limits, &stop).map(drop),
        read_octets(&writer, b"a\n", limits, &stop).map(drop),
        read_lines(&octets, b"a\n", limits, &stop).map(drop),
        write_octets(&octets, b"a\n", limits, &stop).map(drop),
        write_lines(&lines, ["a\n"], limits, &stop).map(drop),
    ] {
        assert_eq!(refused.expect_err("another plan").code(), Code::Capability);
    }
}

/// Each ceiling admits the input that reaches it and names itself beyond it.
#[test]
fn each_ceiling_admits_its_bound_and_names_itself_beyond_it() {
    let registry = registry();
    let stop = Cancellation::default();
    let content = vec![b'x'; 100_000];
    let packed = member(&content);
    let reader = compile(&registry, &shipped("gzip"), Direction::Read);
    let writer = compile(&registry, &shipped("gzip"), Direction::Write);
    let extent = compile(&registry, &shipped("bytes"), Direction::Write);
    let framing = compile(&registry, &shipped("lines"), Direction::Read);
    let joining = compile(&registry, &shipped("lines"), Direction::Write);
    let line = size_of::<crate::Line<'_>>();
    let bounded =
        |quantity: Quantity, bound: usize, operation: &dyn Fn(Amounts) -> Result<(), Error>| {
            let mut limits = Amounts::default();
            limits.set(quantity, bound);
            assert!(operation(limits).is_ok(), "{quantity:?}");
            limits.set(quantity, bound - 1);
            let refused = operation(limits);
            assert!(
                matches!(refused, Err(Error::Limit(found)) if found == quantity),
                "{quantity:?}"
            );
        };
    let read = |limits: Amounts| read_octets(&reader, &packed, limits, &stop).map(drop);
    bounded(Quantity::Input, packed.len(), &read);
    bounded(Quantity::Decoded, content.len(), &read);
    // One octet of buffer suffices, and none is refused.
    bounded(Quantity::Scratch, 1, &read);
    let write = |limits: Amounts| write_octets(&writer, &content, limits, &stop).map(drop);
    bounded(Quantity::Input, content.len(), &write);
    bounded(Quantity::Product, packed.len(), &write);
    bounded(Quantity::Input, 4, &|limits| {
        write_octets(&extent, b"abcd", limits, &stop).map(drop)
    });
    bounded(Quantity::Product, 4, &|limits| {
        write_octets(&extent, b"abcd", limits, &stop).map(drop)
    });
    // A read of the whole extent writes nothing, so its input alone bounds it.
    let opaque = compile(&registry, &shipped("bytes"), Direction::Read);
    let read_extent = |limits: Amounts| read_octets(&opaque, b"abcd", limits, &stop).map(drop);
    bounded(Quantity::Input, 4, &read_extent);
    let mut limits = Amounts::default();
    limits.set(Quantity::Product, 0);
    assert!(read_extent(limits).is_ok());
    for (quantity, bound) in [
        (Quantity::Input, 4),
        (Quantity::Rows, 2),
        (Quantity::Scratch, 2 * line),
    ] {
        bounded(quantity, bound, &|limits| {
            read_lines(&framing, b"a\nb\n", limits, &stop).map(drop)
        });
    }
    bounded(Quantity::Product, 4, &|limits| {
        write_lines(&joining, ["a\n", "b\n"], limits, &stop).map(drop)
    });
}

#[test]
fn a_cancelled_request_yields_no_result() {
    let registry = registry();
    let stop = Cancellation::default();
    stop.cancel();
    let limits = Amounts::default();
    let packed = member(b"a\n");
    let (reader, extent, lines) = (
        compile(&registry, &shipped("gzip"), Direction::Read),
        compile(&registry, &shipped("bytes"), Direction::Write),
        compile(&registry, &shipped("lines"), Direction::Read),
    );
    let joining = compile(&registry, &shipped("lines"), Direction::Write);
    for refused in [
        read_octets(&reader, &packed, limits, &stop).map(drop),
        write_octets(&extent, b"a\n", limits, &stop).map(drop),
        read_lines(&lines, b"a\n", limits, &stop).map(drop),
        write_lines(&joining, ["a\n"], limits, &stop).map(drop),
    ] {
        assert!(matches!(refused, Err(Error::Cancelled(_))));
    }
}
