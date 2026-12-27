// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Parquet files that declare more than they hold are refused, and for the
//! inputs of this test what the refusal costs follows the octets of the
//! file.
//!
//! Six inputs are edits of the stored file `required.parquet` of
//! `isotrip-columnar`: 440 octets, with four data pages from 4, the last of
//! them its list column from 106, and a footer of 274 octets from 158. The
//! offsets hold for that file alone.

use isotrip_columnar::{Error, describe};
use isotrip_profile::Amounts;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use {
    isotrip_convert as _, isotrip_exchange as _, isotrip_model as _, isotrip_rdf as _,
    isotrip_wire as _, purrdf_core as _, purrdf_lex as _, thin_rust_hex as _, thin_rust_sha2 as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const FILE: &[u8] = include_bytes!("../../isotrip-columnar/tests/files/required.parquet");

/// The first octet of the footer of [`FILE`].
const FOOTER: usize = 158;

/// The octets that the reader charges for a column chunk, the largest
/// element that it stores for a footer.
const LARGEST_ELEMENT: usize = 152;

/// A file of 111 octets that `isotrip-columnar` writes for one required text
/// column `c0` and the one row `r0`, with the value count of its page header
/// raised from 1 to 1,000,000. The page header spans 4 to 23, the value 23
/// to 29 and the footer 29 to 103.
const DECLARED_VALUES: [u8; 111] = [
    0x50, 0x41, 0x52, 0x31, 0x15, 0x00, 0x15, 0x0c, 0x15, 0x0c, 0x2c, 0x15, 0x80, 0x89, 0x7a, 0x15,
    0x00, 0x15, 0x06, 0x15, 0x06, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x72, 0x30, 0x15, 0x04, 0x19,
    0x2c, 0x35, 0x00, 0x18, 0x06, 0x73, 0x63, 0x68, 0x65, 0x6d, 0x61, 0x15, 0x02, 0x00, 0x15, 0x0c,
    0x25, 0x00, 0x18, 0x02, 0x63, 0x30, 0x25, 0x00, 0x4c, 0x1c, 0x00, 0x00, 0x00, 0x16, 0x02, 0x19,
    0x1c, 0x19, 0x1c, 0x26, 0x00, 0x1c, 0x15, 0x0c, 0x19, 0x25, 0x00, 0x06, 0x19, 0x18, 0x02, 0x63,
    0x30, 0x15, 0x00, 0x16, 0x02, 0x16, 0x32, 0x16, 0x32, 0x26, 0x08, 0x00, 0x00, 0x16, 0x32, 0x16,
    0x02, 0x26, 0x08, 0x16, 0x32, 0x00, 0x00, 0x4a, 0x00, 0x00, 0x00, 0x50, 0x41, 0x52, 0x31,
];

/// A file of 109 octets for one required `DECIMAL(8,0)` column `a` that
/// holds the one value 7, while the file, its row group and its page each
/// declare 500,000 rows. The page header spans 4 to 23, the value 23 to 27
/// and the footer 27 to 101.
const DECLARED_ROWS: [u8; 109] = [
    0x50, 0x41, 0x52, 0x31, 0x15, 0x00, 0x15, 0x08, 0x15, 0x08, 0x2c, 0x15, 0xc0, 0x84, 0x3d, 0x15,
    0x00, 0x15, 0x06, 0x15, 0x06, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x15, 0x04, 0x19, 0x2c, 0x48,
    0x01, 0x73, 0x15, 0x02, 0x00, 0x15, 0x02, 0x25, 0x00, 0x18, 0x01, 0x61, 0x25, 0x0a, 0x15, 0x00,
    0x15, 0x10, 0x2c, 0x5c, 0x15, 0x00, 0x15, 0x10, 0x00, 0x00, 0x00, 0x16, 0xc0, 0x84, 0x3d, 0x19,
    0x1c, 0x19, 0x1c, 0x26, 0x00, 0x1c, 0x15, 0x02, 0x19, 0x15, 0x00, 0x19, 0x18, 0x01, 0x61, 0x15,
    0x00, 0x16, 0xc0, 0x84, 0x3d, 0x16, 0x2e, 0x16, 0x2e, 0x26, 0x08, 0x00, 0x00, 0x16, 0x2e, 0x16,
    0xc0, 0x84, 0x3d, 0x00, 0x00, 0x4a, 0x00, 0x00, 0x00, 0x50, 0x41, 0x52, 0x31,
];

/// The octet of [`FILE`] that holds the repetition level 1 of the fourth
/// value of its list column, the second item of the third row.
const CONTINUATION: usize = 134;

/// The reader reserves a list of a footer for no more elements than the
/// footer has octets left, and the rows of a row group ahead for no more
/// than the pages have octets left. A page makes no more rows ahead than
/// it declares values, than its values that take no octet and the octets
/// left in its body together, and than the row group declares. It makes
/// the level vectors of a page of a column that is not repeated only when
/// the page declares no more values than rows remain in its column chunk,
/// rows that the row group has already been charged for. A value that
/// begins a row beyond those that the row group declares is refused. The
/// test holds the whole peak of each refused input under
/// [`LARGEST_ELEMENT`] octets for each octet of the input, so what these
/// refusals cost follows the octets of the file and not the counts and
/// lengths that it declares. Each input is refused for its own reason; the
/// stored file is the valid neighbor of the edits.
#[test]
fn a_refused_file_takes_storage_by_its_octets_and_not_by_what_it_declares() {
    let stop = isotrip::convert::Cancellation::default();
    let limits = Amounts::default();
    // Replace a span of a page or of the footer and restate the footer
    // length.
    let edit = |at: usize, size: usize, new: &[u8]| {
        let end = FILE.len() - 8;
        let mut bytes = [&FILE[..at], new, &FILE[at + size..end]].concat();
        let length = u32::try_from(bytes.len() - FOOTER).expect("footer length");
        bytes.extend(length.to_le_bytes());
        bytes.extend(b"PAR1");
        bytes
    };
    // The header of a list of 1,000 structs.
    let thousand = [0xfc, 0xe8, 0x07];
    describe(
        isotrip_columnar::shipped(
            &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
            isotrip_format::Direction::Read,
        )
        .expect("shipped reader"),
        FILE,
        limits,
        &stop,
    )
    .expect("stored file");
    // The reason of an `Error::Invalid` refusal, or `None` for a refusal of
    // the Thrift decoder.
    for (name, bytes, reason) in [
        (
            "a page of 1,000,000 values in one row",
            DECLARED_VALUES.to_vec(),
            Some("excess Parquet rows"),
        ),
        (
            "a page and a row group of 500,000 rows with one value",
            DECLARED_ROWS.to_vec(),
            Some("truncated field"),
        ),
        (
            "a list value that begins a fourth row of three",
            edit(CONTINUATION, 1, &[0]),
            Some("excess Parquet rows"),
        ),
        (
            "a group of 100,000 rows in a file of three",
            edit(424, 1, &[0xc0, 0x9a, 0x0c]),
            Some("excess group rows"),
        ),
        ("1,000 column chunks", edit(292, 1, &thousand), None),
        ("1,000 row groups", edit(290, 1, &thousand), None),
        ("1,000 schema elements", edit(161, 1, &thousand), None),
        (
            "a name of 100,000 octets",
            edit(165, 1, &[0xa0, 0x8d, 0x06]),
            None,
        ),
    ] {
        let window = CurrentThreadWindow::open();
        let result = describe(
            isotrip_columnar::shipped(
                &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                isotrip_format::Direction::Read,
            )
            .expect("shipped reader"),
            &bytes,
            limits,
            &stop,
        );
        let cost = window.close();
        match (result, reason) {
            (Err(Error::Parquet(_)), None) => (),
            (Err(Error::Invalid(found)), Some(expected)) if found == expected => (),
            (other, _) => panic!("{name}: {other:?}"),
        }
        let peak = usize::try_from(cost.peak_working_bytes).expect("peak");
        let ceiling = bytes.len() * LARGEST_ELEMENT;
        assert!(
            peak <= ceiling,
            "{name}: a peak of {peak} octets for {} octets of input",
            bytes.len()
        );
    }
}
