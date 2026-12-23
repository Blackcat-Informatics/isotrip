# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Cross-read the native RDF 1.2 witnesses without the Rust codec."""

from pathlib import Path
import unittest

from pyoxigraph import BaseDirection, DefaultGraph, Literal, NamedNode, Quad, RdfFormat, Triple, parse, serialize

ROOT = Path(__file__).resolve().parents[1] / "vectors/rdf/1.0.0"
FORMATS = {
    "ttl": RdfFormat.TURTLE,
    "trig": RdfFormat.TRIG,
    "nt": RdfFormat.N_TRIPLES,
    "nq": RdfFormat.N_QUADS,
}


def statement(extension):
    """Build the expected RDF terms independently of either text document."""
    graph = NamedNode("urn:g") if extension in ("trig", "nq") else DefaultGraph()
    value = Literal("cat", language="en", direction=BaseDirection.RTL)
    quoted = Triple(NamedNode("urn:x"), NamedNode("urn:q"), value)
    return Quad(NamedNode("urn:s"), NamedNode("urn:p"), quoted, graph)


class NativeRdf(unittest.TestCase):
    def test_native_documents(self):
        for extension, fmt in FORMATS.items():
            with self.subTest(syntax=extension):
                expected = statement(extension)
                source = (ROOT / f"source.{extension}").read_bytes()
                self.assertEqual(serialize([expected], format=fmt), source)
                altered = source.replace(b"--rtl", b"--down")
                with self.assertRaises(SyntaxError):
                    list(parse(altered, fmt))
                output = (ROOT / f"target.{extension}").read_bytes()
                self.assertEqual(list(parse(output, fmt)), [expected])
                changed = output.replace(b"--rtl", b"--ltr")
                self.assertNotEqual(list(parse(changed, fmt)), [expected])
