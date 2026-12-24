/* doubles.c - the unit for double precision against the doubles of this computer. DS 3.6.2. The program plays the
 * instructions; quotients and roots, which on the chip the core calculates, it calculates itself, exactly. */
#include "rig.h"

#include <math.h>
#include <string.h>

#define CPACR 0xe000ed88u

/* DS tables 114 to 116: CDP, MCRR, MRRC and MRC for coprocessor 4, on R0 and R1 */
#define CDP(opc1, crm, opc2) (0xee000400u | (opc1) << 20 | (crm) | (opc2) << 5)
#define MCRR(opc1, crm) (0xec410400u | (opc1) << 4 | (crm))
#define MRRC(opc1, crm) (0xec510400u | (opc1) << 4 | (crm))
#define MRC(crm, opc2) (0xee100410u | (crm) | (opc2) << 5)
#define PEEK BIT(28)

static void instruction(uint32_t w) {
    play(NH_CPU_CORE, 0x80 | (w >> 28 & 1) | (~w >> 24 & 2) | w << 8);
}
static void take(uint32_t w, uint64_t v) {
    core()->cpu.x[0] = (uint32_t)v;
    core()->cpu.x[1] = (uint32_t)(v >> 32);
    instruction(w);
}
static uint64_t give(uint32_t w) {
    instruction(w);
    return core()->cpu.x[0] | (uint64_t)core()->cpu.x[1] << 32;
}
static uint32_t give_one(uint32_t w) {
    instruction(w);
    return core()->cpu.x[0];
}

#define ADD0 CDP(0u, 1u, 0u)
#define ADD1 CDP(1u, 1u, 0u)
#define SUB1 CDP(1u, 1u, 1u)
#define SQR0 CDP(2u, 1u, 0u)
#define NRDF CDP(8u, 2u, 1u)
#define NRDD CDP(8u, 0u, 1u)
#define NTDC CDP(8u, 0u, 2u)
#define NRDC CDP(8u, 0u, 3u)
#define WXUP MCRR(1u, 0u)
#define WYUP MCRR(1u, 1u)
#define WXYU MCRR(1u, 2u)
#define RXMD MRRC(0u, 8u)
#define RYMD MRRC(0u, 9u)

static uint64_t bits_of(double x) {
    uint64_t v;
    memcpy(&v, &x, sizeof v);
    return v;
}
static double double_of(uint64_t v) {
    double x;
    memcpy(&x, &v, sizeof x);
    return x;
}
static uint32_t bits_of_single(float x) {
    uint32_t v;
    memcpy(&v, &x, sizeof v);
    return v;
}

static uint32_t seed = 7;
static double operand(void) {
    static const uint64_t special[] = {0, 1, 0x7ff, 0x3ff, 0x7fe};
    uint32_t kind = random_below(&seed, 32);
    uint64_t v = (uint64_t)random_below(&seed, 1 << 20) << 32 | (uint64_t)random_below(&seed, 1 << 16) << 16 |
                 random_below(&seed, 1 << 16);
    if (kind % 4 == 1)
        v &= ~0ull << random_below(&seed, 52);
    if (kind == 0)
        v = special[random_below(&seed, 5)] << 52;
    else if (kind == 1)
        v |= 0x7ffull << 52; /* mostly a NaN */
    else
        v |= (uint64_t)(kind < 5 ? 1 + random_below(&seed, 2046) : 993 + random_below(&seed, 60)) << 52;
    return double_of(v | (uint64_t)random_below(&seed, 2) << 63);
}

/* A result below the normal numbers is a zero, and one NaN is as good as another. */
static bool same(uint64_t v, double wanted) {
    if (wanted != wanted)
        return double_of(v) != double_of(v);
    if (fabs(wanted) < 0x1p-1022)
        return v == (bits_of(wanted) & 1ull << 63);
    /* Rounded before it is found too small, the number may be the smallest normal one. */
    return v == bits_of(wanted) || (fabs(wanted) == 0x1p-1022 && !(v << 1));
}
static bool same_single(uint32_t v, float wanted) {
    float x;
    memcpy(&x, &v, sizeof x);
    if (wanted != wanted)
        return x != x;
    if (fabsf(wanted) < 0x1p-126f)
        return v == (bits_of_single(wanted) & BIT(31));
    return v == bits_of_single(wanted) || (fabsf(wanted) == 0x1p-126f && !(v << 1));
}

