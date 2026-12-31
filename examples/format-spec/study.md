<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Does a registry change alter interoperability?

## Findings

The two readers agree on all seven selected whole reads over six distinct
inputs. All fourteen observed records match the corresponding corpus records.
Registry selection changes the interpretation of the same 660 bytes. Each
reader locates the fifth frame at byte 453 with extent 182 and type 21.
The registry 2 frame record includes findings 5 and 17 for the unknown type
and uncommitted tail. The registry 3 frame record contains neither finding.
The two declarations share the same source bytes and capacity.

The two 651-byte locator inputs demonstrate a different distinction.
At byte 640 one locator names the earlier index at 144 and the other names
the last index at 403. The former yields finding 18 with reason 23. The latter
does not. Compare the case records in the downloadable study to inspect the
complete results.

These paired observations demonstrate version-sensitive behavior. Neither
the seven cases nor the common inputs establish conformance for an engine
as a whole. They omit streaming, sparse access and cross-writer testing.
The historical declaration is an experimental control. It does not assert
current conformance to the historical registry.

## Incomplete inputs and the first divergence

The follow-up experiment tests every prefix from zero through 660 bytes
under both declarations. The engines agree on all 1,322 paired reads.
Their first file-level difference between registries appears after 11
bytes. Registry 2 reports finding 4 on the segment at that length.
The first difference in the frame records appears at 635 bytes, exactly
the end of the fifth frame. It persists through byte length 660. At
length 634 neither reader has observed the complete frame. The 26
prefixes with a frame difference all derive from one file. These counts
describe that finite input set and give no estimate of prevalence.

The script presents each prefix as a complete input with an earlier end.
The control at length 660 repeats the original reads. A short prefix
cannot establish how a reader would answer a sparse request or respond
to a pause before the end of a stream. Compare the decoded file result
and frame arrays separately, excluding the echoed registry number.
Inspect the raw observations in the two prefix files and the derived
lengths in the prefix results. A disagreement leaves the data available
for analysis and fails the comparison.

## Method

Test whether a structural closing index changes the outcome of a whole read
when only the registry declaration changes. Use the identical input in
the published current and historical cases. Select both last-index
locators, a recognized locator, a short form and malformed structural
statistics as controls. Compare complete serialized read results for each
case against the corpus and across two independent engines. Hold the
reader family, profiles, access, capacities and reference encoder constant
within each pair. Keep the declaration and findings separate in the
interpretation. A registry number alone changes the serialized result.

Use the [GTS specification](https://github.com/Blackcat-Informatics/gmeow-gts/blob/37361d137c7f838e7508627f7379b198ef267600/docs/GTS-SPEC.md)
and the exact source revision bound in the script. Both implementations
share the format, input selection and expectations. They execute distinct
reader code. A matching result concerns this observation alone.

## Reproduction

Use a clean GTS checkout at the revision in the script on x86-64, with
its Python environment, Go toolchain, C compiler and reference encoder.
Set PKG_CONFIG_PATH to the reference encoder's pkgconfig directory.
Run from the isotrip root with a fresh output path.

```sh
gts=../gmeow-gts
"$gts/python/.venv/bin/python" -B examples/format-spec/study.py study --gts "$gts"
"$gts/python/.venv/bin/python" -B examples/format-spec/study.py study
```

Compare the seven generated observations and summaries with the pinned
digests using `(cd study && sha256sum -c ../examples/format-spec/study.sha256)`.
The [reproduction job](../../.github/workflows/format-study.yml) repeats
the engine executions on a clean host and retains the archive.

The second command recomputes comparisons from the archived observations
using cbor2 to compare the fifth frame in each registry. Treat the local archive as trusted input.
A disagreement exits with status 1 and retains the observations.
