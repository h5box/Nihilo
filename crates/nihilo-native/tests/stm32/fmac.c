/* fmac.c - the accelerator for filters. RM chapter 18. What it computes is compared with sums in floating
 * point; ST's own examples, with their reference values, are in stm32_library.rs. */
#include "rig.h"

#include <math.h>

#define FMAC 0x40021400u
#define X1CFG (FMAC + 0)
#define X2CFG (FMAC + 4)
#define YCFG (FMAC + 8)
#define PARAM (FMAC + 0xc)
#define FCR (FMAC + 0x10)
#define FSR (FMAC + 0x14)
#define WDATA (FMAC + 0x18)
#define RDATA (FMAC + 0x1c)
#define START BIT(31)
enum { LOAD_X1 = 1, LOAD_X2, LOAD_Y, FIR = 8, IIR };
#define FUNC(f) (START | (uint32_t)(f) << 24)
#define GAIN(r) ((uint32_t)(r) << 16)
#define TWO(q) ((uint32_t)(q) << 8)
#define BUFFER(base, size) ((uint32_t)(size) << 8 | (uint32_t)(base))
#define WATERMARK(n) ((uint32_t)(n) << 24)
#define RIEN BIT(0)
#define WIEN BIT(1)
#define OVFLIEN BIT(2)
#define UNFLIEN BIT(3)
#define SATIEN BIT(4)
#define DMAREN BIT(8)
#define DMAWEN BIT(9)
#define CLIPEN BIT(15)
#define FRESET BIT(16)
#define YEMPTY BIT(0)
#define X1FULL BIT(1)
#define OVFL BIT(8)
#define UNFL BIT(9)
#define SAT BIT(10)
enum { FMAC_IRQ = 101, DMA_READ = 110, DMA_WRITE = 111 };

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 0x17);
}

static uint32_t q15(double v) {
    return (uint32_t)(int32_t)floor(v * 32768 + 0.5) & 0xffff;
}
static double real(uint32_t v) {
    return (int16_t)v / 32768.0;
}
static void load(int function, const double *v, uint32_t p, uint32_t q) {
    set(PARAM, FUNC(function) | TWO(q) | p);
    for (uint32_t i = 0; i < p + q; i++) {
        CHECK(get(PARAM) & START);
        set(WDATA, q15(v[i]));
    }
    CHECK(!(get(PARAM) & START));
}

/* As figure 50: four taps, room for six samples and two results. */
TEST(fir) {
    start();
    static const double b[4] = {0.5, -0.25, 0.125, 0.3};
    static const double x[8] = {0.1, 0.7, -0.6, 0.33, 0.9, -0.95, 0.2, 0.4};
    CHECK(get(FSR) == YEMPTY);
    set(X2CFG, BUFFER(0, 4));
    set(X1CFG, BUFFER(4, 6));
    set(YCFG, BUFFER(10, 2));
    load(LOAD_X2, b, 4, 0);
    load(LOAD_X1, x, 4, 0);
    set(PARAM, FUNC(FIR) | 4);
    CHECK(get(FSR) == YEMPTY); /* two spaces left */
    set(WDATA, q15(x[4]));
    set(WDATA, q15(x[5]));
    run_for(NH_US);
    CHECK(get(FSR) == 0); /* two results, and two samples are not needed any more */
    for (int n = 3; n < 8; n++) {
        if (n > 5)
            set(WDATA, q15(x[n]));
        run_for(NH_US);
        double sum = 0;
        for (int k = 0; k < 4; k++)
            sum += b[k] * x[n - k];
        CHECK_NEAR(real(get(RDATA)), sum, 1.5e-4);
        run_for(NH_US);
    }
    CHECK(get(FSR) == YEMPTY); /* no sample, no result */
    /* Results that nobody fetches hold it up, then samples have no room. */
    for (int i = 0; i < 5; i++) {
        set(WDATA, 0);
        run_for(NH_US);
    }
    CHECK(get(FSR) == X1FULL);
    CHECK(!(get(FSR) & OVFL));
    set(WDATA, 0);
    CHECK(get(FSR) == (X1FULL | OVFL));
    set(PARAM, 0);
    CHECK(!(get(PARAM) & START));
}

