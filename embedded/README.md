<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Field deployments

A field device can exchange a fixed measurement without loading an RDF
dataset. The [Rust field codec](../crates/isotrip-radio/README.md) and
[C99 probe](../reference/isotrip-0.3/radio/README.md) implement the same
packet layout independently.

| Boundary | Supplied information | Check before claiming success |
| --- | --- | --- |
| Field codec | Slot, validated maxima, offsets and complete packet boundary | Length, widths, codes, capacity and padding |
| Endpoint | Authorized device, flow, epoch, slot and bearer context | Correct assignment, units, payload budget and integrity protection |
| Gateway | Admitted packet and associated context | Verify both conversion directions and their declared evidence |

[Protocol §7.3](../spec/protocol/isotrip-specification-0.3.md) governs these
operations. A datagram needs explicit selection. Never infer the context
from packet bytes or silently apply a newer assignment to a delayed packet.

Keep the field implementation bounded and independently deployable. Test
unchanged output on refusal, sequence wrap and stale provisioning at the
appropriate boundary. Reconstructing bytes confers no permission to transmit.
