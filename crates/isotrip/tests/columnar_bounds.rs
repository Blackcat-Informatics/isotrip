// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The memory that the Arrow reader of `isotrip-columnar` takes before it
//! refuses a stream that declares more rows than it holds, and the public
//! refusal of damaged metadata.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a helper outside a test function fails its test"
)]

use isotrip_columnar::{ArrayFault, ArrayRefusal, BINDINGS, Error, Matrices, read};
use isotrip_format::Alias;
use isotrip_profile::{Amounts, Cell, Code, Pin, Profile, Row, Source, Store};
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_sha2::Sha256;
use {
    isotrip as _, isotrip_convert as _, isotrip_exchange as _, isotrip_model as _,
    isotrip_rdf as _, isotrip_wire as _, purrdf_core as _, purrdf_lex as _, thin_rust_hex as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The most that the rows of a stream of `octets` octets and `width` columns
/// can take: each row takes four octets of an offset buffer or more, and in
/// memory one row vector and `width` cells.
fn ceiling(octets: usize, width: usize) -> i64 {
    let bytes = octets / 4 * (size_of::<Row>() + width * size_of::<Cell>());
    i64::try_from(bytes).expect("ceiling")
}

const MATRIX: &str = "matrix.arrow";
const REQUIRED: &str = "required.arrow";

type Stop = isotrip::convert::Cancellation;

fn stored(name: &str) -> Vec<u8> {
    let directory = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../isotrip-columnar/tests/files"
    );
    std::fs::read(format!("{directory}/{name}")).expect("stored file")
}

fn required_profile() -> Profile {
    let bytes = br#"{"language":"isotrip-profile-1","id":"urn:test:legacy","revision":"1",
        "imports":[],"base":"https://example.org/legacy/","key":"id","codec":"arrow-ipc-1",
        "fields":[
        ["id",["text"],"urn:test:id","Semantic"],
        ["amount",["scaled","0","-99999999","99999999"],"urn:test:amount","Datatype"],
        ["when",["utc"],"urn:test:when","Contextual"],
        ["tags",["sequence",["nullable",["text"]]],"urn:test:tags","Structural"]]}"#
        .to_vec();
    let pin = Pin {
        id: "urn:test:legacy".into(),
        revision: "1".into(),
        digest: Sha256::digest(&bytes),
    };
    let store = Store::from([(pin.clone(), bytes)]);
    Profile::compile(
        &pin,
        &store,
        &BINDINGS,
        None,
        Amounts::default(),
        &Stop::default(),
    )
    .expect("test profile")
}

/// Whether the read succeeds or is refused as an invalid table, and its peak.
fn measure(profile: &Profile, name: &str, bytes: &[u8]) -> (bool, i64) {
    let stop = Stop::default();
    let window = CurrentThreadWindow::open();
    let accepted = if name == MATRIX {
        match Matrices::installed().read(bytes, Amounts::default(), &stop) {
            Ok(_) => true,
            Err(Error::Invalid(_)) => false,
            Err(other) => panic!("{name}: {other}"),
        }
    } else {
        match read(
            profile,
            Source::from_bytes(Alias::lookup("arrow").expect("installed carrier"), bytes),
            false,
            &stop,
        ) {
            Ok(_) => true,
            Err(Error::Profile(error)) if error.code == Code::Type => false,
            Err(other) => panic!("{name}: {other}"),
        }
    };
    (accepted, window.close().peak_working_bytes)
}

#[test]
fn rows_that_a_stream_does_not_hold_are_refused_before_they_are_reserved() {
    let profile = required_profile();
    // A caller names the refusal of metadata whose root offset leaves it.
    let mut damaged = stored(MATRIX);
    damaged[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        Matrices::installed().read(&damaged, Amounts::default(), &Stop::default()),
        Err(Error::Ipc(ArrayRefusal {
            kind: ArrayFault::Bounds,
            at: 0
        }))
    ));
    // The row count of each batch, then the lengths of its top-level nodes.
    // Each file has one node for each column.
    for (name, count, nodes, rows) in [
        (MATRIX, 208, &[344, 360][..], 234_567_i64),
        (REQUIRED, 392, &[608, 624, 640, 656], 123_457),
    ] {
        let intact = stored(name);
        let peak_ceiling = ceiling(intact.len(), nodes.len());
        let (accepted, peak) = measure(&profile, name, &intact);
        assert!(accepted && peak <= peak_ceiling, "{name}: {peak}");
        // The second form also raises the nodes, so only the buffers are short.
        for offsets in [&[][..], nodes] {
            let mut bytes = intact.clone();
            for &at in std::iter::once(&count).chain(offsets) {
                bytes[at..at + 8].copy_from_slice(&rows.to_le_bytes());
            }
            let (accepted, peak) = measure(&profile, name, &bytes);
            assert!(
                !accepted && peak <= peak_ceiling,
                "{name} {offsets:?}: {peak}"
            );
        }
    }
}