/* A low-pass of the first order meets its step response, 1 - a^n, from the state that was loaded. */
TEST(iir) {
    start();
    double a = 0.9, b[3] = {1 - a, 0, a}, none[2] = {0, 0.5}, y = 0.5;
    set(X2CFG, BUFFER(0, 3));
    set(X1CFG, BUFFER(3, 3));
    set(YCFG, BUFFER(6, 2));
    load(LOAD_X2, b, 2, 1);
    load(LOAD_X1, none, 1, 0);
    load(LOAD_Y, none + 1, 1, 0);
    CHECK(get(FSR) & YEMPTY); /* what was loaded is no result */
    set(PARAM, FUNC(IIR) | TWO(1) | 2);
    for (int n = 0; n < 60; n++) {
        set(WDATA, q15(0.75));
        run_for(200 * NH_NS);
        CHECK(!(get(FSR) & YEMPTY));
        y = 0.1 * 0.75 + a * y;
        CHECK_NEAR(real(get(RDATA)), y, 1e-3);
    }
    CHECK(y > 0.749);
}

/* 18.3.7: gain, what is cut off, what is held at the limit, and the accumulator of 26 bits. */
TEST(numbers) {
    start();
    double big[8] = {-1, -1, -1, -1, -1, -1, -1, -1};
    double b[2] = {0.5, 0.25}, x[2] = {0.5, 0.5};
    set(X2CFG, BUFFER(0, 8));
    set(X1CFG, BUFFER(8, 9));
    set(YCFG, BUFFER(17, 1));
    for (uint32_t r = 0; r < 3; r++)
        for (int clip = 0; clip < 2; clip++) {
            set(FCR, FRESET | (clip ? CLIPEN : 0));
            CHECK(get(FCR) == (clip ? CLIPEN : 0));
            load(LOAD_X2, b, 2, 0);
            load(LOAD_X1, x, 2, 0);
            set(PARAM, FUNC(FIR) | GAIN(r) | 2);
            run_for(NH_US);
            uint32_t want = 0x3000u << r; /* 0.375, 0.75, 1.5 */
            CHECK(get(RDATA) == (r == 2 && clip ? 0x7fff : want & 0xffff));
        }
    /* Eight times -1 by -1 are 8, one more than fits. */
    set(FCR, FRESET);
    load(LOAD_X2, big, 8, 0);
    load(LOAD_X1, big, 8, 0);
    enable(FMAC_IRQ);
    set(FCR, SATIEN);
    set(PARAM, FUNC(FIR) | 8);
    run_for(NH_US);
    CHECK(get(FSR) & SAT);
    CHECK(entered() == FMAC_IRQ);
    set(FCR, FRESET);
    leave();
    CHECK(get(FSR) == YEMPTY && get(PARAM) == 0);
    /* The smallest product is lost: each is cut to 22 bits behind the point. */
    double least[2] = {1 / 32768.0, 0};
    load(LOAD_X2, least, 2, 0);
    load(LOAD_X1, least, 2, 0);
    set(PARAM, FUNC(FIR) | GAIN(7) | 2);
    run_for(NH_US);
    CHECK(get(RDATA) == 0);
    double less[2] = {-1 / 32768.0, 0};
    set(FCR, FRESET);
    load(LOAD_X2, least, 2, 0);
    load(LOAD_X1, less + 1, 1, 0);
    set(PARAM, FUNC(FIR) | GAIN(7) | 2);
    set(WDATA, 0xffff);
    run_for(NH_US);
    CHECK(get(RDATA) == 0xffff); /* downwards */
}

