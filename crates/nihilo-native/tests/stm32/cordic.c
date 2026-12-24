/* cordic.c - the CORDIC coprocessor. RM chapter 17. What it computes is compared with the mathematics
 * library, within the errors that table 118 promises. */
#include "rig.h"

#include <math.h>
#include <stdio.h>

#define CORDIC 0x40020c00u
#define CSR (CORDIC + 0)
#define WDATA (CORDIC + 4)
#define RDATA (CORDIC + 8)
enum { COS, SIN, PHASE, MODULUS, ATAN, COSH, SINH, ATANH, LN, SQRT, FUNCTIONS };
enum { CORDIC_IRQ = 100, DMA_READ = 112, DMA_WRITE = 113 };
#define PRECISION(n) ((uint32_t)(n) << 4)
#define SCALE(n) ((uint32_t)(n) << 8)
#define IEN BIT(16)
#define DMAREN BIT(17)
#define DMAWEN BIT(18)
#define NRES BIT(19)
#define NARGS BIT(20)
#define RESSIZE BIT(21)
#define ARGSIZE BIT(22)
#define RRDY BIT(31)
#define PI 3.14159265358979323846

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 0xf);
}

static uint32_t q31(double v) {
    double s = floor(v * 0x1p31 + 0.5);
    return s >= 0x1p31 ? 0x7fffffffu : (uint32_t)(int32_t)s;
}
static double real(uint32_t v) {
    return (int32_t)v * 0x1p-31;
}
static double real16(uint32_t v) {
    return (int16_t)v * 0x1p-15;
}
static double between(uint32_t *seed, double from, double to) {
    return from + (to - from) * random_below(seed, 1u << 30) * 0x1p-30;
}

/* Table 118, as exponents of the largest error after 4, 8, .. 24 steps, for results of 32 bits */
static const int promised[FUNCTIONS][6] = {
    [COS] = {3, 7, 11, 15, 18, 19},     [SIN] = {3, 7, 11, 15, 18, 19},   [PHASE] = {3, 7, 11, 15, 18, 19},
    [MODULUS] = {3, 7, 11, 15, 18, 19}, [ATAN] = {3, 7, 11, 15, 18, 19},  [COSH] = {2, 6, 10, 13, 17, 18},
    [SINH] = {2, 6, 10, 13, 17, 18},    [ATANH] = {2, 6, 10, 13, 17, 18}, [LN] = {2, 6, 10, 13, 17, 18},
    [SQRT] = {7, 14, 19, 19, 19, 19}};

TEST(functions) {
    start();
    uint32_t seed = 1;
    for (uint32_t f = 0; f < FUNCTIONS; f++)
        for (int precision = 1; precision <= 6; precision++) {
            bool two = f <= MODULUS, pair = two || f == COSH || f == SINH;
            uint32_t scale = f >= COSH && f <= LN ? 1 : 0;
            double worst = 0;
            set(CSR, f | PRECISION(precision) | SCALE(scale) | (two ? NARGS : 0) | (pair ? NRES : 0));
            for (int i = 0; i < 400; i++) {
                static const double from[] = {-1, -1, -0.7, -0.7, -1, -0.559, -0.559, -0.403, 0.054, 0.027};
                static const double to[] = {1, 1, 0.7, 0.7, 1, 0.559, 0.559, 0.403, 0.5, 0.75};
                double a = between(&seed, from[f], to[f]), b = between(&seed, f < PHASE ? 0.0 : -0.7, 0.7);
                double x = a * (1 << scale), one = 0, other = 0;
                if ((f == PHASE || f == MODULUS) && hypot(a, b) <= 0.5)
                    continue; /* note 2 */
                switch (f) {
                case COS:
                    one = b * cos(PI * a), other = b * sin(PI * a);
                    break;
                case SIN:
                    one = b * sin(PI * a), other = b * cos(PI * a);
                    break;
                case PHASE:
                    one = atan2(b, a) / PI, other = hypot(a, b);
                    break;
                case MODULUS:
                    one = hypot(a, b), other = atan2(b, a) / PI;
                    break;
                case ATAN:
                    one = atan(a) / PI;
                    break;
                case COSH:
                    one = cosh(x) / 2, other = sinh(x) / 2;
                    break;
                case SINH:
                    one = sinh(x) / 2, other = cosh(x) / 2;
                    break;
                case ATANH:
                    one = atanh(x) / 2;
                    break;
                case LN:
                    one = log(x) / 4;
                    break;
                default:
                    one = sqrt(x);
                }
                set(WDATA, q31(a));
                if (two)
                    set(WDATA, q31(b));
                double e = fabs(real(get(RDATA)) - one);
                worst = fmax(worst, e > 1.9 ? 2 - e : e); /* half a turn is the same as minus half a turn */
                if (pair) {
                    e = fabs(real(get(RDATA)) - other);
                    worst = fmax(worst, e > 1.9 ? 2 - e : e);
                }
            }
            double limit = exp2(-promised[f][precision - 1]) + 0x1p-20; /* note 1 */
            if (worst > limit)
                printf("function %u, precision %d: %g instead of %g\n", (unsigned)f, precision, worst, limit);
            CHECK(worst <= limit);
            /* A run over ever more steps gains; one that ignored PRECISION would be too good. */
            CHECK(precision > 3 || worst > limit / 64);
        }
}

