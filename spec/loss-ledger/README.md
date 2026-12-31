<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Preservation and loss ledgers, language 1

This normative companion defines `isotrip-ledger-1`. A preservation request
selects obligations from a mapping contract. A projected ledger forecasts
the effect of that request. A realized ledger records what the receiver
can verify. The three documents have separate identities. Retain all three.

Apply [Fidelity §§2–6](../fidelity/isotrip-fidelity-0.3.md) to selection,
ordering of methods, limits, staging and both comparisons. Consume the
obligations of [computable profiles §6](../profiles/README.md) for profile
operations. A ledger adds no fields to the closed edition 0.3 grammar.

## 1. Contract and request

Before offering a direction, fix both endpoint revisions, ordered pin
closures, interpretation, codecs, admitted domain, selection, resource
bounds and occurrence correspondence. Define the forward view, return
comparison, inverse per method, evidence serialization and refusal conditions.
Identify every feature the primary guarantees, can omit or must reject.
List each exclusion separately. A narrower return scope requires a new
request. A missing feature within scope cannot become an exclusion.

For each feature, fix the source locator, test and GMEOW distinction.
A profile field uses its declared distinction, including null slots,
order and type parameters. Also enumerate applicable facts by predicate
and assessments by rule IRI with their premises and provenance. Compare
the actual objects and rule states under pinned definitions. Matching
numeric values alone proves neither method nor evidential support.

The portable binding uses the JSON lexical and pin rules in
[Profiles §1](../profiles/README.md). Require exactly the members below.
Every document has `language` equal to `isotrip-ledger-1` and a `stage`.
A digest is 64 lowercase hexadecimal digits of SHA-256 over exact file
bytes. Verify commitments before use. Retain exact controls, inputs,
declarations and output files. Resolve only independently authorized pins.

