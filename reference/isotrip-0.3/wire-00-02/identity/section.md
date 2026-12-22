### 9.9 Persistent anchors across revisions

The additional route `anchor-v1` produces an ordinary named RDF graph in D. It compares two complete, validated assets in distinct slots of one unit. The caller MUST authorize their order, common document IRI d, identical profile p, consistent field meanings and a policy ensuring that a record key K and generation J together never identify different entities within d. Reassigning K requires a fresh J. The graph alone cannot establish this promise. Absent authorization, inconsistent bindings, unsupported shapes or a graph inconsistent with recomputation fail the route with `E_ANCHOR`. Ordinary unit readers transport such graphs as explicit RDF without acting on them.

| Profile | Admitted structure and target | Equality witness |
|---|---|---|
| 02 | CSV with at least three fields per row. K, J and target are fields 0, 1 and 2. | Complete ordered sequence of decoded field strings |
| 01 | JSON array of flat objects, all member values scalar. K and J are `id` and `generation`. Target is the `value` member's value node. | Ordered sequence of decoded member names, kinds and §9.3 scalar values, with null distinct from any string |

K and J must be nonempty strings. Compare scalar sequences exactly. A duplicate JSON member name marks that row ambiguous. Missing or invalid identifiers or missing target mark it unresolved unless ambiguous. Index every nonempty string K in each row, including all duplicate `id` occurrences, counting a row once per K. A prior row with either defect or a nonunique K is ineligible. Report its ordinal and emit no anchor for it.

Use `base = https://isotrip.dev/0.2/`. Let a and c be the prior and next §9.1 asset IRIs. Use §3 length-prefixed strings and a single profile octet. Concatenation inside a digest joins bytes. Outside, it joins strings.

```text
A = base || "anchor/" || hex(hash(ASCII("ISOT-A1") || T(d) || p || T(K) || T(J)))
W = base || "comparison/" || hex(hash(ASCII("ISOT-C1") || T(d) || p || T(a) || T(c)))
```

In graph W assert `(W, document, d)`, `(W, priorAsset, a)` and `(W, nextAsset, c)` with IRI objects, using §9.1 predicates. For each eligible prior row assert `(A, priorOccurrence, oldTargetIRI)` and `(A, outcome, resultString)`. Use the first applicable outcome.

1. No next row with K gives `unresolved` if any next row lacks a usable key, otherwise `absent`.
2. Multiple next rows with K or an ambiguous candidate give `ambiguous`.
3. An unresolved candidate gives `unresolved`.
4. Different J gives `replaced`. Different witnesses with equal J give `changed`.
5. Otherwise use `unchanged` and add `(A, nextOccurrence, newTargetIRI)` only here.

Use the target IRIs from §§9.3–9.4 and string literals for outcomes. This exhausts W. Recompute the whole graph before using it. Retain existing assertions on their original occurrences. No outcome authorizes copying a review, equating RDF nodes or redirecting an existing claim. A is stable across record moves and value edits. W records evidence specific to this ordered pair of assets.
