<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Contributing to isotrip

Read the [code of conduct](CODE_OF_CONDUCT.md). Send potential
vulnerabilities through the [private reporting process](SECURITY.md).

## Describe the change

Search [existing issues](https://github.com/Blackcat-Informatics/isotrip/issues)
for related work. For ambiguous wording, identify the draft, section and
two plausible interpretations. Give an example where they produce
different results. For a failing check, include the commit, command,
tool versions and smallest shareable input.

## Work on a branch

Create a branch from `main`. Keep each change focused on one behavior.
Use four spaces in Python and C, and preserve the `itp_radio_` prefix on
public field codec functions.

- **Drafts** – Edit the [maintained specifications](spec/README.md). Cite
  the edition and section. Check examples against the frozen fixtures.
  Put prospective requirements in the owning design document.
- **Architecture** – Follow the [repository map](docs/architecture/README.md#repository-map).
  Link to the owning contract when a decision affects several areas.
- **Conversions** – Pair request and report files. Include a refusal case
  when a requested property cannot be recovered.
- **Radio** – Extend `radio/test_radio.c` with a known answer and a relevant
  rejection case when changing packet behavior.

## Check your work

Follow the [setup instructions](README.md#build-and-verify-the-kit).
Run the relevant checks from `reference/isotrip-0.3/`.

| Change | Check |
| --- | --- |
| Native table conversion | `python3 -B exercise.py --native` |
| Field codec | `sh radio/run.sh` |
| Kit, specification examples or reports | `python3 -B check.py` |
| Rebuilt studies or preserved wire experiments | `python3 -B check.py --full` |

Use a disposable copy for individual generators that overwrite fixtures.
Keep the [0.3 kit](reference/README.md) intact, including its manifests.
Put new cases in [the corpus](vectors/README.md). Run `text-check` and
`prose-check` on changed prose, verify links and try new commands.

## Open a pull request

Use a short commit subject describing the change. Link related issues
in the pull request. Explain the affected behavior, any compatibility
impact, and why generated files changed. List the commands run and their
results, including any checks you could not run.

Contribute only material you have the right to share under the
[applicable licenses](LICENSING.md). Preserve attribution and record the
source and terms of imported material in [Provenance](PROVENANCE.md).

Contributors are responsible for the provenance and licensing of
everything they submit, regardless of the tools, methods or assistance
used in its creation.

## Contributor License Agreement

Contributions are accepted under the Blackcat Informatics® Inc. Individual
Contributor License Agreement:
https://gist.github.com/paudley/9dc0e45e79ad668b4c74b6c55a93e710

CLA Assistant asks for your signature on your first pull request. One
signature covers every Blackcat Informatics® repository that refers to it.