| Request member | Required value |
| --- | --- |
| `stage`, `mapping` | `stageContract` and a versioned directional mapping from §4 or another independently agreed immutable definition |
| `input`, `context` | Source digest and ordered array of profile pins in dependency order. For two profile endpoints concatenate the closures in direction order, retaining shared pins in each. When a supplied catalog defines the selected mapping, append the catalog pin after the closures. Then append the physical pins of authorized storage overrides in endpoint order and any replacement dataset intermediary pin. For native dataset routes use the ordered pins of [the dataset report](../fidelity/isotrip-fidelity-0.3.md#n3-native-rdf-bindings). The mapping fixes their boundaries. |
| `scope`, `forward`, `recover` | Selection name, nonempty ordered array of required primary feature keys and named return comparator |
| `methods`, `allowLoss` | Nonempty array of permitted Fidelity §3 methods and array of explicitly waived return feature keys |
| `control` | Digest of the corresponding 0.3 request when applicable, otherwise null |
| `exclusions` | Array of excluded classes from the mapping. Inherit these at both later stages. |

Require distinct elements within each selection, waiver, exclusion and
method list. Reject unknown keys or incompatible controls. Authorization
is bounded by the receiver's policy and the request. A loss requires both
`irreversible` permission and its specific waiver. No waiver applies to the
forward comparison. No ledger grants retrieval, execution or edit rights.

### Receiver selection for interpreted rows

The [request declaration](../../crates/isotrip-format/src/contract.rs)
binds the twelve roles above to distinct member names. Each member is
required. A declaration may allow an absent waiver list to mean an empty
list. It also lists the losses that a request may waive. The installed
declaration lists none. These directions return the entire interpreted view,
so an admitted waiver changes no recovery. The control is null.

The declaration assigns the language and stage discriminators, the scope
label and the names for the physical and lexical exclusions in that order.
Its vocabulary pairs each request spelling with one recovery method. No
two spellings denote the same method. A publisher can exclude methods
while retaining their names so a reader can identify a refused request.
Discovery lists the intersection of the admitted methods and each mapping
in mapping preference order.

The host selects a pin under [local authority](../../examples/format-exchange.md#select-a-preservation-request).
The permission names in the command and the method names in evidence
remain fixed. Apply the vocabulary only inside the request. Intersect
the requested methods with the mapping and host permissions before
selecting the first available method.

## 2. Projection and realization

Each later document has `request` (request digest), `coverage`, `entries`,
`method` and `witness` in addition to language and stage.
For interpreted rows the installed request definition is implicit.
For any other pin, include `contractDefinition` in both ledgers as
`[id, revision, digest]`. Recompute both documents under the receiver's
selected definition during verification and recovery. A different pin
fails comparison even when the definitions assign identical meanings.

* For `stageProjected`, inspect the source within the declared coverage.
  Use `shape` for schema and row count or `instance` for full inspection.
  Name the candidate method and required witness format, using null for
  an unresolved method or no known witness. A prediction grants no waiver.
* For `stageRealized`, add `projection` (projected ledger digest), `status`,
  `error`, `primary` (output digest) and `report` (corresponding 0.3 report
  digest or null). A `committed` result requires `instance` coverage,
  null error, actual method and a primary. Set `witness` to
  `[format,digest]` for one delivered residual or archive, otherwise null.
  This binding requires a single external file for each such method.
* A `refused` attempt precedes provisional delivery. An `aborted` attempt
  invalidates every provisional result. Use the applicable error code and
  set primary, method and witness to null. Keep prospective entries with
  their actual inspection coverage and no verified return. Deliver no product.

An entry is `[key,step,certainty,primaryGaps,returnGaps]`. Use canonical
unsigned decimal strings for zero-based ordinals. Identify an occurrence
by the bound mapping, source selection, key, locator and originating step.
Use step `"0"` for one mapping. Enumerate keys once per origin in contract
order. Each gap list gives distinct affected locators in source order.
Its length is the count. Use null for unknown, including incomplete
inspection. An empty list means known zero within the stated conditions.
Only a verified empty list establishes zero on actual delivery.

The first list compares the primary alone with all selected features,
including those only required on return. The second records distinctions
still missing after the selected inverse. For an irreversible result
record each foregone distinction there. Only these remaining losses go
in a successful single-step 0.3 report. Keep original step reports intact.

| Certainty | Evidence |
| --- | --- |
| `guaranteed` | Contract proof for the full admitted domain under the pinned context |
| `conditional` | Mapping condition named by the key, pending admission and successful delivery |
| `observed` | Complete input inspection for this instance, assuming the proposed products arrive intact |
| `unknown` | Unresolved, both gap lists null |
| `verified` | Reopened products and completed comparisons on this instance |

Use the first four for forecasts or prospective entries on failure.
A forecast never substitutes for a domain proof or a verified count.
Require verified entries with both counts known on commit. Resolve every
condition and recompute both lists, including features absent from the
output. Compare by key and locator with the bound forecast. Fail a false
guarantee, an incorrect observation or a violated prediction whose
conditions held. A newly discovered gap must satisfy the original policy.
An unexpected forward failure or unauthorized remaining loss fails
`E_LOSS`. Do not downgrade a failed check to a weaker method.

## 3. Receiver and composition

1. Verify request authority, stage links, controls and available evidence
   against the pinned context. Recompute the forecast at its stated
   coverage. For a refusal or abort verify the cause, prospective entries,
   invalidation of any provisional results and absence of committed
   products. Stop there. No primary or inverse check applies.
2. For every commit, validate the entire source and profile closure.
   Reopen the primary and compare it independently with the source
   projection. For an irreversible commit require at least one actual
   loss, explicit permission for that method and an exact feature waiver
   for each remaining loss. Verify there is no witness or return claim.
3. For a reversible commit check delivery, format, association and digest
   of each required witness. Invert using only the primary, required
   evidence and permitted context. Compare with the original only after
   inversion. For an archive also regenerate and compare its projection.
   Fail missing or substituted evidence with `E_EVIDENCE`. A source digest
   alone cannot verify an entire exchange.
4. Recompute the classification and entries before accepting any commit.

For composition supply a separate outer triple of documents and an
ordered array of step triples, each triple holding request, projection
and realization digests in that order. Bind the array digest as
additional member `steps` of the outer realization. The outer mapping
fixes the ordered directions. Apply the status and method rules above
to each step and the outer result. Check Fidelity §5.2 joins, authority
and retained products at every completed step. Reject broken chains
with `E_CHAIN`. A failed step prevents an outer commit.

Map locators back to the outer selection. Retain each gap and exclusion
at its first step in the step evidence. Carry its original index into
the outer entries. Count a propagated gap once. For an unaffected
feature use the first step testing it. For every outer commit recheck
forward equality on the final primary. For an irreversible outer result
check each remaining loss against the outer waivers. For a reversible
outer result run inverses in reverse order or a specified direct inverse
using delivered evidence. Recheck the original return comparison and
permissions. A realized irreversible step prevents an exact preservation
claim for the composite mapping. Report any separate archival recovery
with its actual method.

For example, repacking a flat export can preserve both columns exactly.
The missing method still originates at step `"0"`. A final temperature of
289.120 in place of 289.125 fails the outer comparison even if the repack
faithfully copied an already rounded value.

## 4. Worked directional contracts

**Text matrices.** Use the cell and spelling features of the selected
matrix mapping. Compare the ordered strings at each coordinate. Count
each difference from the canonical quote choice at `[row,column]` and
each different record separator at `[row,"ending"]`. Only the spelling
feature admits a waiver. For the installed `csv-matrix-1` mapping in
Profile N §N.1, select `document`, require `cells` (Datatype) and recover
`source`. The feature `csv-syntax` (Lexical) counts bare cells and
endings other than CRLF. See the
[CSV execution](../../examples/csv.md).

**Declared projection.** An import of the registered catalog can project the
interpreted rows of one profile onto a delimited text. The import declares
the selected fields with their predicates and value ranges, the unit, the
layout of the text, the recovery methods in order of preference and the
names of the residual and the archive. The
[installed import](../../crates/isotrip-format/examples/distribute.rs) of the
[climate profile closure](../../examples/ledgers/climate.request.json) is
`climate-flat-1`. Input evidence is the JSON row array under Profiles
§§3–4. Exclude Physical layout and Lexical source spelling. This operation
tests no physical codec. Empty input produces zero bytes. Compare the
selected values exactly and independently of witnesses. Refuse any
additional primary requirement, even with an archive.

Recover the archive name by requiring equal ordered typed rows under the
same pins, including keys, nulls and lists. Regenerate and compare the
facts, premises and assessments. The `exchange-residual` definition owns
the bytes of the residual: its declared name, then one ordinal with the
remaining cells for each output row in order. Insert the parsed fields in
declaration positions. Check every resulting row and association. One
field alone is not a key. An archive is the original evidence file.

Account for fields in declaration order, distinct fact predicates in
UTF-8 order and then the rule IRI. Use the source row ordinal as locator.
Only the selected fields survive independently. All other slots,
including nulls, and every subject-bound fact lose their association in
the primary. Classify type as Semantic, unit as Dimensional, observed
feature as Contextual, observation type as Epistemic, method as
Observational and assessment as Inferential. Shape inspection predicts
one omitted occurrence per row for each missing field and fact here.
Assessment count requires identifying target roles. See the
[climate execution](../../examples/climate.md).

## 5. GMEOW core binding

Use the [core interchange contract](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/core/interchange/docs.md).
Names below use `https://blackcatinformatics.ca/gmeow/`. A pin identifies
a `ProfileRevision`. Bind the `DirectionalMapping` to its ordered endpoints.
Resolve each zero-based step ordinal against the ordered mapping path.
Set `originatingStep` to the `DirectionalMapping` at that position and
retain the ordinal to distinguish repeated uses of a mapping. Apply this
correspondence at all three stages.

| Ledger evidence | GMEOW terms |
| --- | --- |
| Contract rules selected by the request | `PreservationClaim` with extent and evidence. Potential omissions generate `stageContract` entries with unknown counts until established. |
| Each primary or return gap list | Separate `FidelityLossEntry` with `ledgerStage` equal to the document stage, `entryMapping`, `originatingStep`, `affectedFeature` (`distinction` plus category), `entryKind` (`entryLoss` or `entryExclusion`), `lossCondition`, `lossLocation` and `lossEvidence`. Retain comparison side and key with the entry identity. |
| Count | `countKnowledge` is `countKnown` with `lossCount`, or `countUnknown` with no count. |
| Inverse | `RecoveryObligation` with authorized context, required witness and section law for reversible returns. Map methods to `recoveryIntrinsic`, `recoveryResidual`, `recoveryArchival` or `recoveryIrreversible` via `recoveryMethod`. Record actual waivers with `authorizedLoss`. |
| Realization | `ExchangeReport` with `reportMapping`, `reportEntry` and `reportStatus`. Use `reportCommitted` with `deliveredProduct` or `reportRefused` with refusal code, retaining the local distinction between refusal and abort. |
| Witness | Link `ExchangeReport` to the actual `RecoveryWitness` via `deliveredWitness`. Check its `witnessFormat` and match the recomputed `witnessDigest` to `committedWitnessDigest`. |

Map `E_LOSS` to `refusalLoss` and `E_EVIDENCE` to `refusalEvidence`.
Other failures require the applicable refusal term and the exact local
code. Graph consistency checks declarations. Independent verification also
requires §3 replay. A successful instance supplies `extentCheckedInstance`
evidence. It establishes no domain-wide law.
