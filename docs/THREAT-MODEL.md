<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Threat model

The assets at risk include original file bytes, RDF identities, measurement
units, conversion results and the resources of the receiving system.
An input can be incomplete, inconsistent or supplied by an untrusted party.

## Protocol boundaries

The [binary protocol](../spec/protocol/isotrip-specification-0.3.md)
defines the requirements for implementations. Use these questions when
reviewing a change.

| Boundary | Review question |
| --- | --- |
| Input and host, §11 | Can a name, IRI or embedded file trigger execution, rendering, file access or a network request without authorization? |
| Resource limits, §11 | Are stored bytes, decompressed sizes, expanded terms and cumulative work bounded before committing resources? |
| Integrity, §11 | Does an authenticity claim depend on an independently trusted commitment or channel? |
| Stream, §7 | Can a truncated feed be mistaken for a completed unit? |
| Radio-1, §7.3 | Does provisioning bind the context to the authorized device, flow, epoch and slot before the packet is interpreted? |

For conversions, check the [fidelity contract](../spec/fidelity/isotrip-fidelity-0.3.md).
For example, equality of parsed table cells alone cannot establish recovery
of the original CSV bytes.

## Reference kit boundaries

Run checks in a clean checkout with trusted inputs. The gateway example
assumes an authorized context and sends no radio traffic. The field codec
handles packing and unpacking. The surrounding system supplies device
identity and the context association.

Keep private payloads out of diagnostics and public fixtures.
[Report security concerns privately](../SECURITY.md).
