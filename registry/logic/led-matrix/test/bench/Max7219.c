/* MAX7219 against 19-4452 Rev 4: tables 2, 5, 7, 8, 10 and 11, the chain, and no change before LOAD. */
#include "bench.h"

extern const nh_model max7219;

static bench *b;

static void bits(uint32_t value, int count) {
    for (int i = count - 1; i >= 0; i--) {
        bench_wire(b, PIN_DIN, value >> i & 1 ? NH_HIGH : NH_LOW);
        bench_wire(b, PIN_CLK, NH_HIGH);
        bench_wire(b, PIN_CLK, NH_LOW);
    }
}
static void put(uint8_t at, uint8_t value) {
    bench_wire(b, PIN_LOAD, NH_LOW);
    bits((uint32_t)at << 8 | value, 16);
    bench_wire(b, PIN_LOAD, NH_HIGH);
}
static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
/* Volts at ISET with a resistor to a supply of 5 V, against the 3 kohm of the model. */
static void rset(double ohms) {
    bench_volts(b, PIN_ISET, 5 * 3e3 / (3e3 + ohms));
}
static int lit(void) {
    static const int e[8] = {ELEM_G_AMPS, ELEM_F_AMPS, ELEM_E_AMPS, ELEM_D_AMPS,
                             ELEM_C_AMPS, ELEM_B_AMPS, ELEM_A_AMPS, ELEM_DP_AMPS};
    int what = 0;
    for (int i = 0; i < 8; i++)
        what |= (bench_tuned(b, e[i]) > 0) << i;
    return what;
}
/* The time that segment A is lit within one digit. */
static double share(void) {
    int on = 0;
    for (int i = 0; i < 640; i++) {
        on += bench_tuned(b, ELEM_A_AMPS) > 0;
        later(NH_S / 6400 / 640 * 1);
    }
    return on / 640.0;
}

int main(void) {
    b = bench_new(&max7219, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 5);
    rset(28.0e3);
    bench_wire(b, PIN_LOAD, NH_HIGH);
    bench_wire(b, PIN_CLK, NH_LOW);
    bench_power(b, true);
    /* Shut down after power-up: dark, digits at the supply. */
    CHECK(lit() == 0 && bench_drives(b, PIN_DIG0) == NH_HIGH);
    CHECK_NEAR(bench_tuned(b, ELEM_A_LOW_CLOSED), 1, 0);
    put(0x0b, 7);
    put(0x0a, 0x0f);
    put(0x09, 0xff);
    put(0x01, 0x04);
    put(0x02, 0x8c); /* H and the point */
    put(0x0c, 1);
    CHECK(bench_drives(b, PIN_DIG0) == NH_LOW && bench_drives(b, PIN_DIG1) == NH_HIGH);
    CHECK(lit() == 0x33);
    CHECK_NEAR(bench_tuned(b, ELEM_B_AMPS), 20e-3, 1e-5);
    CHECK_NEAR(bench_tuned(b, ELEM_B_LOW_CLOSED), 0, 0);
    /* 800 scans of eight digits: the next one after 156 us. */
    later(160 * NH_US);
    CHECK(bench_drives(b, PIN_DIG0) == NH_HIGH && bench_drives(b, PIN_DIG1) == NH_LOW && lit() == 0xb7);
    /* Nothing happens without LOAD. */
    bench_wire(b, PIN_LOAD, NH_LOW);
    bits(0x0c00, 16);
    CHECK(lit() == 0xb7);
    bench_wire(b, PIN_LOAD, NH_HIGH);
    CHECK(lit() == 0);
    /* Display test lights all even then, for 31/32. */
    rset(11.8e3);
    put(0x0f, 1);
    CHECK(lit() == 0xff);
    CHECK_NEAR(bench_tuned(b, ELEM_DP_AMPS), 40e-3, 1e-5);
    CHECK_NEAR(share(), 31 / 32.0, 0.01);
    put(0x0f, 0);
    CHECK(lit() == 0);
    /* The whole word again, on the 16 falling edges after it: a no-op for this chip. */
    bits(0x0a5a, 16);
    uint16_t out = 0;
    for (int i = 0; i < 16; i++) {
        bits(0, 1);
        out = (uint16_t)(out << 1 | (bench_drives(b, PIN_DOUT) == NH_HIGH));
    }
    CHECK(out == 0x0a5a);
    /* The same word through a port. */
    put(0x0b, 0);
    put(0x09, 0);
    put(0x01, 0x7e);
    rset(63.7e3);
    put(0x0a, 3);
    put(0x0c, 1);
    CHECK(lit() == 0x7e);
    CHECK_NEAR(bench_tuned(b, ELEM_A_AMPS), 10e-3, 1e-5);
    CHECK_NEAR(share(), 7 / 32.0, 0.01);
    bench_free(b);
    return 0;
}
