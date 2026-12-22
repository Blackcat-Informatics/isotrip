#include "isotrip_radio.h"

/* Bits 0..15 are the two octets of header. The final bit position fits in
 * 16 bits even at maximum size. A zero maximum contributes no field bits.
 */
static itp_radio_status extent(const itp_radio_schema *schema, size_t *bits)
{
    size_t i;
    if (schema == NULL || schema->maxima == NULL)
        return ITP_RADIO_ARGUMENT;
    if (schema->slot > 63u || schema->count == 0u || schema->count > ITP_RADIO_FIELDS)
        return ITP_RADIO_SCHEMA;
    *bits = 16u;
    for (i = 0u; i < schema->count; ++i) {
        uint32_t mask = schema->maxima[i];
        while (mask != 0u) {
            ++*bits;
            mask >>= 1;
        }
    }
    return ITP_RADIO_OK;
}

itp_radio_status itp_radio_encode(const itp_radio_schema *schema, uint8_t sequence,
                                  const uint32_t *offsets, size_t count,
                                  uint8_t *packet, size_t capacity, size_t *written)
{
    size_t bits, bytes, i, bit = 16u;
    itp_radio_status status = extent(schema, &bits);
    if (status != ITP_RADIO_OK)
        return status;
    if (offsets == NULL || packet == NULL || written == NULL)
        return ITP_RADIO_ARGUMENT;
    if (count != schema->count)
        return ITP_RADIO_SCHEMA;
    bytes = (bits + 7u) / 8u;
    if (capacity < bytes)
        return ITP_RADIO_SPACE;
    for (i = 0u; i < count; ++i)
        if (offsets[i] > schema->maxima[i])
            return ITP_RADIO_RANGE;

    packet[0] = schema->slot;
    packet[1] = sequence;
    for (i = 2u; i < bytes; ++i)
        packet[i] = 0u;
    for (i = 0u; i < count; ++i) {
        uint32_t mask = schema->maxima[i], value = offsets[i];
        while (mask != 0u) {
            packet[bit / 8u] |= (uint8_t)((value & 1u) << (bit % 8u));
            ++bit;
            value >>= 1;
            mask >>= 1;
        }
    }
    *written = bytes;
    return ITP_RADIO_OK;
}

itp_radio_status itp_radio_decode(const itp_radio_schema *schema,
                                  const uint8_t *packet, size_t length,
                                  uint8_t *sequence, uint32_t *offsets, size_t capacity)
{
    size_t bits;
    unsigned pass;
    itp_radio_status status = extent(schema, &bits);
    if (status != ITP_RADIO_OK)
        return status;
    if (packet == NULL || sequence == NULL || offsets == NULL)
        return ITP_RADIO_ARGUMENT;
    if (length != (bits + 7u) / 8u)
        return ITP_RADIO_LENGTH;
    if (capacity < schema->count)
        return ITP_RADIO_SPACE;
    if ((packet[0] & 0xc0u) != 0u)
        return ITP_RADIO_KIND;
    if (packet[0] != schema->slot)
        return ITP_RADIO_SLOT;
    if (bits % 8u != 0u && (packet[length - 1u] >> (bits % 8u)) != 0u)
        return ITP_RADIO_PADDING;

    /* Validate first, then unpack again into the caller's buffer. This
     * avoids staging up to 32 words or exposing a partial vector on error.
     */
    for (pass = 0u; pass < 2u; ++pass) {
        size_t bit = 16u, i;
        for (i = 0u; i < schema->count; ++i) {
            uint32_t mask = schema->maxima[i], value = 0u;
            unsigned shift = 0u;
            while (mask != 0u) {
                uint32_t octet = packet[bit / 8u];
                value |= ((octet >> (bit % 8u)) & 1u) << shift;
                ++bit;
                ++shift;
                mask >>= 1;
            }
            if (value > schema->maxima[i])
                return ITP_RADIO_RANGE;
            if (pass != 0u)
                offsets[i] = value;
        }
    }
    *sequence = packet[1];
    return ITP_RADIO_OK;
}
