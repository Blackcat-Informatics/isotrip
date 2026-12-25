// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Parquet files that declare more than they hold are refused, and for the
//! inputs of this test what the refusal costs follows the octets of the
//! file.
//!
//! Five inputs are edits of the stored file `required.parquet` of
//! `isotrip-columnar`: 440 octets, with four data pages from 4 and a footer
//! of 274 octets from 158. The offsets hold for that file alone.

use isotrip_columnar::{Error, read_parquet};
use isotrip_profile::Amounts;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use {
    isotrip_convert as _, isotrip_exchange as _, isotrip_model as _, isotrip_rdf as _,
    isotrip_wire as _, purrdf_core as _, purrdf_hash as _, purrdf_lex as _,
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

/// The reader reserves a list of a footer for no more elements than the
/// footer has octets left, and the rows of a row group ahead for no more
/// than the pages have octets left; a page makes no more rows ahead than it
/// has octets. It makes the level vectors of a page of a column that is not
/// repeated only when the page declares no more values than rows remain in
/// its column chunk, rows that the row group has already been charged for.
/// The test holds the whole peak of each refused input under
/// [`LARGEST_ELEMENT`] octets for each octet of the input, so what these
/// refusals cost follows the octets of the file and not the counts and
/// lengths that it declares.
#[test]
fn a_refused_file_takes_storage_by_its_octets_and_not_by_what_it_declares() {
    let stop = isotrip::convert::Cancellation::default();
    let limits = Amounts::default();
    // Replace a span of the footer and restate the footer length.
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
    read_parquet(FILE, limits, &stop).expect("stored file");
    for (name, bytes, thrift) in [
        (
            "a page of 1,000,000 values in one row",
            DECLARED_VALUES.to_vec(),
            false,
        ),
        ("100,000 rows", edit(424, 1, &[0xc0, 0x9a, 0x0c]), false),
        ("1,000 column chunks", edit(292, 1, &thousand), true),
        ("1,000 row groups", edit(290, 1, &thousand), true),
        ("1,000 schema elements", edit(161, 1, &thousand), true),
        (
            "a name of 100,000 octets",
            edit(165, 1, &[0xa0, 0x8d, 0x06]),
            true,
        ),
    ] {
        let window = CurrentThreadWindow::open();
        let result = read_parquet(&bytes, limits, &stop);
        let cost = window.close();
        match result {
            Err(Error::Parquet(_)) if thrift => (),
            Err(Error::Invalid(_)) if !thrift => (),
            other => panic!("{name}: {other:?}"),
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
