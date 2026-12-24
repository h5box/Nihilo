/* AT24C256C against 8568E: pages of 64 bytes, the last address, WP. */
#include "bench.h"

extern const nh_model at24c256c;

static bench *b;

static int byte_at(unsigned at) {
    uint8_t got = 0;
    if (bench_i2c_write(b, PORT_I2C, (const uint8_t[]){(uint8_t)(at >> 8), (uint8_t)at}, 2, false) != 2)
        return -1;
    return bench_i2c_read(b, PORT_I2C, &got, 1) == 1 ? got : -1;
}

int main(void) {
    uint8_t page[2 + 64] = {0x7f, 0xc0};
    b = bench_new(&at24c256c, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_power(b, true);
    for (int i = 0; i < 64; i++)
        page[2 + i] = (uint8_t)i;
    CHECK(bench_i2c_write(b, PORT_I2C, page, 66, true) == 66);
    bench_run(b, 6 * NH_MS);
    CHECK(byte_at(0x7fc0) == 0 && byte_at(0x7fff) == 63);
    CHECK(byte_at(0x7fbf) == 0xff && byte_at(0) == 0xff);
    /* The highest bit of the address means nothing. */
    CHECK(byte_at(0xffff) == 63);
    bench_wire(b, PIN_WP, NH_HIGH);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0, 0, 9}, 3, true) == 3);
    bench_run(b, 12 * NH_MS);
    CHECK(byte_at(0) == 0xff);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
