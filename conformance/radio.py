# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check both directions of the shared packet table against the frozen C99 codec."""

from ctypes import CDLL, POINTER, Structure, byref, c_size_t, c_uint8, c_uint32
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest

ROOT = Path(__file__).resolve().parents[1]
TABLE = ROOT / "vectors/radio/1.0.0.tsv"
SOURCE = ROOT / "reference/isotrip-0.3/radio/isotrip_radio.c"


class Schema(Structure):
    _fields_ = [("slot", c_uint8), ("count", c_size_t), ("maxima", POINTER(c_uint32))]


class RadioTests(unittest.TestCase):
    def test_shared_packet_encodings_and_offsets(self):
        with TemporaryDirectory() as directory:
            library = Path(directory) / "radio.so"
            subprocess.run([os.environ.get("CC", "cc"), "-std=c99", "-Wall", "-Wextra",
                            "-Werror", "-shared", "-fPIC", str(SOURCE), "-o", str(library)],
                           check=True)
            codec = CDLL(str(library))
            encode = codec.itp_radio_encode
            decode = codec.itp_radio_decode
            octets = POINTER(c_uint8)
            words = POINTER(c_uint32)
            encode.argtypes = [POINTER(Schema), c_uint8, words, c_size_t,
                               octets, c_size_t, POINTER(c_size_t)]
            decode.argtypes = [POINTER(Schema), octets, c_size_t, octets, words, c_size_t]

            rows = TABLE.read_text(encoding="ascii").splitlines()
            self.assertEqual(len(rows), 4)
            for row in rows:
                name, slot, sequence, maxima, offsets, packet = row.split("\t")
                with self.subTest(name=name):
                    limits = list(map(int, maxima.split(",")))
                    values = list(map(int, offsets.split(",")))
                    count = len(limits)
                    self.assertEqual(len(values), count)
                    array = c_uint32 * count
                    layout = Schema(int(slot), count, array(*limits))
                    expected = bytes.fromhex(packet)
                    buffer = c_uint8 * len(expected)
                    encoded = buffer()
                    written = c_size_t()
                    self.assertEqual(encode(byref(layout), int(sequence), array(*values), count,
                                            encoded, len(encoded), byref(written)), 0)
                    self.assertEqual(written.value, len(expected))
                    self.assertEqual(bytes(encoded), expected)
                    decoded = array()
                    number = c_uint8()
                    self.assertEqual(decode(byref(layout), buffer.from_buffer_copy(expected),
                                            len(expected), byref(number), decoded, count), 0)
                    self.assertEqual(number.value, int(sequence))
                    self.assertEqual(list(decoded), values)


if __name__ == "__main__":
    unittest.main()
