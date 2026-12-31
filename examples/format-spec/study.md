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

Use the [GTS specification](https://github.com/Blackcat-Informatics/gmeow-gts/blob/main/docs/GTS-SPEC.md)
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

The second command recomputes comparisons from the archived observations
using cbor2 to compare the fifth frame in each registry. Treat the local archive as trusted input.
A disagreement exits with status 1 and retains the observations.