static void ready(void) {
    rig_start();
    set(CPACR, 3 << 8);
}
enum { ROUNDS = 20000 };

TEST(sums) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        double x = operand(), y = operand();
        for (int minus = 0; minus < 2; minus++) {
            take(WXUP, bits_of(x));
            take(WYUP, bits_of(y));
            instruction(ADD0);
            instruction(minus ? SUB1 : ADD1);
            instruction(NRDD);
            CHECK(same(give(minus ? MRRC(3u, 0u) : MRRC(1u, 0u)), minus ? x - y : x + y));
        }
    }
}

TEST(products) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        double x = operand(), y = operand();
        take(WXUP, bits_of(x));
        take(WYUP, bits_of(y));
        unsigned __int128 all = (unsigned __int128)give(RXMD) * give(RYMD); /* Q124 */
        take(MCRR(3u, 0u), (uint64_t)(all >> 64) | ((uint64_t)all != 0));
        instruction(NRDD);
        CHECK(same(give(MRRC(5u, 0u)), x * y));
    }
}

TEST(quotients) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        double x = operand(), y = operand();
        take(WXUP, bits_of(x));
        take(WYUP, bits_of(y));
        uint64_t mx = give(RXMD), my = give(RYMD), q = 0;
        if (my) {
            uint64_t about = give(MRRC(2u, 1u)); /* RYMR: the mantissa in the upper half, 1 / it in the lower one */
            CHECK_NEAR((double)(uint32_t)about * (double)(about >> 32) * 0x1p-62, 1, 0x1p-7);
            unsigned __int128 above = (unsigned __int128)mx << 57;
            q = (uint64_t)(above / my) | (above % my != 0);
        }
        take(MCRR(4u, 0u), q);
        instruction(NRDD);
        CHECK(same(give(MRRC(7u, 0u)), x / y));
    }
}

TEST(roots) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        double x = operand();
        take(WXUP, bits_of(x));
        instruction(SQR0);
        uint64_t m = give(RXMD), about = give(MRRC(4u, 1u)), root = 0;
        if (m) {
            double seed_ = (double)(uint32_t)about * 0x1p-31;
            CHECK_NEAR(seed_ * seed_ * (double)(about >> 32) * 0x1p-30, 1, 0x1p-6);
            unsigned __int128 square = (unsigned __int128)m << 58; /* Q120 */
            for (uint64_t bit = 1ull << 62; bit; bit >>= 1)
                if ((unsigned __int128)(root | bit) * (root | bit) <= square)
                    root |= bit;
            root |= (unsigned __int128)root * root != square;
        }
        take(MCRR(5u, 0u), root);
        instruction(NRDD);
        CHECK(same(give(MRRC(9u, 0u)), sqrt(x)));
    }
}

TEST(comparisons) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        double x = operand(), y = i % 3 ? operand() : i % 2 ? double_of(bits_of(operand()) & ~1ull) : 0;
        if (i % 7 == 0)
            y = x;
        take(WXUP, bits_of(x));
        take(WYUP, bits_of(y));
        instruction(ADD0);
        uint32_t wanted = x == y ? 6 : x < y ? 0 : x > y ? 2 : 1; /* Z, C and V as after VCMP, with N = 0 */
        core()->cpu.x[0] = 0;
        CHECK((give_one(MRC(0u, 1u) | PEEK) & 7u << 28) == wanted << 28);
        CHECK((give_one(MRC(0u, 1u)) & 7u << 28) == wanted << 28);
    }
}

