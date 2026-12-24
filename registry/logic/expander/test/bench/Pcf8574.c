/* PCF8574 against its data sheet, Rev. 5: chapters 8.1 to 8.5. */
#include "bench.h"

extern const nh_model pcf8574;

static void later(bench *b) {
    bench_run(b, bench_now(b) + 5 * NH_US);
}

int main(void) {
    bench *b = bench_new(&pcf8574, BENCH_PINS);
    uint8_t in[2];
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_pull_up(b, PIN_INT);
    bench_wire(b, PIN_P5, NH_LOW);
    bench_power(b, true);
    later(b);
    /* All high and weak; a pin that is low then has changed. */
    CHECK(bench_pulls(b, PIN_P0) == NH_HIGH && bench_drives(b, PIN_P0) == NH_Z);
    CHECK(!bench_level(b, PIN_INT));
    CHECK(bench_i2c_read(b, PORT_I2C, in, 2) == 2 && in[0] == 0xdf && in[1] == 0xdf);
    CHECK(bench_level(b, PIN_INT));
    bench_wire(b, PIN_P5, NH_Z);
    later(b);
    CHECK(!bench_level(b, PIN_INT));
    /* A write quiets it, too, and what it changes itself is no news. */
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0xf0, 0x3c}, 2, true) == 2);
    later(b);
    CHECK(bench_level(b, PIN_INT));
    CHECK(bench_drives(b, PIN_P0) == NH_LOW && bench_drives(b, PIN_P7) == NH_LOW && bench_drives(b, PIN_P2) == NH_Z);
    CHECK(bench_pulls(b, PIN_P0) == NH_Z);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 1) == 1 && in[0] == 0x3c);
    bench_free(b);
    return 0;
}
