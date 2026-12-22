# isotrip 0.3 · Implementation and experiment kit

**22 December 2026 · Normative drafts and reproducible experiments**

Read the [proposal](isotrip-proposal-0.3.md) for the product, measurements and 48-format roadmap. Implementers can start at the [binary specification](isotrip-specification-0.3.md) and use [the fidelity contract](isotrip-fidelity-0.3.md) for the value model, typed bindings and conversion evidence.

The .itp files use revision `00 02`. The Radio-1 datagrams have a different boundary and are selected explicitly. The kit consists of bounded fixture implementations. Use trusted test inputs. It makes no production readiness, complete role, 48-adapter, hardware, browser or ISO certification claim.

## Try these first

| Question | Artifacts and tests |
|---|---|
| How much of a real ontology must I load? | [GMEOW Logic archive](ontology/engine.itp) · [numeric queries](ontology/engine.md) · [record extents and answers](ontology/engine.json) · [full graph alternatives](ontology/whole.md) |
| Can I keep a CSV, a declaration and one review? | [1,601-byte Archive](wire-00-02/query/annotated.itp) · [source](wire-00-02/gpd/station.csv) · [schema](wire-00-02/gpd/station.schema.json) · [comparison with ZIP and tar](binary-study/README.md) |
| Does repacking change the logical value? | [Stream](examples/to-stream.itp) · [returned Archive](examples/to-archive.itp) · [ledger](examples/trip.json) · [first step report](examples/to-stream.report.json) · [end-to-end report](chain/repack.report.json) |
| Which observations survive a truncated feed? | [13 plans](stream-study/README.md) · [detailed counts](stream-study/results.json) |
| What does a field device send? | [Seven-byte datagram](examples/reading.bin) · [provisioning context](examples/radio-context.json) · [C99 codec](radio/README.md) · [gateway Archive](examples/radio-archive.itp) · [gateway Stream](examples/radio-stream.itp) |
| What evidence travels outside that packet? | [Collection request](radio/evidence/radio-collect-1.request.json) · [collection report](radio/evidence/radio-collect-1.report.json) · [emission report](radio/evidence/radio-emit-1.report.json) |
| Can I check a native exchange without isotrip bytes? | [CSV](examples/input.csv) · [JSON](examples/matrix.json) · [shape](examples/shape.json) · [residual report](examples/residual.report.json) · [refusal](examples/refuse.report.json) |

## Reproduce locally

Use a fresh extraction. The native matrix example needs only Python 3.11+ with assertions enabled. Run in the directory containing this README.

```sh
python3 -B exercise.py --native
```

The smoke and full commands below use Python 3.11+, python-zstandard 0.25.0, Node 24+, a C99 compiler, GNU binutils and a POSIX shell. The full run also builds the older scalar native probes with a C++20 compiler. Install the Python dependency once in the active environment if needed. The checks can then run offline.

```sh
python3 -m pip install -r wire-00-02/requirements.txt
python3 -B check.py
python3 -B check.py --full
```

- The smoke run checks the release manifest, four complete wire examples, the Radio-1 context, seven request/report pairs in `examples/` the two-step report in `chain/` and the two gateway pairs in `radio/evidence/`. It exercises the native mapping, binary repack, gateway and C99 codec, including negative cases. Run `sh radio/run.sh` alone for the standalone C probe.
- The full run also reproduces 17 study outputs in isolation, then runs the preserved earlier wire laboratory and compares 230 rebuilt files. These counts describe output files, not independent conformance cases. No network, general Turtle parser or ontology engine is needed.
- The reference environment was x86-64 Linux, Python 3.12.16, zlib 1.4, python-zstandard 0.25.0 with libzstd 1.5.7, Node 24.24.0 and GCC/G++ 14.2.0. The full comparison includes compressor bytes and recorded runtime versions. Other implementations can produce legal encodings that differ from these files.
- The check scripts work in temporary directories. Directly running individual generators may overwrite their own fixtures. The top-level `SHA256SUMS` lists every other distributed file, including the manifests inside historical kits. It checks local consistency. An independent trusted copy is required to establish provenance.

## Interpretation and provenance

The [ontology notes](ontology/README.md) identify the source revision, licence and the fixture-specific extraction. Only GMEOW’s Logic module was used. The studies measure delivered bytes, selected ranges and logical results against frozen graphs. They exclude actual inference, resident memory, browser timing, hardware airtime and link framing. The C code handles field packing alone. The gateway tests model an externally authorized context. They send no radio traffic.

The [wire laboratory](wire-00-02/README.md) is preserved as an earlier release with its own specifications, sources, third-party notices, prior experiments and 0.1 baseline. Its browser implementation roles, old report shape and release gates are historical. For 0.3 the three documents at this directory level take precedence. File grammar compatibility does not extend old role claims automatically. The two step reports and the outer pair in `chain/` are checked by `composition.py`, including five invalid paths. It does not implement a general route planner, arbitrary composition verifier or a complete Rust library.

