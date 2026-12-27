<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Public mail corpus

These two original byte files are copied unchanged from CPython's public email
test data at commit `0ec3aee262b03276a18aeb23cb9957e1b57c9d08`:

- [msg_01.txt](https://github.com/python/cpython/blob/0ec3aee262b03276a18aeb23cb9957e1b57c9d08/Lib/test/test_email/data/msg_01.txt)
  retains a delivered Postfix message with a folded Received field.
- [msg_02.txt](https://github.com/python/cpython/blob/0ec3aee262b03276a18aeb23cb9957e1b57c9d08/Lib/test/test_email/data/msg_02.txt)
  retains a Mailman digest with nested multipart/digest messages and a footer.

The upstream LF line endings are retained. These files complement the authored
adversarial cases; they are not converted to CRLF or repaired. Both run through
the same production analysis, RDF projection, three serializers, RDF parser and
strict cover reconstruction. Their bytes and emitted RDF enter the
serialization transcript of [`support/corpus.rs`](../../support/corpus.rs),
whose digest is held in
[`golden/serialized-corpus.sha256`](../../golden/serialized-corpus.sha256).
The case `production_rdf_round_trip_is_deterministic_for_original_and_broken_messages`
of [`lossless.rs`](../../lossless.rs) compares the transcript with that digest
on the host, in the test suite of `isotrip-mime` that `make test` runs, so a
change to a message byte fails the case. The upstream LICENSE is retained
verbatim in LICENSES.
