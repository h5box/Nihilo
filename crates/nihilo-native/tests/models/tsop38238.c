/* TSOP38238 against its datasheet, figures 1 and 3, the NEC code against Vishay's document 80071, and the driver
 * with both: looked at as seldom as it allows, with every receiver, for every key. */
#include "bench.h"
#include "ir_nec.h"

#include <math.h>

extern const nh_model tsop38238;

/* The processor: it looks at the pin, and then at a clock that starts again on the way. */
static bench *watched;
bool hal_pin_read(hal_pin pin) {
    return bench_level(watched, pin);
}
uint32_t hal_micros(void) {
    return (uint32_t)(bench_now(watched) / NH_US) + 4294967000u;
}

static bench *supplied(double stretch) {
    bench *b = bench_new(&tsop38238, 4);
    bench_stimulus(b, STIM_PRESSED, 0);
    bench_stimulus(b, STIM_KEY, 0x1a);
    bench_stimulus(b, STIM_ADDRESS, 0x37);
    bench_stimulus(b, STIM_LIGHT, 2);
    bench_stimulus(b, STIM_STRETCH, stretch);
    bench_volts(b, PIN_VS, 3.3);
    bench_power(b, true);
    return b;
}
static void pass(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static int edges(bench *b, const bench_edge **list) {
    const bench_edge *all;
    int n = bench_edges(b, &all);
    /* The resistor inside pulls it up at the start. */
    *list = all;
    while (n && (*list)->high && (*list)->at == 0) {
        (*list)++;
        n--;
    }
    return n;
}
static double ms(const bench_edge *a, const bench_edge *b) {
    return (double)(b->at - a->at) / (double)NH_MS;
}

static void a_frame(double stretch) {
    bench *b = supplied(stretch);
    CHECK_NEAR(bench_load(b, PIN_VS), 0.45e-3, 1e-6);
    CHECK(bench_level(b, PIN_OUT));
    pass(b, 20);
    nh_time begun = bench_now(b);
    bench_stimulus(b, STIM_PRESSED, 1);
    pass(b, 10);
    bench_stimulus(b, STIM_PRESSED, 0);
    pass(b, 300);
    const bench_edge *e;
    CHECK(edges(b, &e) == 2 * 34);                                   /* leader, 32 bits, the end */
    double late = (double)(e[0].at - begun) / (double)NH_US * 0.038; /* periods */
    CHECK(late > 6.99 && late < 13.01);
    CHECK(!e[0].high && e[1].high);
    CHECK_NEAR(ms(&e[0], &e[2]), 13.5, 1e-3);
    CHECK_NEAR(ms(&e[2], &e[66]), 54, 0.01); /* 27 ms for each byte and its inverse, figure 5 */
    uint32_t word = 0;
    for (int i = 0; i < 34; i++) {
        double burst = ms(&e[2 * i], &e[2 * i + 1]) * 38, sent = i ? 22 : 9 * 38;
        CHECK(fabs(burst - sent) < 5.01);
        if (i && i < 33) {
            double distance = ms(&e[2 * i], &e[2 * i + 2]);
            CHECK(fabs(distance - 1.125) < 1e-3 || fabs(distance - 2.25) < 1e-3);
            word |= (uint32_t)(distance > 1.7) << (i - 1);
        }
    }
    CHECK(word == 0xe51ac837u);
    CHECK(bench_level(b, PIN_OUT) && bench_faults(b) == 0);
    bench_free(b);
}

static void held(void) {
    bench *b = supplied(0);
    bench_stimulus(b, STIM_PRESSED, 1);
    pass(b, 108 * 4 + 50);
    bench_stimulus(b, STIM_PRESSED, 0);
    pass(b, 300);
    const bench_edge *e;
    CHECK(edges(b, &e) == 68 + 4 * 4);
    for (int i = 0; i < 4; i++) {
        CHECK_NEAR(ms(&e[0], &e[68 + 4 * i]), 108 * (i + 1), 1e-3);
        CHECK_NEAR(ms(&e[68 + 4 * i], &e[70 + 4 * i]), 11.25, 1e-3);
    }
    bench_free(b);
}

static void too_dark_or_too_bright(void) {
    static const double LIGHT[] = {0.2, 31e3};
    for (int i = 0; i < 2; i++) {
        bench *b = supplied(0);
        const bench_edge *e;
        bench_stimulus(b, STIM_LIGHT, LIGHT[i]);
        bench_stimulus(b, STIM_PRESSED, 1);
        pass(b, 300);
        CHECK(edges(b, &e) == 0);
        bench_free(b);
    }
}

/* Looks at it each `us`; how many keys came, and how often one was said to be held. */
static int watch(bench *b, ir_nec *ir, double millis, double us, ir_key *key, int *holds) {
    int came = 0;
    watched = b;
    for (double t = 0; t < millis * 1e3; t += us) {
        ir_key k;
        pass(b, us * 1e-3);
        if (!ir_nec_poll(ir, PIN_OUT, &k))
            continue;
        *key = k;
        came += !k.held;
        *holds += k.held;
    }
    return came;
}

static void every_key(void) {
    for (int key = 0; key < 256; key++) {
        bench *b = supplied((key % 3) - 1);
        ir_nec ir = {0};
        ir_key got = {0};
        int holds = 0;
        bench_stimulus(b, STIM_KEY, key);
        bench_stimulus(b, STIM_ADDRESS, 255 - key / 2);
        double us = 400 - key % 7 * 30;
        watch(b, &ir, 20 + key * 0.013, us, &got, &holds);
        bench_stimulus(b, STIM_PRESSED, 1);
        CHECK(watch(b, &ir, 280, us, &got, &holds) == 1 && holds == 2);
        CHECK(got.key == key && got.address == 255 - key / 2);
        bench_stimulus(b, STIM_PRESSED, 0);
        CHECK(watch(b, &ir, 400, us, &got, &holds) == 0);
        bench_free(b);
    }
}

/* What is not whole is not given out: light that goes in the middle, and a "still held" of a key that nobody saw. */
static void half_a_frame(void) {
    bench *b = supplied(0);
    ir_nec ir = {0};
    ir_key got = {0};
    int holds = 0;
    watch(b, &ir, 20, 200, &got, &holds);
    bench_stimulus(b, STIM_PRESSED, 1);
    CHECK(watch(b, &ir, 40, 200, &got, &holds) == 0);
    bench_stimulus(b, STIM_LIGHT, 0);
    CHECK(watch(b, &ir, 10, 200, &got, &holds) == 0);
    bench_stimulus(b, STIM_LIGHT, 2);
    CHECK(watch(b, &ir, 300, 200, &got, &holds) == 0 && holds == 0);
    bench_stimulus(b, STIM_PRESSED, 0);
    watch(b, &ir, 200, 200, &got, &holds);
    bench_stimulus(b, STIM_PRESSED, 1);
    CHECK(watch(b, &ir, 90, 200, &got, &holds) == 1 && got.key == 0x1a && got.address == 0x37);
    bench_free(b);
}

/* 16 bits of address, and a key whose inverse is wrong. */
static bool words(uint32_t word, ir_key *key) {
    ir_nec ir = {0};
    uint32_t at = 20000;
    ir_nec_feed(&ir, true, at, key);
    ir_nec_feed(&ir, false, at + 9000, key);
    at += 13500;
    bool came = false;
    for (int i = 0; i < 33; i++) {
        came |= ir_nec_feed(&ir, true, at, key);
        ir_nec_feed(&ir, false, at + 560, key);
        at += word >> (i & 31) & 1 ? 2250 : 1125;
    }
    return came;
}
static void words_of_others(void) {
    ir_key key;
    CHECK(words(0xf00f1234, &key) && key.address == 0x1234 && key.key == 0x0f && !key.held);
    CHECK(!words(0xf00e1234, &key));
}

int main(void) {
    a_frame(-1);
    a_frame(0);
    a_frame(1);
    held();
    too_dark_or_too_bright();
    every_key();
    half_a_frame();
    words_of_others();
    return 0;
}
