/* HT16K33A against Rev. 1.11: the frame of page 15, the dimming of page 16, blinking of page 13, the keys of
 * pages 18 to 20, standby of pages 10 and 11. */
#include "bench.h"

extern const nh_model ht16k33;

static bench *b;

static void send(const uint8_t *out, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, out, n, true) == n);
}
static void command(uint8_t what) {
    send(&what, 1);
}
static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
static double low(int com) {
    return bench_tuned(b, ELEM_COM0_LOW_CLOSED + (ELEM_COM1_LOW_CLOSED - ELEM_COM0_LOW_CLOSED) * com);
}
static bool on(int row) {
    return bench_tuned(b, ELEM_ROW0_AMPS + (ELEM_ROW1_AMPS - ELEM_ROW0_AMPS) * row) > 0;
}
/* Microseconds of a frame in which a common is low, and its row is on. */
static void frame(int com, int row, int *common, int *lit) {
    *common = *lit = 0;
    for (int i = 0; i < 9504; i++) {
        later(NH_US);
        *common += low(com) == 1;
        *lit += low(com) == 1 && on(row);
    }
}
/* A key between COM1 + `line` and a row for some frames. */
static void press(int line, int pin, int frames) {
    for (int i = 0; i < frames * 9504 / 8; i++) {
        bool high = bench_tuned(b, ELEM_COM1_HIGH_CLOSED + (ELEM_COM2_HIGH_CLOSED - ELEM_COM1_HIGH_CLOSED) * line) == 1;
        bench_volts(b, pin, high ? 4.8 : 0);
        later(8 * NH_US);
    }
    bench_volts(b, pin, 0);
}
static void keys(uint8_t want0, uint8_t want1, uint8_t want2) {
    const uint8_t from = 0x40;
    uint8_t in[6];
    CHECK(bench_i2c_write(b, PORT_I2C, &from, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 6) == 6);
    CHECK(in[0] == want0 && in[2] == want1 && in[4] == want2);
    CHECK(in[1] == 0 && in[3] == 0 && in[5] == 0);
}
static uint8_t flag(void) {
    const uint8_t from = 0x60;
    uint8_t in;
    CHECK(bench_i2c_write(b, PORT_I2C, &from, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, &in, 1) == 1);
    return in;
}

int main(void) {
    static const uint8_t clear[17], some[3] = {0x0e, 0x81, 0}, wrap[4] = {0x0f, 0, 0x05, 0};
    int common, lit;
    b = bench_new(&ht16k33, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_power(b, true);
    /* Standby: COM0 to COM3 high, 1 uA, and nothing but the start of the clock counts. */
    CHECK_NEAR(bench_tuned(b, ELEM_COM3_HIGH_CLOSED), 1, 0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1e-6, 1e-9);
    command(0x81);
    CHECK(bench_faults(b) == 1);
    command(0x21);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1e-3, 1e-9);
    frame(0, 0, &common, &lit);
    CHECK(common == 0); /* the display is off */
    send(clear, 17);
    send(some, 3);
    send(wrap, 4); /* 0FH, and then from the start */
    command(0x81);
    later(20 * NH_MS);
    frame(7, 7, &common, &lit);
    CHECK_NEAR(common, 1040, 2);
    CHECK_NEAR(lit, 1024, 2);
    frame(7, 1, &common, &lit);
    CHECK(lit == 0);
    frame(0, 2, &common, &lit);
    CHECK_NEAR(lit, 1024, 2);
    command(0xe0);
    later(20 * NH_MS);
    frame(7, 0, &common, &lit);
    CHECK_NEAR(common, 1040, 2);
    CHECK_NEAR(lit, 64, 2);
    /* 1 Hz: half of the time. */
    command(0x85);
    int bright = 0;
    for (int i = 0; i < 200; i++) {
        frame(7, 0, &common, &lit);
        bright += lit > 32;
    }
    CHECK_NEAR(bright, 100, 6);
    command(0x81);
    /* A key counts after two looks, is told once, and again when it has been let go. */
    command(0xa1);
    CHECK(flag() == 0);
    CHECK_NEAR(bench_tuned(b, ELEM_INT_LOW_CLOSED), 0, 0);
    press(1, PIN_ROW2, 1);
    later(30 * NH_MS);
    CHECK(flag() == 0);
    press(1, PIN_ROW2, 4);
    CHECK(flag() == 0xff);
    CHECK_NEAR(bench_tuned(b, ELEM_INT_LOW_CLOSED), 1, 0);
    keys(0, 0x04, 0);
    CHECK(flag() == 0);
    CHECK_NEAR(bench_tuned(b, ELEM_INT_LOW_CLOSED), 0, 0);
    later(30 * NH_MS);
    keys(0, 0, 0);
    press(1, PIN_ROW2, 3);
    keys(0, 0x04, 0);
    /* Held on: not again. */
    later(30 * NH_MS);
    press(0, PIN_ROW0, 3);
    press(2, PIN_ROW6, 3);
    keys(0x01, 0, 0x40);
    /* The other level of the pin, and as a row again. */
    command(0xa3);
    CHECK_NEAR(bench_tuned(b, ELEM_INT_LOW_CLOSED), 1, 0);
    command(0xa0);
    CHECK_NEAR(bench_tuned(b, ELEM_INT_LOW_CLOSED), 0, 0);
    /* Standby, and a key ends it. */
    command(0x20);
    later(50 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1e-6, 1e-9);
    bench_volts(b, PIN_ROW3, 4.8);
    later(11 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1e-3, 1e-9);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
    return 0;
}
