/* MCP4725 against DS22039D: figures 6-1 to 6-3, table 5-3, 7.3. */
#include "bench.h"

extern const nh_model mcp4725;

static bench *powered(void) {
    bench *b = bench_new(&mcp4725, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_power(b, true);
    bench_run(b, NH_MS);
    return b;
}

static double out(bench *b) {
    return bench_tuned(b, ELEM_AMPLIFIER_VOLTS);
}

static void writes(bench *b, const uint8_t *bytes, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, bytes, n, true) == n);
}

static void reads(bench *b, const uint8_t *expected) {
    uint8_t in[5];
    CHECK(bench_i2c_read(b, PORT_I2C, in, 5) == 5);
    for (int i = 0; i < 5; i++)
        CHECK(in[i] == expected[i]);
}

int main(void) {
    bench *b = powered();
    /* The middle of the scale; power-on reset is over, no write. */
    CHECK_NEAR(out(b), 2.5, 1e-6);
    reads(b, (uint8_t[]){0xc0, 0x80, 0x00, 0x08, 0x00});
    CHECK_NEAR(bench_load(b, PIN_VDD), 210e-6, 1e-9);
    /* Fast: two in one transfer, the last one stays. */
    writes(b, (uint8_t[]){0x0f, 0xff, 0x04, 0x00}, 4);
    CHECK_NEAR(out(b), 1.25, 1e-6);
    /* Off, with 100 kohm to ground, and awake again by the call to all. */
    writes(b, (uint8_t[]){0x24, 0x00}, 2);
    CHECK(bench_tuned(b, ELEM_AMPLIFIER_VOLTS) == 0);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUND_OHMS), 100e3, 1);
    CHECK_NEAR(bench_load(b, PIN_VDD), 60e-9, 1e-12);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x09));
    CHECK_NEAR(out(b), 1.25, 1e-6);
    /* The long command, and one that is reserved. */
    writes(b, (uint8_t[]){0x40, 0xc0, 0x00}, 3);
    CHECK_NEAR(out(b), 3.75, 1e-6);
    writes(b, (uint8_t[]){0xe0, 0x00, 0x00}, 3);
    CHECK_NEAR(out(b), 3.75, 1e-6);
    /* With the EEPROM: busy for 25 ms, deaf to commands, and then it starts with it. */
    writes(b, (uint8_t[]){0x60, 0x20, 0x00}, 3);
    writes(b, (uint8_t[]){0x0f, 0xff}, 2);
    CHECK_NEAR(out(b), 0.625, 1e-6);
    bench_run(b, bench_now(b) + 24 * NH_MS);
    reads(b, (uint8_t[]){0x40, 0x20, 0x00, 0x02, 0x00});
    bench_run(b, bench_now(b) + 2 * NH_MS);
    reads(b, (uint8_t[]){0xc0, 0x20, 0x00, 0x02, 0x00});
    writes(b, (uint8_t[]){0x0f, 0xff}, 2);
    CHECK_NEAR(out(b), 5 * 4095. / 4096, 1e-6);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06));
    CHECK_NEAR(out(b), 0.625, 1e-6);
    /* The supply is the scale. Below 2 V there is nothing. */
    bench_volts(b, PIN_VDD, 3);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK_NEAR(bench_tuned(b, ELEM_AMPLIFIER_VOLTS), 0.375, 1e-6);
    bench_volts(b, PIN_VDD, 1);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_tuned(b, ELEM_AMPLIFIER_VOLTS) == 0);
    bench_free(b);
    return 0;
}
