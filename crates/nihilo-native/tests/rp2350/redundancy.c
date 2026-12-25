/* redundancy.c - the coprocessor for redundancy against its manual (DS 3.6.3). The program plays the instructions;
 * tests/pico/redundancy.c has those of the SDK. */
#include "rig.h"

#include <string.h>

#define CPACR 0xe000ed88u
/* As the manual writes them, on R0 and R1, in the form without a delay */
#define MCR(opc1, tag, opc2) (0xfe000710u | (opc1) << 21 | ((tag) >> 4) << 16 | ((tag) & 15) | (opc2) << 5)
#define MRC(opc1, tag, opc2) (MCR(opc1, tag, opc2) | BIT(20))
#define MCRR(opc1, crm) (0xfc410700u | (opc1) << 4 | (crm))
#define DELAYED BIT(28)
#define YES 0xa500a500u
#define NO 0x00c300c3u

static void instruction(uint32_t w) {
    play(NH_CPU_CORE, 0x80 | (w >> 28 & 1) | (~w >> 24 & 2) | w << 8);
}
static uint32_t does(uint32_t w, uint32_t a, uint32_t b_) {
    core()->cpu.x[0] = a;
    core()->cpu.x[1] = b_;
    instruction(w);
    return core()->cpu.x[0];
}
static void ready(void) {
    rig_start();
    CHECK(get(CPACR) == 3u << 14); /* The ROM has switched it on, arm8_bootrom_rt0.S. */
}
static bool nmi_waits(void) {
    return core()->pending[0] >> 2 & 1 || core()->ipsr == 2;
}

/* The function that the manual prints, with the operator that it lacks */
static uint32_t canary_value(uint64_t salt, uint8_t tag) {
    uint32_t tag_expanded = (uint32_t)tag | ((uint32_t)(uint8_t)~tag << 8) | ((uint32_t)tag << 16);
    tag_expanded &= (0xff0000u | ((salt >> 24) & 0x00ffffu));
    uint32_t result24 = tag_expanded ^ (uint32_t)salt;
    return result24 << 8;
}

/* And the sentences above it */
static uint32_t canary_by_words(uint64_t salt, uint8_t tag) {
    uint32_t low = (salt & 0xff) ^ (salt >> 24 & 0xff & tag);
    uint32_t middle = (salt >> 8 & 0xff) ^ (salt >> 32 & 0xff & (uint8_t)~tag);
    return low << 8 | middle << 16 | (uint32_t)((salt >> 16 & 0xff) ^ tag) << 24;
}

TEST(canaries) {
    ready();
    for (uint32_t tag = 0; tag < 256; tag++) {
        uint32_t v = does(MRC(0u, tag, 1u), 0, 0);
        CHECK(v == canary_value(0x6a09e667f3bcc908ull, (uint8_t)tag));
        CHECK(v == canary_by_words(0x6a09e667f3bcc908ull, (uint8_t)tag));
        does(MCR(0u, tag, 1u), v, 0);
        CHECK(!nmi_waits());
    }
    CHECK(does(MRC(1u, 0u, 0u), 0, 0) == YES);
}

/* Each assertion with values for which it holds and for which it does not */
TEST(assertions) {
    static const struct {
        uint32_t w, a, b;
        bool holds;
    } rows[] = {
        {MCR(1u, 0u, 0u), YES, 0, true},
        {MCR(1u, 0u, 0u), NO, 0, true},
        {MCR(1u, 0u, 0u), 1, 0, false},
        {MCR(2u, 0u, 0u), YES, 0, true},
        {MCR(2u, 0u, 0u), NO, 0, false},
        {MCR(3u, 0u, 1u), NO, 0, true},
        {MCR(3u, 0u, 1u), YES, 0, false},
        {MCR(0u, 7u, 1u), 7, 0, false},
        {MCRR(0u, 8u), YES, NO, true},
        {MCRR(0u, 8u), YES, 0, false},
        {MCRR(0u, 8u), 0, NO, false},
        {MCRR(1u, 0u), YES, YES, true},
        {MCRR(1u, 0u), YES, NO, false},
        {MCRR(2u, 0u), NO, YES, true},
        {MCRR(2u, 0u), YES, YES, true},
        {MCRR(2u, 0u), NO, NO, false},
        {MCRR(2u, 0u), YES, 5, false},
        {MCRR(3u, 8u), YES ^ 9, 9, true},
        {MCRR(3u, 8u), NO ^ 9, 9, true},
        {MCRR(3u, 8u), NO, 9, false},
        {MCRR(4u, 0u), YES ^ 9, 9, true},
        {MCRR(4u, 0u), NO ^ 9, 9, false},
        {MCRR(5u, 8u), NO ^ 9, 9, true},
        {MCRR(5u, 8u), YES ^ 9, 9, false},
        {MCRR(6u, 8u), 5, 0x96009605, true},
        {MCRR(6u, 8u), 5, 5, false},
        {MCRR(7u, 0u), 5, 5, true},
        {MCRR(7u, 0u), 5, 4, false},
        {MCRR(8u, 0u), 1, 2, false},
        {MCRR(8u, 1u), 1, 2, false},
        /* These do not exist, or have a wrong parity. */
        {MCR(1u, 0u, 1u), YES, 0, false},
        {MCR(1u, 1u, 0u), YES, 0, false},
        {MCRR(7u, 8u), 5, 5, false},
        {MCRR(7u, 1u), 5, 5, false},
        {MRC(3u, 0u, 1u), 0, 0, false},
        {MRC(2u, 1u, 0u), 0, 0, false},
        {MCRR(7u, 0u) | BIT(20), 5, 5, false},
        {0xfe000700u, 0, 0, false},
    };
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++)
        for (uint32_t form = 0; form < 2; form++) {
            ready();
            does(form ? rows[i].w & ~DELAYED : rows[i].w, rows[i].a, rows[i].b);
            CHECK_NEAR(nmi_waits() + (double)i * 10, !rows[i].holds + (double)i * 10, 0);
            if (!rows[i].holds) {
                expect_fault("the coprocessor for redundancy raises the NMI");
                CHECK(!core()->locked);
                does(MRC(1u, 0u, 0u), 0, 0);
                CHECK(core()->locked);
            }
        }
}

