#ifndef ISOTRIP_RADIO_H
#define ISOTRIP_RADIO_H

/* C99 field codec for isotrip radio-1. The caller supplies one entire
 * datagram and a trusted context selected for the source, flow and epoch.
 * This layer has no transport, integrity, replay or schema discovery logic.
 */
#include <stddef.h>
#include <stdint.h>

#define ITP_RADIO_FIELDS 32u
#define ITP_RADIO_BYTES 130u

typedef struct {
    uint8_t slot;                  /* 0..63 */
    size_t count;                  /* 1..32 */
    const uint32_t *maxima;        /* count inclusive maxima, in field order */
} itp_radio_schema;

typedef enum {
    ITP_RADIO_OK = 0,
    ITP_RADIO_ARGUMENT,            /* missing pointer */
    ITP_RADIO_SCHEMA,              /* invalid schema or mismatched field count */
    ITP_RADIO_SPACE,               /* insufficient output capacity */
    ITP_RADIO_LENGTH,              /* truncated or oversized datagram */
    ITP_RADIO_KIND,                /* nonzero high header bits */
    ITP_RADIO_SLOT,                /* slot does not match selected schema */
    ITP_RADIO_PADDING,             /* nonzero high padding bits */
    ITP_RADIO_RANGE                /* offset above maximum */
} itp_radio_status;

/* All pointers are required. Each pointer must cover the indicated number
 * of elements. Keep inputs stable and disjoint from all outputs throughout
 * a call. No function writes to any output on failure.
 *
 * Encode accepts exactly schema->count unsigned offsets. Capacity is in
 * bytes. On success, *written gives the complete application payload length.
 */
itp_radio_status itp_radio_encode(const itp_radio_schema *schema, uint8_t sequence,
                                  const uint32_t *offsets, size_t count,
                                  uint8_t *packet, size_t capacity, size_t *written);

/* Supply the exact datagram length. Output capacity counts uint32_t entries.
 * Success returns the sequence octet and exactly schema->count offsets.
 */
itp_radio_status itp_radio_decode(const itp_radio_schema *schema,
                                  const uint8_t *packet, size_t length,
                                  uint8_t *sequence, uint32_t *offsets, size_t capacity);
#endif