/* Tables 110, 115 and 117: the scale moves the range. */
TEST(scales) {
    start();
    for (int n = 0; n <= 7; n++) {
        double x = 0.9 * (1 << n);
        set(CSR, ATAN | PRECISION(6) | SCALE(n));
        set(WDATA, q31(x / (1 << n)));
        CHECK_NEAR(real(get(RDATA)) * (1 << n), atan(x) / PI, 0x1p-18 * (1 << n));
    }
    static const double numbers[] = {0.5, 2, 5, 9};
    for (int n = 1; n <= 4; n++) {
        double x = numbers[n - 1];
        set(CSR, LN | PRECISION(6) | SCALE(n));
        set(WDATA, q31(x / (1 << n)));
        CHECK_NEAR(real(get(RDATA)) * (2 << n), log(x), 0x1p-17 * (2 << n));
    }
    static const double squares[] = {0.5, 1.5, 2.3};
    for (int n = 0; n <= 2; n++) {
        double x = squares[n];
        set(CSR, SQRT | PRECISION(6) | SCALE(n));
        set(WDATA, q31(x / (1 << n)));
        CHECK_NEAR(real(get(RDATA)) * (1 << n), sqrt(x), 0x1p-18 * (1 << n));
    }
}

/* 17.3.6: how many writes start it, how many reads free it, and what waits meanwhile. */
TEST(order) {
    start();
    CHECK(get(CSR) == 0x50);
    /* After a reset the modulus is 1. */
    set(WDATA, q31(0.25));
    CHECK(!(get(CSR) & RRDY));
    run_for(NH_US);
    CHECK(get(CSR) == (RRDY | 0x50));
    CHECK_NEAR(real(get(RDATA)), sqrt(0.5), 1e-5);
    CHECK(get(CSR) == 0x50);

    /* A second calculation waits until the first has been read, with the settings of its start. */
    set(CSR, SIN | PRECISION(5) | NRES | NARGS);
    set(WDATA, q31(0.5));
    CHECK(!(get(CSR) & RRDY));
    set(WDATA, q31(0.25));
    set(WDATA, q31(0.0));
    set(WDATA, q31(0.75));
    run_for(NH_US);
    CHECK_NEAR(real(get(RDATA)), 0.25, 1e-5);
    CHECK(get(CSR) & RRDY);
    CHECK_NEAR(real(get(RDATA)), 0, 1e-5);
    CHECK(!(get(CSR) & RRDY));
    run_for(NH_US);
    CHECK(get(CSR) & RRDY);
    CHECK_NEAR(real(get(RDATA)), 0, 1e-5);
    CHECK_NEAR(real(get(RDATA)), 0.75, 1e-5);

    /* The modulus stays: from now on only angles. */
    set(CSR, SIN | PRECISION(5));
    set(WDATA, q31(0.5));
    CHECK_NEAR(real(get(RDATA)), 0.75, 1e-5);

    /* One that waits is replaced by another. */
    set(WDATA, q31(0.0));
    set(WDATA, q31(0.5));
    set(WDATA, q31(-0.5));
    CHECK_NEAR(real(get(RDATA)), 0, 1e-5);
    CHECK_NEAR(real(get(RDATA)), -0.75, 1e-5);
    CHECK(!(get(CSR) & RRDY));
}

/* The number of cycles is PRECISION, 17.3.5 */
TEST(cycles) {
    start();
    double period = 1e9 / rig_hertz(); /* ns */
    for (int precision = 1; precision <= 15; precision++) {
        set(CSR, COS | PRECISION(precision));
        run_for(NH_US);
        nh_time from = bench_now(b);
        set(WDATA, 0);
        while (!(get(CSR) & RRDY))
            run_for(NH_NS);
        CHECK_NEAR((double)(bench_now(b) - from) / NH_NS, precision * period, period + 1);
        get(RDATA);
    }
}

