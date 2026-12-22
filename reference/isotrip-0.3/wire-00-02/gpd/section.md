### 9.10 Profile 04 · Strong General-Purpose Datatype binding

**Scope.** The mapping ID is `https://isotrip.dev/0.2/gpd-2007-v1`. Its token is `gpd-2007-v1`. Its reference is ISO/IEC 11404:2007, edition 2 [GPD]. It separates the value domain, the structure of a value and the carrier representation. The notation below belongs to isotrip. The target is an indirect mapping in the sense of §4.2 and clause 11 of [GPD]. Passing this profile alone establishes conformance only to this isotrip profile. No general GPD declaration parser, new ISO encoding, or support for any later edition is implied.

A Reader MUST implement and validate every case below before committing any containing unit. Writers MUST support construction and validation of a binding for each admitted type. Converters and Web MUST also provide both directions of `gpd-values` (§9.10.4). Plain JSON, CSV and RDF remain legal without such a declaration. A type-dependent request MUST specify a binding or supply schema text and source for constructing one. A missing, conflicting, stale or unsupported contract MUST fail. An application MUST NOT use packing tags, field names, the apparent spelling of a number or assertions in unrelated graphs as an implicit type authority.

#### 9.10.1 Binding bytes, scope and authority

A binding is a separate ASSET at key b, profile `04`, media `application/json`. Its source is a UTF-8 JSON array of exactly six strings under §9.3 lexical rules. The fields in order are as follows.

| Index | Required value |
|---|---|
| 0 | Literal token `gpd-2007-v1` |
| 1 | `dec(k)` of one earlier asset, 1 ≤ k < b |
| 2 | `"1"` for profile 01 JSON or `"2"` for profile 02 CSV. Require the actual profile and media to match. |
| 3 | `hex(hash(source[k]))` on exact reconstructed source bytes |
| 4 | `hex(hash(UTF8(S)))` on the unescaped schema text S |
| 5 | S, one complete JSON type expression in the grammar below |

Require lowercase 64-digit hashes. S contains no leading BOM. Do not normalize, re-indent, sort or reserialize S when verifying its pin. Its exact UTF-8 bytes are the schema artifact. A different wrapping escape of the same S preserves its pin but can change the binding asset's own bytes. At most one binding per k is permitted. Validate all bindings even if the requested view would omit their values. No forward, recursive, external or executable schema reference is defined.

A request MAY supply a nonempty set of expected `(k, schemaHash)` pairs, with distinct k. A typed request relying on an externally negotiated schema MUST supply its pin. Require every expected pair to be present and equal before use. Rewriting both an input and its self-description cannot establish an independently promised type. Recheck a binding after any edit. The expected pin and a trusted commitment to the source have distinct purposes.

In addition to §9.1, emit exactly five statements on the binding asset IRI in its own view. Predicate `binds` points to the IRI of asset k, `mapping` to the mapping IRI above, `sourceProfile` to the numeric profile as an integer, `schemaHash` to field 4 as a string and `schema` to S as a string. Do not change the target's generated facts. Field ordinals and JSON value locations still refer to §§9.3–9.4. T5 carries both complete A rows. An unadorned source extraction recovers neither the binding nor its authority.

#### 9.10.2 Type expressions and atoms

Use nonempty JSON arrays of the exact shapes shown. Words in quotes are fixed strings. Other names denote arguments. No other items, maps, bare numbers or nulls occur in the schema. Parameters L and H are canonical decimal integer **strings** matching `(?:0|-?[1-9][0-9]*)`, L ≤ H. f is a `dec` string in 0 through 38. Names and labels are nonempty Unicode scalar strings, pairwise distinct within each list by scalar equality. Comparisons and regular expressions below consume whole fields. No trimming, normalization, locale, best-fit conversion, overflow, wrap, clamping or rounding is permitted.

An input value is a native JSON node or a decoded CSV field. A JSON number is tested on its exact token. JSON inputs for `integer`, `range` and `scaled` MUST be numbers. A Boolean MUST be a JSON Boolean. All other atoms MUST be JSON strings. CSV uses the indicated lexical forms as strings. Tree refers to the typed result in §9.10.4. “Decimal integer” in a tree means a canonical string as for L and H. Tree strings are decoded JSON strings, never JSON binary floating-point numbers.

