# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Reconstruct the portable physical envelopes independently of the Rust codec."""

from hashlib import sha256
from pathlib import Path
from struct import pack
import unittest

TABLE = Path(__file__).resolve().parents[1] / "vectors/wire/1.0.0.tsv"
ARCHIVE = b"ISOT\x00\x02\x00\x00"
STREAM = b"ISOT\x00\x02\x01\x00"
COMPACT = b"ISOT\x00\x02\x02\x00"


def digest(data):
    return sha256(data).digest()


def archive(records, directory):
    length = pack("<Q", len(directory))
    root = digest(ARCHIVE + directory + length + b"IEND")
    return ARCHIVE + records + directory + length + root + b"IEND"


def stream(*records):
    chain = digest(STREAM)
    result = STREAM
    for record in records:
        chain = digest(chain + record)
        result += record + chain
    return result


def compact(encoded):
    prefix = COMPACT + encoded
    return prefix + digest(prefix)


def cases():
    """Construct small, fixed fields directly from the binary grammar."""
    dictionary = bytes.fromhex("10 00 00 01 01 00")
    entry = bytes.fromhex("01 10 00 06") + digest(dictionary)
    reset = bytes.fromhex("20 01 00 00 00")
    batch = bytes.fromhex("21 00 00 07 07 00 00 00 00 00 00 00")
    end = bytes.fromhex("7f 00 00 00 00")
    empty_archive = archive(b"", b"\0")
    empty_stream = stream(end)
    empty_compact = compact(b"\0")
    yield "empty-archive", "A", "ok", "-", "-", empty_archive
    yield "dictionary", "A", "ok", "-", "-", archive(dictionary, entry)
    yield "wrong-root", "A", "E_ROOT", 17, "-", empty_archive[:17] + bytes(32) + b"IEND"
    yield "wrong-leaf", "A", "E_HASH", 18, 0, archive(dictionary[:-1] + b"\1", entry)
    yield "gap", "A", "E_INDEX", 8, "-", archive(dictionary, b"\0")
    yield "directory-surplus", "A", "E_INDEX", 9, "-", archive(b"", b"\0\0")
    yield "wrong-key", "A", "E_INDEX", 8, 0, archive(dictionary, entry[:2] + b"\1" + entry[3:])
    yield "empty-stream", "S", "ok", "-", "-", empty_stream
    yield "epoch", "S", "ok", "-", "-", stream(reset, batch, end)
    yield "missing-end", "S", "E_END", 45, 1, stream(reset)
    yield "wrong-chain", "S", "E_HASH", 13, 0, empty_stream[:13] + bytes(32)
    yield "bad-raw", "S", "E_LENGTH", 8, 0, stream(bytes.fromhex("7f 00 00 01 00"))
    yield "bad-key", "S", "E_VARINT", 10, 0, stream(bytes.fromhex("7f 80 00 00 00 00"))
    yield "empty-compact", "C", "ok", "-", "-", empty_compact
    yield "rows", "C", "ok", "-", "-", compact(bytes.fromhex("04 00 00 00 00"))
    yield "unknown-selector", "C", "E_CODEC", 9, "-", compact(b"\1\4")
    yield "wrong-commitment", "C", "E_HASH", 9, "-", empty_compact[:9] + bytes(32)
    yield "surplus", "C", "E_TRAILING", 41, "-", empty_compact + b"\0"


class WireVectors(unittest.TestCase):
    def test_independent_physical_encodings(self):
        rows = [
            f"{name}\t{mode}\t{result}\t{at}\t{index}\t{data.hex()}\n"
            for name, mode, result, at, index, data in cases()
        ]
        self.assertEqual(TABLE.read_bytes(), "".join(rows).encode("ascii"))