/* Two halves of a word each way */
TEST(halves) {
    start();
    set(CSR, COS | PRECISION(6) | ARGSIZE | RESSIZE);
    set(WDATA, 0x4000u << 16 | 0x2000); /* 0.5 at 45 degrees */
    uint32_t v = get(RDATA);
    CHECK_NEAR(real16(v), 0.5 * sqrt(0.5), 0x1p-14);
    CHECK_NEAR(real16(v >> 16), 0.5 * sqrt(0.5), 0x1p-14);
    CHECK(!(get(CSR) & RRDY));
    set(WDATA, 0x4000u << 16 | 0xc000); /* and at -90 */
    v = get(RDATA);
    CHECK_NEAR(real16(v), 0, 0x1p-14);
    CHECK_NEAR(real16(v >> 16), -0.5, 0x1p-14);
}

TEST(interrupt) {
    start();
    enable(CORDIC_IRQ);
    set(CSR, SQRT | PRECISION(3) | IEN);
    set(WDATA, q31(0.25));
    run_for(NH_US);
    CHECK(entered() == CORDIC_IRQ);
    CHECK_NEAR(real(get(RDATA)), 0.5, 1e-5);
    leave();
    run_for(NH_US);
    CHECK(entered() == NO_HANDLER);
}

/* 17.3.9: a table of angles becomes one of cosines and sines, without the core. */
TEST(dma) {
    start();
    enum { ANGLES = 64 };
    uint32_t from = 0x20000100u, to = 0x20001000u;
    for (uint32_t i = 0; i < ANGLES; i++)
        set(from + 4 * i, i << 26);
    set(CSR, COS | PRECISION(6) | NRES);
    set(DMAMUX(0), DMA_WRITE);
    set(CPAR(DMA1, 1), WDATA);
    set(CMAR(DMA1, 1), from);
    set(CNDTR(DMA1, 1), ANGLES);
    set(CCR_(DMA1, 1), 2 << 10 | 2 << 8 | 1 << 7 | 1 << 4 | 1);
    set(DMAMUX(1), DMA_READ);
    set(CPAR(DMA1, 2), RDATA);
    set(CMAR(DMA1, 2), to);
    set(CNDTR(DMA1, 2), 2 * ANGLES);
    set(CCR_(DMA1, 2), 2 << 10 | 2 << 8 | 1 << 7 | 1);
    set_bits(CSR, DMAREN | DMAWEN);
    run_for(20 * NH_US);
    CHECK(get(CNDTR(DMA1, 1)) == 0);
    CHECK(get(CNDTR(DMA1, 2)) == 0);
    for (uint32_t i = 0; i < ANGLES; i++) {
        CHECK_NEAR(real(get(to + 8 * i)), cos(2 * PI * i / ANGLES), 1e-5);
        CHECK_NEAR(real(get(to + 8 * i + 4)), sin(2 * PI * i / ANGLES), 1e-5);
    }
}

TEST(misuse) {
    start();
    set(CSR, SQRT | PRECISION(6));
    set(WDATA, q31(0.9));
    expect_fault("gets 0.9000, but works from 0.027 to 0.875");
    get(RDATA);
    set(CSR, COSH | PRECISION(6));
    set(WDATA, q31(0.1));
    expect_fault("takes no SCALE of 0");
    get(RDATA);
    set(CSR, 12 | PRECISION(6));
    set(WDATA, 0);
    expect_fault("reserved value in FUNC");
    get(RDATA);
    set(CSR, COS | PRECISION(0));
    set(WDATA, 0);
    expect_fault("reserved value in PRECISION");
    get(RDATA);
    set(CSR, PHASE | PRECISION(6) | NARGS);
    set(WDATA, q31(0.5));
    set(WDATA, q31(0.5));
    CHECK_NEAR(real(get(RDATA)), 0.25, 1e-5);
    set(CSR, COS | PRECISION(6));
    set(WDATA, 0);
    expect_fault("another function since its second argument");
    get(RDATA);
    set16(CSR, 0x60);
    expect_fault("only takes words");
}

int main(void) {
    RUN(functions);
    RUN(scales);
    RUN(order);
    RUN(cycles);
    RUN(halves);
    RUN(interrupt);
    RUN(dma);
    RUN(misuse);
    return verdict();
}