| Expression | GPD correspondence and admitted input | Tree value |
|---|---|---|
| `["boolean"]` | Boolean. CSV permits only `true` and `false` | JSON Boolean |
| `["integer"]` | Integer, mathematically unbounded. `[+-]?[0-9]+` | Decimal integer |
| `["range",L,H]` | Inclusive Integer range. Same grammar, L ≤ value ≤ H | Decimal integer |
| `["scaled",f,L,H]` | Scaled with radix 10, factor f and range restricted by coefficient. `[+-]?[0-9]+(?:\.[0-9]+)?` and c = input × 10^f an integer in [L,H] | Decimal integer c |
| `["rational"]` | Rational. `[+-]?[0-9]+/[0-9]+` with positive denominator | Reduced numerator, slash, positive denominator, both canonical. Zero is `0/1` |
| `["text"]` | CharacterString over Unicode scalar values. No collation applied. Empty allowed | Identical scalar sequence |
| `["enum",label,…]` | One or more unordered state labels. Exact membership | Matching label |
| `["octets"]` | OctetString. Canonical padded Base64 including zero pad bits as in §10.2 | Same Base64. Equality is octet equality |
| `["utc"]` | Restricted Date-and-Time. Proleptic Gregorian, years 0001–9999, UTC, second precision | Identical valid string `YYYY-MM-DDThh:mm:ssZ` |

For `utc` require zero-padded ASCII fields, valid day of month including the Gregorian leap-year rule, hours 00–23, minutes and seconds 00–59. Reject offsets, leap seconds, abbreviated dates and fractions. For scaled values multiply exactly in base ten. Surplus zeroes after the declared scale are harmless. Nonzero surplus digits fail. An exponent token fails even when mathematically integral. The JSON grammar rules out a leading plus and redundant integral zeroes in numeric tokens. Negative zero has one mathematical zero value here. Preserve a negative zero spelling through source recovery.

#### 9.10.3 Constructors and native bindings

| Expression | JSON domain | Tree representation |
|---|---|---|
| `["sequence",T]` | Array of zero or more T in order, repetitions retained | Array of corresponding trees in order |
| `["record",[name,mode,T],…]` | Object with only declared members. At least one declaration. Mode `"!"` requires one occurrence, `"?"` permits zero or one | Array in schema order. Each slot is `[]` if absent or `[tree]` if present |
| `["choice",[label,T],…]` | At least one declaration. A two-element array containing a declared label string and a value of that alternative | Two-element array of label and corresponding tree |
| `["nullable",T]` | Null or T. T MUST NOT itself be nullable | Null or the T tree |

Reject any duplicate decoded JSON member name under this mapping, including aliases via escapes. Record order in the source is a property of the original JSON. The tree orders by declaration. `[]`, `[null]` and `[""]` as record slots denote absence, present null and present empty text respectively. Missing and null each have their own discriminant. Constructors are finite, acyclic and fully expanded. A required component may itself carry a nullable type. No default field values exist.

A CSV schema MUST be a sequence of records, all fields required and atomic. Map column j to declaration j. Every row MUST have exactly the declared width. A zero-byte file produces an empty sequence. No row is skipped. The schema supplies the types of columns even for an empty sequence. An empty field has no special null meaning. A quoted numeric field undergoes the same lexical check as an unquoted field. A CSV header with nonnumeric labels prevents a numeric schema covering those fields even if its physical encoding uses a separate header part. Selecting a derived headerless table requires an explicit new source and mapping.

#### 9.10.4 Bidirectional typed view

Use route `gpd-values`, scope `asset/k` with its binding, equality `typed`. Output one UTF-8 JSON array `["gpd-2007-v1",schemaHash,S,tree]` without a BOM. Writers avoid insignificant outer whitespace. Readers accept JSON whitespace. Check the exact pin and recursively validate all fields including canonical tree spellings. Compare the mapping token, exact S and typed tree. Verify the pin even when S is already known. Two equal values under different declarations do not satisfy `typed`. A matching pin alone does not establish tree equality. Apply a numeric digit limit separately to each schema bound, input number, scaled coefficient, rational numerator and rational denominator before reduction. Count all digits including leading and trailing zeroes, excluding signs and punctuation. Apply it again to a rendered representative before committing an inverse.