TEST(watermarks) {
    start();
    double b[2] = {0.5, 0.5};
    set(X2CFG, BUFFER(0, 2));
    set(X1CFG, BUFFER(2, 9) | WATERMARK(2));
    set(YCFG, BUFFER(11, 8) | WATERMARK(1));
    load(LOAD_X2, b, 2, 0);
    enable(FMAC_IRQ);
    set(FCR, WIEN | RIEN);
    CHECK(entered() == NO_HANDLER);
    set(PARAM, FUNC(FIR) | 2);
    CHECK(entered() == FMAC_IRQ);
    set(WDATA, q15(0.5));
    set(WDATA, q15(0.5));
    run_for(NH_US);
    CHECK(get(FSR) & YEMPTY); /* one result is less than two */
    set(FCR, RIEN);
    leave();
    run_for(NH_US);
    CHECK(entered() == NO_HANDLER);
    set(WDATA, q15(0.5));
    run_for(NH_US);
    CHECK(entered() == FMAC_IRQ);
    CHECK(get(RDATA) == 0x4000);
    leave();
    run_for(NH_US);
    CHECK(entered() == NO_HANDLER);
    get(RDATA);
    CHECK(!(get(FSR) & UNFL));
    get(RDATA);
    CHECK(get(FSR) & UNFL);
}

/* Samples come and results go without the program: a moving average of a ramp. */
TEST(dma) {
    start();
    uint32_t from = 0x20000100, to = 0x20000400;
    double b[2] = {0.5, 0.5};
    enum { SAMPLES = 64 };
    for (uint32_t i = 0; i < SAMPLES; i++)
        set16(from + 2 * i, 256 * i);
    set(X2CFG, BUFFER(0, 2));
    set(X1CFG, BUFFER(2, 4));
    set(YCFG, BUFFER(6, 2));
    load(LOAD_X2, b, 2, 0);
    set(DMAMUX(0), DMA_WRITE); /* of channel 1 */
    set(DMAMUX(1), DMA_READ);
    set(CPAR(DMA1, 1), WDATA);
    set(CMAR(DMA1, 1), from);
    set(CNDTR(DMA1, 1), SAMPLES);
    set(CCR_(DMA1, 1), 1 << 10 | 2 << 8 | 1 << 7 | 1 << 4 | 1);
    set(CPAR(DMA1, 2), RDATA);
    set(CMAR(DMA1, 2), to);
    set(CNDTR(DMA1, 2), SAMPLES - 1);
    set(CCR_(DMA1, 2), 1 << 10 | 2 << 8 | 1 << 7 | 1);
    set(FCR, DMAREN | DMAWEN);
    run_for(NH_US);
    CHECK(get(CNDTR(DMA1, 1)) == SAMPLES);
    set(PARAM, FUNC(FIR) | 2);
    run_for(20 * NH_US);
    CHECK(get(CNDTR(DMA1, 1)) == 0 && get(CNDTR(DMA1, 2)) == 0);
    CHECK(get(FSR) == YEMPTY);
    for (uint32_t i = 0; i < SAMPLES - 1; i++)
        CHECK(get16(to + 2 * i) == 256 * i + 128);
}

TEST(misuse) {
    start();
    double b[2] = {0.5, 0.5};
    set(X2CFG, BUFFER(0, 2));
    set(X1CFG, BUFFER(2, 3));
    set(YCFG, BUFFER(5, 1));
    load(LOAD_X2, b, 2, 0);
    set(PARAM, FUNC(FIR) | 4);
    expect_fault("has room for 3 samples, but its filter has 4 taps");
    set(PARAM, 0);
    set(PARAM, FUNC(5));
    expect_fault("reserved value in FUNC");
    set(PARAM, FUNC(FIR) | 1);
    expect_fault("from 2 to 127");
    set(PARAM, FUNC(FIR) | 2);
    set(X1CFG, 0);
    expect_fault("only be changed while START");
    CHECK(get(X1CFG) == BUFFER(2, 3));
    set(PARAM, 0);
    set(X1CFG, BUFFER(250, 10));
    set(PARAM, FUNC(FIR) | 2);
    expect_fault("reaches beyond its 256 words");
    set16(FCR, 0);
    expect_fault("only takes words");
}

int main(void) {
    RUN(fir);
    RUN(iir);
    RUN(numbers);
    RUN(watermarks);
    RUN(dma);
    RUN(misuse);
    return verdict();
}
