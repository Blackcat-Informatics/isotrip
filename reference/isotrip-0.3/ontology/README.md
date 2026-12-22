# Reading GMEOW Logic by numeric ID

This experiment uses the 19,541 distinct statements from GMEOW Logic whose subjects are IRIs and whose objects are IRIs or literals. The source module has 25,171 distinct statements. The projection excludes every statement containing a blank node or a triple term. See `whole.py` and `whole-results.json` for the separate full-graph experiment.

## What the bytes buy

The projection has 3,105 subjects and 133 predicates. It uses 3,299 dictionary IRIs, 7,940 language-tagged literals and 164 other literals. Sorted UTF-8 N-Triples takes 4,300,370 bytes. A single Zstandard level 6 frame of that text takes 487,898 bytes.

| Physical layout | Packed bytes | Packed with optional Zstd | Records | Directory bytes with Zstd |
|---|---:|---:|---:|---:|
| Single PAGE | 1,664,415 | 418,646 | 1 | 38 |
| One GROUP per predicate | 1,627,997 | **417,705** | 267 | 9,506 |
| One GROUP per predicate, IRIs in their own DICT | 1,628,045 | 418,843 | 268 | 9,543 |
| One GROUP per exact set of predicates | 1,657,287 | 462,300 | 1,331 | 47,174 |

All archive totals include the header, record framing, directory, digests and trailer. The two text controls carry the same RDF terms without an archive directory. The smallest archive saved 70,193 bytes against the compressed text, about 14.4%. The compressed shared dictionary alone took 378,492 bytes. Many small groups also cost space here because each record requires a directory entry.

All layouts assign local IDs in the same deterministic order, with front-coded IRIs first. PAGE packs four vectors in predicate, subject, object row order with a constant default graph. GROUP uses gap-coded subject and predicate IDs and bit-packed object IDs. Multi-valued properties also carry a packed count of extra objects per row. The Zstd variants keep raw records when compression at level 6 fails to reduce their size. The split layout moves the literal entries into a second DICT. All eight archives resolve to the same logical RDF set under the separate Node reader.

## A selection and a join

The first pattern finds directly asserted subclasses of `logic:LogicConformanceFailure`. The second keeps only subjects explicitly typed as `logic:Category`. These constants were selected after inspecting the data. The query below describes the two operations performed in Python.

```sparql
PREFIX logic: <https://blackcatinformatics.ca/logic/>
PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
SELECT DISTINCT ?s WHERE {
  ?s logic:subClassOf logic:LogicConformanceFailure .
  ?s rdf:type logic:Category .
}
```

The reader maps the four constants to archive-local IDs once. It scans 77 pairs of numeric subject and object IDs for the first predicate and finds 24 subjects. The join scans 3,669 pairs for the second predicate and intersects matching subject ID sets. Five remain. The resulting local names are BrokenToolRegistration, DevToolSurfaceFailure, UnadvertisedResourceRead, UnadvertisedToolInvocation and UnloadedEngineSegment. The test compares both complete relations and both answers with the input terms. It does no inference or general SPARQL execution.

| Read with verified archive layout | First pattern cold | Both patterns cold | First pattern warm | Both patterns warm |
|---|---:|---:|---:|---:|
| Shared DICT | 388,247 | 390,788 | 197 | 2,738 |
| Separate IRI and literal DICTs | **28,288** | **30,829** | 197 | 2,738 |

Separating the dictionaries costs 1,138 archive bytes and lets this query skip all literal entries. The split cold read includes an eight-byte header, 44-byte trailer, 9,543-byte directory, 18,496-byte IRI record and either one or two GROUP and COLUMN pairs. The warm scenario retains verified metadata and the required term dictionary at the same root. The two-pattern amounts include the first pattern.

An in-memory range adapter counts disjoint extents, assuming known length and a previously validated archive root. It checks the directory root and each selected record hash. The full validation pass establishes unique term IDs, IRI-only IDs for these relations and one group per predicate. The generic wire format does not guarantee those properties. Partial reads alone cannot demonstrate completeness. No bytes for validation, HTTP, external pins or cache population are charged to warm reads. `results.json` records roots, file hashes, answer IRIs and exact ranges. This lab measures transferred bytes. It makes no claims about resident memory, query latency, browser execution or a production engine.

## Reproduce

Use Python 3.11 or newer, zstandard 0.25.0 and Node 24.24 or newer. From this directory run the following commands.

```sh
python3 -m pip install -r ../wire-00-02/requirements.txt
python3 run.py
```

An optional first argument identifies a different path to the same wire kit. The script reads `input.json`, emits the sorted N-Triples, its compressed form and eight archive examples, and rewrites `results.json`. It uses the local fixture encoder, cursor and Node reader. No Turtle parser or network access is required for this step. `extract.py` describes the separate fixture preparation. All measurements are specific to this source and these layouts.

## Complete graph and provenance

See [whole.md](whole.md) for the six layout trials and two source-retention controls on the complete extracted graph. See [engine.md](engine.md) for the two-dictionary [engine.itp](engine.itp), numeric joins, quoted terms, negative controls and the local cache. Use `python3 whole.py` and `python3 engine.py` here, or `python3 -B check.py --full` at kit root to rebuild in isolation. The default and full checks use frozen extractions.

The included [module.ttl](module.ttl) is an unchanged copy of [GMEOW Logic](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/slices/grounding/logic/module.ttl), © 2026 Blackcat Informatics® Inc., [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) under the [ontology terms](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/LICENSE-ontology). The Git blob is `f86acb2513a73b8504275d7b4b52c9a64f295f37`. The derived graph fixtures, term ordering, projections, compressed representations and query results in this folder were prepared for these experiments. The transformation preserves the source file separately and extracts the graph using a fixture-specific rewrite of 221 quoted objects, followed by restoration of the quoted terms. The smaller projection drops every statement involving a blank node or a triple term.

`extract.py` documents that one-off preparation. Running it directly requires libraptor2 and overwrites the extracted graph files. Its pinned input and extraction assumptions are deliberate. Independent RDF 1.2 parsing of the original source is still a useful separate check. The offline reproduction starts with the extracted graphs. No entailment or rule execution is performed.
