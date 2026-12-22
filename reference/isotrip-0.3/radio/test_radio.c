#include "isotrip_radio.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { \
    fprintf(stderr, "Failed at %s:%d: %s\n", __FILE__, __LINE__, #x); \
    exit(EXIT_FAILURE); } } while (0)

static void reject(const itp_radio_schema *schema, const uint8_t *packet,
                   size_t n, itp_radio_status expected)
{
    uint8_t seq = 71u;
    uint32_t offsets[ITP_RADIO_FIELDS], before[ITP_RADIO_FIELDS];
    memset(offsets, 0x5a, sizeof offsets);
    memcpy(before, offsets, sizeof offsets);
    CHECK(itp_radio_decode(schema, packet, n, &seq, offsets, ITP_RADIO_FIELDS) == expected);
    CHECK(seq == 71u && memcmp(before, offsets, sizeof offsets) == 0);
}

static void roundtrip(const itp_radio_schema *schema, uint8_t sequence,
                      const uint32_t *offsets, const uint8_t *expected, size_t n)
{
    uint8_t bytes[ITP_RADIO_BYTES + 1u], seq;
    uint32_t actual[ITP_RADIO_FIELDS + 1u];
    size_t written = 0;
    memset(bytes, 0xdb, sizeof bytes);
    CHECK(itp_radio_encode(schema, sequence, offsets, schema->count, bytes, n, &written) == ITP_RADIO_OK);
    CHECK(written == n && bytes[n] == 0xdb && bytes[0] == schema->slot && bytes[1] == sequence);
    if (expected != NULL)
        CHECK(memcmp(bytes, expected, n) == 0);
    actual[schema->count] = 23u;
    CHECK(itp_radio_decode(schema, bytes, written, &seq, actual, schema->count) == ITP_RADIO_OK);
    CHECK(seq == sequence && actual[schema->count] == 23u);
    CHECK(memcmp(actual, offsets, schema->count * sizeof(*offsets)) == 0);
}

static void example(const itp_radio_schema *schema, uint8_t sequence,
                    const uint32_t *offsets, const uint8_t *expected, size_t n)
{
    size_t i;
    uint8_t longer[ITP_RADIO_BYTES + 1u];
    roundtrip(schema, sequence, offsets, expected, n);
    printf("slot %u seq %u, %zu bytes  ", (unsigned)schema->slot, (unsigned)sequence, n);
    for (i = 0; i < n; ++i) {
        printf("%02x", (unsigned)expected[i]);
        reject(schema, expected, i, ITP_RADIO_LENGTH);
    }
    putchar('\n');
    memcpy(longer, expected, n);
    longer[n] = 0u;
    reject(schema, longer, n+1u, ITP_RADIO_LENGTH);
}

static void fixtures(void)
{
    const uint32_t ma[] = {1650,1000,6000,3,1}, a[] = {734,850,3310,2,1};
    const uint32_t mb[] = {1,3,255}, b[] = {1,2,19}, zero[] = {0};
    const itp_radio_schema sa = {5,5,ma}, sb = {0,3,mb}, sc = {63,1,zero};
    const uint8_t pa[] = {0x05,0x2a,0xde,0x92,0xda,0x9d,0x19};
    const uint8_t pb[] = {0x00,0xff,0x9d,0x00}, pc[] = {0x3f,0x00};
    example(&sa,42,a,pa,sizeof pa);
    example(&sb,255,b,pb,sizeof pb);
    example(&sc,0,zero,pc,sizeof pc);
    puts("3 fixture encodings, 13 truncated prefixes and 3 excess lengths passed");
}

static void exhaustive(void)
{
    const uint32_t maximum = 1650u;
    const itp_radio_schema schema = {5,1,&maximum};
    uint8_t packet[] = {5,255,0,0};
    unsigned long i;
    for (i = 0; i < 256ul; ++i) {
        packet[0] = (uint8_t)i;
        if (i == 5ul) {
            const uint32_t x = 0;
            roundtrip(&schema,255,&x,packet,sizeof packet);
        } else
            reject(&schema,packet,sizeof packet,i < 64ul ? ITP_RADIO_SLOT : ITP_RADIO_KIND);
    }
    packet[0] = 5u;
    for (i = 0; i < 65536ul; ++i) {
        packet[2] = (uint8_t)i;
        packet[3] = (uint8_t)(i >> 8);
        if (i <= maximum) {
            const uint32_t x = (uint32_t)i;
            roundtrip(&schema,255,&x,packet,sizeof packet);
        } else
            reject(&schema,packet,sizeof packet,i < 2048ul ? ITP_RADIO_RANGE : ITP_RADIO_PADDING);
    }
    puts("256 headers and 65,536 two-byte tails passed (1,651 valid tails)");
}