TEST(singles) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        double x = operand();
        take(WXUP, bits_of(x));
        instruction(NRDF);
        CHECK(same_single(give_one(MRC(2u, 5u)), (float)x));
        float a = (float)operand(), c = (float)operand();
        if (fabsf(a) < 0x1p-126f) /* a subnormal one counts as zero */
            a = copysignf(0, a);
        if (fabsf(c) < 0x1p-126f)
            c = copysignf(0, c);
        take(WXYU, bits_of_single(a) | (uint64_t)bits_of_single(a) << 32);
        instruction(NRDD);
        CHECK(same(give(MRRC(11u, 0u)), a));
        take(WXYU, bits_of_single(a) | (uint64_t)bits_of_single(c) << 32);
        instruction(ADD0);
        instruction(SUB1);
        instruction(NRDF);
        CHECK(same_single(give_one(MRC(2u, 1u)), a - c));
    }
}

/* Like VCVT: what does not fit becomes the nearest that does. */
static double fitted(double x, double least, double most) {
    return x < least ? least : x > most ? most : x;
}
TEST(integers) {
    ready();
    for (int i = 0; i < ROUNDS; i++) {
        uint32_t n = random_below(&seed, 1 << 16) << 16 | random_below(&seed, 1 << 16);
        n >>= random_below(&seed, 32);
        for (int is_signed = 0; is_signed < 2; is_signed++) {
            take(is_signed ? MCRR(7u, 0u) : MCRR(6u, 0u), n | (uint64_t)n << 32);
            instruction(ADD0);
            instruction(SUB1);
            instruction(NRDD);
            CHECK(same(give(MRRC(3u, 0u)), is_signed ? (double)(int32_t)n : n));
            double x = i % 4 ? operand() : (double)n + 0.5;
            if (x != x)
                continue;
            for (int nearest = 0; nearest < 2; nearest++) {
                take(MCRR(8u, 0u), bits_of(x));
                instruction(ADD0);
                instruction(ADD1);
                instruction(nearest ? NRDC : NTDC);
                double whole = nearest ? rint(x) : trunc(x);
                whole = is_signed ? fitted(whole, -0x1p31, 0x1p31 - 1) : fitted(whole, 0, 0x1p32 - 1);
                CHECK(give_one(is_signed ? MRC(3u, 0u) : MRC(3u, 1u)) == (uint32_t)(int64_t)whole);
            }
        }
    }
}

/* DS 3.6.2.4: one who interrupts saves what is in the unit and puts it back. Number 5 is a second unit. */
TEST(saved) {
    ready();
    set(CPACR, 3 << 8 | 3 << 10);
    for (int i = 0; i < 1000; i++) {
        double x = operand(), y = operand();
        take(WXUP, bits_of(x));
        CHECK(give_one(MRC(0u, 1u) | PEEK) & BIT(31));
        take(WYUP, bits_of(y));
        instruction(ADD0);
        uint64_t mx = give(RXMD | PEEK), my = give(RYMD | PEEK), rest = give(MRRC(0u, 10u) | PEEK);
        instruction(CDP(0u, 0u, 0u));
        take(WXUP | 1 << 8, bits_of(3));
        take(MCRR(0u, 0u), mx);
        take(MCRR(0u, 1u), my);
        take(MCRR(0u, 2u), rest);
        instruction(ADD1);
        instruction(NRDD);
        CHECK(same(give(MRRC(1u, 0u)), x + y));
        core()->cpu.x[0] = 0;
        CHECK(!(give_one(MRC(0u, 1u) | PEEK) & BIT(31)));
    }
}

TEST(refused) {
    rig_start();
    instruction(ADD0);
    expect_fault("while it is off");
    ready();
    instruction(CDP(3u, 1u, 0u));
    expect_fault("which coprocessor 4 does not have");
}

int main(void) {
    RUN(sums);
    RUN(products);
    RUN(quotients);
    RUN(roots);
    RUN(comparisons);
    RUN(singles);
    RUN(integers);
    RUN(saved);
    RUN(refused);
    return verdict();
}
