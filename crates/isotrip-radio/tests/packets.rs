// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Binary edition 0.3 B15. Keep packet expectations independent of the codec.

use isotrip_radio::{Error, Layout, MAX_BYTES, MAX_FIELDS};

#[test]
fn shared_packets_match_exact_bytes_and_offsets() {
    let words = |text: &str| {
        text.split(',')
            .map(|s| s.parse().expect("unsigned word"))
            .collect::<Vec<u32>>()
    };
    let rows = include_str!("../../../vectors/radio/1.0.0.tsv");
    assert_eq!(rows.lines().count(), 4);
    for row in rows.lines() {
        let [name, slot, sequence, maxima, values, hex]: [&str; 6] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .expect("six columns");
        let sequence = sequence.parse::<u8>().expect("sequence");
        let maxima = words(maxima);
        let values = words(values);
        let layout = Layout::new(slot.parse().expect("slot"), &maxima).expect("layout");
        let packet: Vec<_> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair.len(), 2);
                u8::from_str_radix(str::from_utf8(pair).expect("ASCII"), 16).expect("hex")
            })
            .collect();

        let mut encoded = [0x55; MAX_BYTES + 1];
        let length = layout
            .encode(sequence, &values, &mut encoded)
            .expect("encode");
        assert_eq!(packet, &encoded[..length], "{name}");
        assert_eq!(encoded[length], 0x55);
        let mut decoded = [71; MAX_FIELDS + 1];
        assert_eq!(layout.decode(&packet, &mut decoded), Ok(sequence), "{name}");
        assert_eq!(values, &decoded[..maxima.len()], "{name}");
        assert_eq!(decoded[maxima.len()], 71);
    }
}

#[test]
fn every_width_and_slot_survives_non_aligned_packing() {
    for slot in 0..64 {
        let width = slot % 33;
        let maximum = u32::MAX.unbounded_shr(32 - u32::from(width));
        let maxima = [1, maximum, 3];
        let layout = Layout::new(slot, &maxima).expect("valid slot");
        let offsets = [1, maximum, 2];
        let mut packet = [0; 7];
        let size = layout.encode(7, &offsets, &mut packet).expect("encode");
        assert_eq!(size, 2 + (3 + usize::from(width)).div_ceil(8));
        assert_eq!(packet[0], slot);
        let mut decoded = [0; 3];
        assert_eq!(layout.decode(&packet[..size], &mut decoded), Ok(7));
        assert_eq!(decoded, offsets);
    }
}

#[test]
fn maximum_packet_uses_all_bits_in_all_fields() {
    let fields = [u32::MAX; 32];
    let layout = Layout::new(63, &fields).expect("maximum layout");
    let mut packet = [0; 130];
    assert_eq!(layout.encode(255, &fields, &mut packet), Ok(130));
    assert_eq!(packet[0], 63);
    assert_eq!(packet[1..], [255; 129]);
    let mut decoded = [0; 32];
    assert_eq!(layout.decode(&packet, &mut decoded), Ok(255));
    assert_eq!(decoded, fields);
}

#[test]
fn refused_packets_preserve_prior_offsets_even_on_the_last_field() {
    let layout = Layout::new(5, &[1, 2]).expect("valid layout");
    for (packet, expected) in [
        (&[5, 1][..], Error::Length(2)),
        (&[5, 1, 0, 0], Error::Length(3)),
        (&[0x45, 1, 0], Error::Flags),
        (&[0x85, 1, 0], Error::Flags),
        (&[4, 1, 0], Error::Context),
        (&[5, 1, 8], Error::Padding(2)),
        (
            &[5, 1, 7],
            Error::Type {
                field: 1,
                byte: Some(2),
            },
        ),
    ] {
        let mut offsets = [0, 2];
        assert_eq!(layout.decode(packet, &mut offsets), Err(expected));
        assert_eq!(offsets, [0, 2]);
    }
    let mut short = [1];
    assert_eq!(layout.decode(&[5, 1, 0], &mut short), Err(Error::Limit));
    assert_eq!(short, [1]);
}

#[test]
fn refused_layout_or_vector_cannot_emit_a_prefix() {
    for (slot, maxima) in [(64, &[1][..]), (0, &[]), (0, &[0; 33])] {
        assert!(matches!(Layout::new(slot, maxima), Err(Error::Schema)));
    }
    let layout = Layout::new(0, &[3, 0]).expect("valid layout");
    let mut packet = [7; 3];
    assert_eq!(
        layout.encode(0, &[1, 0], &mut packet[..2]),
        Err(Error::Limit)
    );
    assert_eq!(layout.encode(0, &[1], &mut packet), Err(Error::Schema));
    assert_eq!(
        layout.encode(0, &[1, 1], &mut packet),
        Err(Error::Type {
            field: 1,
            byte: None
        })
    );
    assert_eq!(packet, [7; 3]);
}
