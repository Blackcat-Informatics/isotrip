### 7.2 Compact mode

Compact (mode `02`) carries a standalone, self-contained RDF dataset with no assets. It uses one integrity commitment, a fresh empty term table and one blank-node scope. It supports §2 in full within the following size bounds. There is no prior, R wrapper, directory, RESET or END.

```text
Compact    = H encoded:B commitment:octet[32]
commitment = hash(H || encoded)
Payload    = empty / 00 Rows / 01 BATCH.body / 02 CompressedRows / 03 CompressedBatch
Rows       = Dictionary Graphs n:U Row[n]
Row        = g:U s:U p:U o:U
CompressedRows  = rawLength:U frame
CompressedBatch = rawLength:U frame
```

In the commitment calculation, encoded includes the minimal U length of the B followed by its contents. Payload names those contents alone. The payload MUST have at most 65,536 bytes, including its selector and any internal length. The uncompressed Rows or BATCH.body MUST independently have at most 65,536 bytes. A wire value exactly at the payload ceiling has 65,579 bytes. Reject either excess with `E_LIMIT` before allocating for that length. A writer exceeding either limit MUST select a fitting alternative or refuse. It may use a different mode only if the caller offered it.

The zero-length payload denotes an empty dataset. For every nonempty payload consume one selector byte. Selector `00` carries Rows directly. Selector `01` carries the unframed BATCH body from §7. Selectors `02` and `03` carry the same respective bodies compressed as one standard codec-`01` Zstandard frame under §4.1. The frame fills the remaining payload, without an extra stored-length field. Its content size and actual decoded length MUST equal rawLength. Reject unknown selectors and invalid compressed framing with `E_CODEC`, and length disagreement with `E_LENGTH`.

Validate the dictionary and named graph declarations, then interpret each row in graph, subject, predicate, object order with exactly the reference, position and set rules of §7. Declarations can preserve empty named graphs with zero rows. A nonempty body representing an empty dataset is permitted. The mode has no state across units. Exactly exhaust the chosen body and standalone input. Verify the commitment (`E_HASH` on mismatch) before accepting a unit. A truncated field fails with `E_EOF` and surplus bytes fail with `E_TRAILING`. No prefix may commit. A Compact unit is not a Stream sequence member. Grouping multiple units or replacing their commitments requires a separately defined outer protocol.
