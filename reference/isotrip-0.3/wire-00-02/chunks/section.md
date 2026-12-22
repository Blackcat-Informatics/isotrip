### 9.7 MAP, PART and TABLEPART · Independent source chunks

```text
AssetUnit = ASSET / TABLE / (MAP (PART / TABLEPART)+)
MAP.body  = profile:octet media:T layout:octet sourceBytes:U digest:octet[32]
            width:U count:U PartSpec[count]
PartSpec  = size:U items:U
PART.body = octet[size]
TABLEPART.body = TABLE.body
```

The top-level records ASSET, TABLE and MAP each take the next asset key, starting at 1. A MAP MUST be immediately followed by exactly count parts in manifest order, without other records. Each part repeats that MAP's key. No other part occurrence is legal. A MAP with no parts or a part with zero reconstructed bytes is invalid. For an empty source use ASSET or an eligible TABLE. Profile 04 requires ASSET. MAP admits profiles 00–03 with their original media restrictions.

MAP is uncompressed. Decode each part independently without a prior. PART supplies its uncompressed body verbatim. TABLEPART uses all of §9.8, including its local source length and digest. It contributes the reconstructed CSV bytes. It is allowed only in layout `01`. Parts may mix these two encodings there. Check each resulting size against its PartSpec and require their sum to equal sourceBytes. Concatenate without separators, verify SHA-256 against digest, then validate the complete profile. Implementations MAY do this incrementally. Both part and aggregate counts require checked arithmetic. Source length, sum of items and all prefix sums MUST fit U.

| Layout | Permitted profile and metadata | Mandatory boundary and count checks |
|---|---|---|
| `00` | Any admitted MAP profile. width and each items are zero | Arbitrary source byte slices, including cuts inside UTF-8, escapes, quoted fields and CRLF. Apply text parsing to the reassembled stream. |
| `01` | CSV 02. width is positive | Each part contains exactly items > 0 complete §9.4 records of that width. Every nonfinal part ends at a record terminator outside quotes. A part-local opening U+FEFF after the start of the source is ordinary content in PART. TABLEPART independently satisfies §9.4. |
| `02` | Lines 03. width is zero | Each part contains exactly items > 0 complete §9.5 slices. Every nonfinal part ends immediately after LF. |

The address of byte offset x lies in the unique half-open interval of cumulative sizes containing x. For layout 01 or 02, use cumulative item counts the same way for a global row or line ordinal. Local indices subtract the preceding total. A cell additionally requires a column ordinal below width. To obtain a span [x,y), verify 0 ≤ x ≤ y ≤ sourceBytes, retrieve precisely the intersecting parts as needed, and trim to the selected bytes. Empty spans return no bytes. A text API MUST check requested Unicode boundaries. The graph always uses the complete asset digest and global indices and offsets. No graph or new asset key is generated for a part. Never reset a document's identity at a chunk boundary.

For Archive partial access follow §6.3. Validate the header, directory, MAP and chosen parts, including directory adjacency, kinds and keys, size and item ranges, codec, record digests and local grammar where defined. A raw span alone confers no text, row, type or document validity. Without a prior full validation of the same committed archive, cumulative counts, placement and the claimed whole-source digest remain assertions by the writer. Disclose those dependencies and the omitted parts. A Stream chain supplies no independent random access.

Misplaced, missing, extra or wrongly keyed records fail `E_ORDER`. Layout, boundary, length-sum, width and item-count violations fail `E_MAP`. A wrong digest fails `E_HASH`. Preserve more specific primitive, table and complete-source errors.