On inverse, produce a new profile 01 JSON asset at key 1 and its profile 04 binding at key 2. Emit object members in declaration order, omit absent fields, remove record slot wrappers and reconstruct arrays and choices recursively. Emit integer and range strings as their number tokens. Render a scaled coefficient with exactly f fractional digits, padding a leading integral zero as needed. Render zero with no sign. Emit Boolean and null directly and all other atoms as strings. Use UTF-8 without BOM. Preserve S exactly in the new binding. Check that reapplication yields the original typed view. When given a CSV-origin tree, this inverse still produces a JSON representative. A request for original syntax, order, source medium, overlay, certification evidence or exact bytes requires the original unit or an independently verified complement.

For example, with `["scaled","2","-999999","999999"]` the CSV spellings `+01.2` and `1.20` map to `"120"` and re-emit as JSON `1.20`. With `["text"]` the strings `0011` and `11` remain distinct. A binding for station data can use the following S.

```json
["sequence",["record",["station","!",["text"]],["utc","!",["utc"]],["temperature_c","!",["scaled","2","-999999","999999"]],["humidity_pct","!",["range","0","100"]],["site","!",["enum","north, exposed","south, sheltered"]]]]
```

For the single line above, excluding the final newline, the schema hash is `464a622af2d176fecb18a1a93161f850b21d8a2b7e6b3c8b6f81a4b6119bef67`.

#### 9.10.5 Mapping statement and limits

For [GPD] clause 11, **outward** maps an isotrip typed value to its indicated GPD domain. **Inward** maps a member of that domain to the typed value for a supplied declaration. Both directions are required for every instance above within declared resource limits. The internal datatype includes S and its path in S. Fix these before mapping. The outward function interprets the tree by the tables. Inward uses the unique reduced, canonical or structural tree shown there. Reverse-inward is defined on that image only. Distinct declarations can project to the same mathematical value. Retaining the declaration is required for reverse type identity. The source-to-tree projection is generally many-to-one.

- For Integer, ranges, Scaled and Rational, use exact mathematical equality and numerical order. Characterizing comparisons and arithmetic are interpreted in the corresponding mathematical domain. Respect range, scale and partiality of operations. No implicit rounding operation is authorized at this boundary. Unbounded integer and rational domains are countably infinite. The two bounded coefficient domains contain H − L + 1 members.
- Boolean has two values. State cardinality is the number of labels. Text and octets are finite sequences with equality and indexing by their respective components. Both sequence spaces are countably infinite. UTC values have chronological order and finite cardinality given by valid days times 86,400. This binding introduces no host-specific ordering on labels, strings or composite values.
- Use Record for named fields, Sequence for ordered collections and discriminated Choice for alternatives. Model optional membership by a two-alternative choice of absent or payload, and nullability by a separate choice of null or payload. Each empty alternative has one value. Preserve construction, discrimination, selection, membership, length and indexed access as applicable. Record cardinality is the product of field cardinalities including the absent cases. Choice cardinality is the sum of alternatives. Equality is componentwise including discriminants and multiplicity. Composite values are exact and nonnumeric.
- Apply no other inward or outward mapping for any clause 8 or 10 type, generator, parameter range or extension outside these correspondences. In particular, approximate Real, Complex, object references, general temporal precision, sets, bags and multidimensional arrays have no automatic mapping. A binary64 bit pattern can be preserved as octets only under an explicit bytes contract. It acquires no Real semantics by that operation. Language tags, directions and unknown RDF datatype IRIs remain under §2. A JSON number is never by itself evidence for a GPD Real declaration.

A further typed bridge MUST publish its edition, type identity and parameters, direction, operations, representable domain, preserved equality and order, bounds, cardinality, exactness, numeric character, mandatory components, exceptions and recovery witnesses. Distinguish total support for a type from successful checking of one instance. A bare int64 field cannot carry the full unsigned 64-bit domain. A bare binary64 number cannot carry arbitrary integer distinctions. Check actual representability and require an inverse preserving the declaration for `typed`. An explicitly authorized weaker result is a separate `view`. It MUST list changed types, values and lexical evidence individually. The profile contains no unit-of-measure conversion or assumption about business semantics.

Use `E_SCHEMA` for invalid contract structure, unknown editions or invalid type expressions, `E_BIND` for missing or conflicting associations, wrong pins or source mismatches and `E_TYPE` for domain, lexical or tree violations. Preserve underlying profile syntax failures and `E_LIMIT`. Do not downgrade an invalid contract to an opaque asset. A typed partial selection cannot imply whole-binding validation until the full binding and source have been validated for that exact commitment.