static uint32_t state = UINT32_C(0x05dcadd1);
static uint32_t sample(void)
{
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    return state;
}

static uint32_t lowbits(unsigned width)
{
    return width == 32u ? UINT32_MAX : (UINT32_C(1) << width) - 1u;
}

static void widths(void)
{
    uint32_t maxima[ITP_RADIO_FIELDS], offsets[ITP_RADIO_FIELDS];
    itp_radio_schema schema = {13,2,maxima};
    uint8_t all[ITP_RADIO_BYTES];
    unsigned w, phase, i;
    for (phase = 0; phase < 8u; ++phase) {
        for (w = 0; w <= 32u; ++w) {
            maxima[0] = lowbits(phase);
            offsets[0] = maxima[0] & 0x55u;
            maxima[1] = lowbits(w);
            offsets[1] = maxima[1] & UINT32_C(0x851ead3f);
            roundtrip(&schema,1,offsets,NULL,2u+(w+phase+7u)/8u);
        }
    }
    schema.count = ITP_RADIO_FIELDS;
    for (i = 0; i < ITP_RADIO_FIELDS; ++i)
        maxima[i] = offsets[i] = UINT32_MAX;
    memset(all,0xff,sizeof all);
    all[0] = schema.slot;
    roundtrip(&schema,255,offsets,all,sizeof all);
    puts("33 widths at 8 starting bit positions and the 130-byte maximum passed");
    for (i = 0; i < 4096u; ++i) {
        size_t j, bits = 16u;
        schema.slot = (uint8_t)(sample() & 63u);
        schema.count = (sample() % ITP_RADIO_FIELDS) + 1u;
        for (j = 0; j < schema.count; ++j) {
            uint32_t mask;
            unsigned width = sample() % 33u;
            maxima[j] = sample() & lowbits(width);
            offsets[j] = sample() & maxima[j];
            for (mask = maxima[j]; mask != 0u; mask >>= 1)
                ++bits;
        }
        roundtrip(&schema,(uint8_t)i,offsets,NULL,(bits+7u)/8u);
    }
    puts("4,096 seeded multi-field round trips passed");
}

static void limits(void)
{
    uint8_t packet[3] = {5,42,7}, before[3], seq = 0;
    uint32_t limits[] = {3,0,2}, bad[] = {1,0,3}, out[3] = {7,7,7};
    size_t written = 42;
    itp_radio_schema s = {5,3,limits};
    memcpy(before,packet,sizeof before);
    CHECK(itp_radio_encode(&s,0,bad,3,packet,3,&written) == ITP_RADIO_RANGE);
    bad[1] = 1u;
    bad[2] = 0u;
    CHECK(itp_radio_encode(&s,0,bad,3,packet,3,&written) == ITP_RADIO_RANGE);
    bad[1] = 0u;
    CHECK(itp_radio_encode(&s,0,bad,2,packet,3,&written) == ITP_RADIO_SCHEMA);
    CHECK(itp_radio_encode(&s,0,bad,3,packet,2,&written) == ITP_RADIO_SPACE);
    CHECK(itp_radio_encode(&s,0,bad,3,packet,3,NULL) == ITP_RADIO_ARGUMENT);
    CHECK(written == 42u && memcmp(packet,before,sizeof packet) == 0);
    CHECK(itp_radio_decode(&s,packet,3,&seq,out,2) == ITP_RADIO_SPACE);
    CHECK(seq == 0u && out[0] == 7u && out[1] == 7u && out[2] == 7u);
    packet[2] = 15u; /* invalid last field after valid first and zero-width second */
    reject(&s,packet,3,ITP_RADIO_RANGE);
    reject(&s,NULL,3,ITP_RADIO_ARGUMENT);
    reject(NULL,packet,3,ITP_RADIO_ARGUMENT);
    s.count = 0;
    reject(&s,packet,3,ITP_RADIO_SCHEMA);
    s.count = ITP_RADIO_FIELDS + 1u;
    reject(&s,packet,3,ITP_RADIO_SCHEMA);
    s.count = 3;
    s.slot = 64;
    reject(&s,packet,3,ITP_RADIO_SCHEMA);
    puts("12 interface and refusal checks passed");
}

int main(void)
{
    fixtures();
    exhaustive();
    widths();
    limits();
    return 0;
}
