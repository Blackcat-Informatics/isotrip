# Repository Guidelines

## Project Structure

isotrip carries RDF datasets, original files, or both. Start in
[the 0.3 reference kit](reference/isotrip-0.3/README.md). Its binary
specification defines the wire format, and its fidelity contract defines
what conversions preserve. These drafts take precedence over the earlier
release in `wire-00-02/`.

The kit pairs Python checks with fixtures in `examples/` and conversion
reports in `chain/`. The C99 field codec and its tests live in `radio/`.
Find reproducibility experiments in `binary-study/`, `stream-study/`, and
`ontology/`.

## Foundations

Four rules bound every change. Their reasons, their tests and the present
state are in the
[architecture](docs/architecture/README.md#foundations).

- **The typed model stands alone.** The model and its derive are usable
  without RDF. Add no PurRDF dependency to `isotrip-value` or
  `isotrip-derive`, and tie no new typed reader or writer to the RDF model.
- **isotrip owns the model, the derive and the account of loss.** The readers
  and writers of general formats belong in `thin-rust`, and those of the RDF
  syntaxes in PurRDF. Add no new general reader or writer here, and use the
  `thin-rust` one once it exists. Split the code of a format that isotrip
  still holds into operations and bindings, as the
  [boundary](docs/architecture/README.md#operations-and-bindings) states.
- **Every outside crate needs approval.** A package that belongs to none of
  PurRDF, thin-rust, EntailKit, GMEOW Ontology and isotrip enters a manifest
  only with approval, stated in the pull request. Name each new package in
  `deny.toml` in the same change, marked `approved`, `due for removal` or
  `inherited`. Only `approved` approves, and only for the members under
  `chosen by`. A member depends directly on a listed package only where its
  entry names the member.
- **A format is a definition.** Code names no format. An algorithm stays
  code as a typed operation with bounded operands, and every choice and
  composition is declared. Add no format name to dispatch, a default, a
  signature, a route table or a loss table, no limit that the caller cannot
  set, and no refusal of an unsupported feature that an adapter decides
  alone. The register under `docs/architecture/format-register/` lists the
  places that break the rule. Add no row to it for code that a change adds
  or alters. A place that the register missed gets its row in a change that
  leaves its file untouched, and the pull request lists the row. A change
  removes the rows of the path that it replaces. A row on an operation that
  a declaration now selects takes the state `definition` and names the
  behaviour case that shows it. `python3 -B tools/check.py formats` fails
  on any other rise of the count and when a row leaves while the text of
  its anchor stands in its file.

## Build and Run Checks

Run `cd reference/isotrip-0.3` from the repository root. Use Python 3.11+
with assertions enabled and trusted inputs.

- `python3 -B exercise.py --native` checks CSV-to-JSON recovery and refusal
  cases using only the standard library.
- `sh radio/run.sh` builds and tests the codec with warnings treated as errors.

For the kit checks, install Node 24+, a C99 compiler, GNU binutils, and a
POSIX shell. In an active virtual environment, run
`python3 -m pip install -r wire-00-02/requirements.txt`.

- `python3 -B check.py` verifies checksums, wire examples, conversion reports,
  gateway behavior, and the codec.
- `python3 -B check.py --full` also rebuilds the studies and earlier wire
  experiments for byte comparisons. This requires a C++20 compiler.

## Coding and Testing Conventions

Indent Python and C with four spaces. Use `snake_case` for functions and
variables. Keep the `itp_radio_` prefix on public codec functions.

Extend `radio/test_radio.c` for codec changes. Check both round trips and
rejection of malformed packets. For conversion cases, pair
`<case>.request.json` with `<case>.report.json`. Prefer the check scripts,
which isolate generated output. Running generators directly can overwrite
tracked fixtures.

## Commits and Pull Requests

Use short, descriptive commit subjects like `add the v0.3 spec`. In each
pull request, identify the affected specification section or behavior,
explain fixture changes, and list the checks run. Keep issue links in the
pull request and out of committed files.

## Copyright and Licensing

First-party material is © 2026 Blackcat Informatics® Inc. Use
`MIT OR Apache-2.0 OR MulanPSL-2.0` for code and `CC-BY-4.0` for
documentation, including the specification. Preserve third-party notices
and license terms.
