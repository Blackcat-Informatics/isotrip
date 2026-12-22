### 9.8 TABLE · Reversible CSV columns

TABLE (kind `33`) represents one asset with implicit profile `02` and media `text/csv`. It consumes exactly one ordinary asset key and may replace an ASSET in either Archive or Stream. Apply the enclosing record codec once to the entire body. No profile octet, media string or second copy of the CSV follows.

```text
TABLE.body = sourceBytes:U digest:octet[32] n:U m:U endings:octet[n] columns:B[m]
Column     = quoted:octet[ceil(n/8)] Values
Values     = 00 T[n] / 01 Fixed / 02 Fixed
Fixed      = scale:octet width:octet codes:U[n] count:U Override[count]
Override   = row:U spelling:T
```

Each column B contains exactly one Column in left-to-right order. Its values run top to bottom. Row count n and column count m MUST both be zero or both positive. Check dimensions, their product, reconstructed bytes and expansion against limits before committing resources. Each ending is `01` for LF or `02` for CRLF. Only the final row MAY use `00` for no ending. Bit `i mod 8` of quoted byte `floor(i/8)` flags row i, least significant bit first. Unused high bits MUST be zero.

- `00` stores the decoded string of every field directly.
- For `01` and `02`, decode each U as a signed 64-bit integer using the zigzag rule of §5.1 tag `06`. For `01`, these integers are coefficients. For `02`, each integer is the difference from the preceding coefficient, starting from zero. Each addition MUST fit signed 64 bits. No wrap or saturation is allowed.
- The scale s is 0 through 18 and minimum integral width w is 1 through 255. A coefficient c represents exactly `c × 10^(−s)`. Predict a string by padding the decimal digits of the magnitude of c with leading zeroes to at least w + s digits. For positive s insert a full stop before the last s digits. Prefix a minus sign only for negative c. Compute the magnitude of the minimum signed value without signed overflow.
- Require at most n overrides in strictly increasing zero-based row order within bounds. Each spelling MUST differ from its prediction, match the entire ASCII pattern `[+-]?[0-9]+(?:\.[0-9]+)?` and equal the same numeric value exactly. Compare in decimal without rounding. Use that spelling as the decoded field. For example, coefficient 120 at scale 2 and width 1 predicts `1.20`. The spelling `+01.2` is valid, `1.21` is invalid.

Reconstruct each field in UTF-8. A flagged field doubles internal double quotes and encloses the result in double quotes. An unflagged field MUST exclude double quote, comma, CR and LF. Join fields with one comma and append the exact ending per row. Require the whole result to match sourceBytes and the SHA-256 digest, then require §9.4 parsing to reproduce the same dimensions and strings. In particular, zero bytes cannot represent one unquoted empty field in an unterminated row. The generated graph and T5 asset row use the reconstructed source exactly as for ASSET.

Use `E_TABLE` for malformed dimensions, endings, flags, column tags, numeric fields, overrides, coefficient overflow and illegal unquoted fields. Primitive encoding and limit errors retain their usual codes. Use `E_LENGTH` for source length disagreement, `E_HASH` for digest mismatch and `E_PROFILE` for CSV admission or reparse failure.

Numeric columns are a storage choice. A physical coefficient conveys no authority to change a cell's RDF datatype, interpret an identifier as a measurement, treat a first row as a header or infer nulls. Use text for a column whose values cannot all be represented exactly. Empty strings, the literal text `null` and the text `NULL` remain distinct as specified by §9.4. A column length permits skipping other columns **after** decoding its enclosing record. A selected column alone cannot establish full source recovery.
