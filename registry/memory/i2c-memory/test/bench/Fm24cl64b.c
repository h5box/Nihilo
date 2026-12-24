/* FM24CL64B against 001-84458: no pages, no waiting, WP refuses the data. */
#include "bench.h"

extern const nh_model fm24cl64b;

int main(void) {
    uint8_t got[4] = {0};
    bench *b = bench_new(&fm24cl64b, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_power(b, true);
    bench_run(b, NH_US);
    /* Behind the last address comes the first, and it can be read at once. */
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x1f, 0xfe, 1, 2, 3, 4}, 6, true) == 6);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x1f, 0xfe}, 2, false) == 2);
    CHECK(bench_i2c_read(b, PORT_I2C, got, 4) == 4);
    CHECK(got[0] == 1 && got[1] == 2 && got[2] == 3 && got[3] == 4);
    bench_wire(b, PIN_WP, NH_HIGH);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0, 0, 9}, 3, true) == 2);
    bench_wire(b, PIN_WP, NH_LOW);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0, 0}, 2, false) == 2);
    CHECK(bench_i2c_read(b, PORT_I2C, got, 1) == 1 && got[0] == 3);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
