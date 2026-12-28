<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-mime`

## Automatic

`analyze` stores part and header ranges into the message. Projection can hash
transfer-decoded bytes incrementally without retaining the whole decoded
attachment.

A failed transfer decode stores the decoder's own cause inline. Validation and
projection borrow an unsupported transfer declaration. Only a refusal returned
by `decoded_attachment` copies the token, so that it can outlive the document.

## Opt-in

Set `Limits` for source bytes, line bytes, headers, parts and depth. The root
counts as one part at depth zero. Set each optional maximum to `None` to
leave that extent open. A registered traversal also applies the receiver's
ceilings.

## Maximum throughput

Use `Header::raw` to read the original spelling. `Header::unfolded` joins
segments into a new vector, so reuse the result when multiple consumers need
it.

## Minimum memory

Use `Document::part_cover` for a borrowed view of the original octets. Request
`decoded_attachment` only for selected parts and release the returned bytes
before decoding the next large body.

## Trade-offs

The part cover includes transfer syntax. A decoded attachment owns its payload
and carries the digest of the decoded content. These identities serve
different purposes.
