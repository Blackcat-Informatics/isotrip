<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Evidence by claim

Use [Core §8](../fidelity/isotrip-fidelity-0.3.md) and
[binary §13](../protocol/isotrip-specification-0.3.md) as the authorities.
The tables below index requirements for future qualification. They report
no passes.

## Binary cases

| Evidence | Behavior to observe |
| --- | --- |
| B01–B02 | Headers and minimal units, empty graph declarations, term identity, shared blanks, nesting and literals |
| B03 | Vectors, codecs, preloads, priors and malformed references |
| B04 | All small Stream splits and truncations, RESET, cancellation and sequence boundaries |
| B05 | Cross-mode repacks preserving unit and asset equality |
| B06 | Independent generated triples, duplicate keys, ownership conflicts and extraction |
| B07 | Compact selectors, limits, malformed prefixes and eligible cross-mode exchange |
| B08–B09 | Mixed asset layouts, split sources, reversible columns and spelling exceptions |
| B10 | PAGE placement, blank sharing, empty graphs and partial query scope |
| B11 | Typed constructors, pins, presence, precision and late binding violations |
| B12–B13 | Ranges, offer selection, unavailable dependencies and independent pricing of writer trials |
| B14 | Predicate layout dictionaries, graph catalogue and numeric joins against term comparisons |
| B15–B17 | Field codec, provisioned endpoint and gateway obligations assessed separately |
| B18 | Negotiated exchanges, reports, independent acceptance and refusal, recovery without hidden state |

## Fidelity cases

| Claim | Checks to include |
| --- | --- |
| Converter | Each permitted method and disallowed alternative, unauthorized loss, direction, late failure, cancellation, limits and sink visibility |
| Verifier | Reopen valid outputs, then change a request, target, pin, method or witness |
| Composition | Check order, intermediate identity, selection, witness availability and an earlier unrecoverable distinction |
| U and U.6 | Compare datasets and ordered assets, validate all bindings and distinguish instance checks from domain coverage |
| T | Exercise empty and populated tables, declaration order and malformed rows |
| N | Exercise the selected native grammar, refusal boundary and an edited result |

Select cases for the precise role, direction, options and limits. A single
mode claim still needs all required cases for that mode. Use the
[observation procedure](../../conformance/README.md) to publish denominators
and retain a counterexample distinguishing each equality from a weaker one.
