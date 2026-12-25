/* DAC8552 against SLAS430A: the examples of page 16, table 1 and 2, and figure 45. */
#include "bench.h"

extern const nh_model dac8552;

static bench *b;

static void bits(uint32_t word, int count) {
    for (int i = 23; i > 23 - count; i--) {
        bench_wire(b, PIN_SCLK, NH_HIGH);
        bench_wire(b, PIN_DIN, word >> i & 1 ? NH_HIGH : NH_LOW);
        bench_wire(b, PIN_SCLK, NH_LOW);
    }
}
static void send(uint32_t word, int count) {
    bench_wire(b, PIN_SYNC, NH_LOW);
    bits(word, count);
    bench_wire(b, PIN_SYNC, NH_HIGH);
}
static double a(void) {
    return bench_tuned(b, ELEM_AMPLIFIERA_VOLTS);
}
static double other(void) {
    return bench_tuned(b, ELEM_AMPLIFIERB_VOLTS);
}

int main(void) {
    b = bench_new(&dac8552, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_volts(b, PIN_VREF, 4.096);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    bench_power(b, true);
    CHECK_NEAR(a(), 0, 0);
    CHECK_NEAR(other(), 0, 0);
    /* 1: buffer A alone changes nothing, then both at once. */
    send(0x008000, 24);
    CHECK_NEAR(a(), 0, 0);
    send(0x344000, 24);
    CHECK_NEAR(a(), 2.048, 1e-9);
    CHECK_NEAR(other(), 1.024, 1e-9);
    /* 2: one after the other; the largest code is one step below the reference. */
    send(0x10ffff, 24);
    CHECK_NEAR(a(), 4.096 - 62.5e-6, 1e-9);
    CHECK_NEAR(other(), 1.024, 1e-9);
    send(0x240010, 24);
    CHECK_NEAR(other(), 1e-3, 1e-9);
    /* Interrupted after 23 bits; more than 24 do not count. */
    send(0x100000, 23);
    CHECK_NEAR(a(), 4.096 - 62.5e-6, 1e-9);
    bench_wire(b, PIN_SYNC, NH_LOW);
    bits(0x108000, 24);
    bits(0x100000, 24);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    CHECK_NEAR(a(), 2.048, 1e-9);
    /* 3: A to 1 kohm and B to 100 kohm together. */
    CHECK_NEAR(bench_load(b, PIN_VDD), 340e-6, 1e-9);
    send(0x010000, 24);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUNDA_OHMS), 1e9, 1);
    send(0x360000, 24);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUNDA_OHMS), 1e3, 1);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUNDB_OHMS), 100e3, 1);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.7e-6, 1e-12);
    /* 4: open. */
    send(0x130000, 24);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUNDA_OHMS), 1e9, 1);
    CHECK(bench_faults(b) == 0);
    send(0x808000, 24);
    CHECK(bench_faults(b) == 1);
    /* 50 ns are its shortest period up to 3.6 V, 33 ns above. */
    double supply = 5;
    for (int slow = 0; slow < 2; slow++, supply = 3.3) {
        bench_volts(b, PIN_VDD, supply);
        bench_wire(b, PIN_SYNC, NH_LOW);
        bench_spi(b, PORT_SPI, 0, 0);
        bench_word(b, PORT_SPI, 0, 8, 34 * NH_NS);
        CHECK(bench_faults(b) == 1 + slow);
        bench_wire(b, PIN_SYNC, NH_HIGH);
    }
    bench_free(b);
    return 0;
}