TEST(counts) {
    ready();
    does(MCR(4u, 0xfdu, 0u), 0, 0);
    for (uint32_t i = 0xfd; i < 0x203; i++)
        does(MCR(5u, i & 0xff, 1u), 0, 0);
    CHECK(!nmi_waits());
    does(MCR(5u, 4u, 1u), 0, 0);
    CHECK(nmi_waits());
    expect_fault("rcp_count_check");
}

/* Table 119 written out, with the feedback by the text above it */
TEST(random_bytes) {
    ready();
    uint32_t s = 0x6a09e6;
    for (int n = 0; n < 5000; n++) {
#define S(i) (s >> (i) & 1)
#define MAJORITY(a, b, c) ((S(a) & S(b)) | (S(a) & S(c)) | (S(b) & S(c)))
        uint32_t wanted = (S(7) ^ S(17) ^ S(6) ^ S(16) ^ S(13) ^ S(8) ^ MAJORITY(9, 12, 21)) << 7 |
                          (S(14) ^ S(21) ^ S(19) ^ S(6) ^ S(16) ^ S(13) ^ MAJORITY(4, 14, 6)) << 6 |
                          (S(7) ^ S(5) ^ S(2) ^ S(18) ^ S(11) ^ S(1) ^ MAJORITY(18, 14, 7)) << 5 |
                          (S(4) ^ S(19) ^ S(17) ^ S(0) ^ S(18) ^ S(7) ^ MAJORITY(18, 11, 3)) << 4 |
                          (S(23) ^ S(12) ^ S(7) ^ S(16) ^ S(14) ^ S(5) ^ MAJORITY(17, 3, 15)) << 3 |
                          (S(15) ^ S(13) ^ S(20) ^ S(21) ^ S(8) ^ S(12) ^ MAJORITY(7, 22, 9)) << 2 |
                          (S(4) ^ S(16) ^ S(11) ^ S(18) ^ S(9) ^ S(6) ^ MAJORITY(14, 21, 16)) << 1 |
                          (S(11) ^ S(3) ^ S(4) ^ S(19) ^ S(10) ^ S(14) ^ MAJORITY(1, 2, 9));
        CHECK(does(MRC(2u, 0u, 0u), 0, 0) == wanted);
        uint32_t a = s >> 20, c = s >> 15 & 31, d = s >> 8 & 127, e = s & 255;
        a = (a << 1 | (a >> 3 ^ (a >> 2 & 1))) & 15;
        c = (c << 1 | (c >> 4 ^ (c >> 2 & 1))) & 31;
        d = (d << 1 | (d >> 6 ^ (d >> 5 & 1))) & 127;
        e = (e << 1 | (e >> 7 ^ (e >> 5 & 1) ^ (e >> 4 & 1) ^ (e >> 2 & 1))) & 255;
        s = a << 20 | c << 15 | d << 8 | e;
    }
}

TEST(panics) {
    ready();
    instruction(0xee000720);
    expect_fault("rcp_panic");
    CHECK(core()->locked);
    /* And a reset gives everything back. */
    ready();
    CHECK(does(MRC(1u, 0u, 0u), 0, 0) == YES);
    instruction(MRC(1u, 0u, 0u) | 15 << 12);
    CHECK(core()->cpu.flags[NH_FLAG_N] && core()->cpu.flags[NH_FLAG_C] && !core()->cpu.flags[NH_FLAG_Z]);
}

int main(void) {
    RUN(canaries);
    RUN(assertions);
    RUN(counts);
    RUN(random_bytes);
    RUN(panics);
    return verdict();
}
