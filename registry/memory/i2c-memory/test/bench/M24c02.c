/* M24C02 against DocID024020: pages of 16 bytes, one byte of address, WC, 5 ms. */
#include "bench.h"

extern const nh_model m24c02;

static bench *powered(void) {
    bench *b = bench_new(&m24c02, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static int byte_at(bench *b, uint8_t at) {
    uint8_t got = 0;
    if (bench_i2c_write(b, PORT_I2C, &at, 1, false) != 1 || bench_i2c_read(b, PORT_I2C, &got, 1) != 1)
        return -1;
    return got;
}

static void a_page_begins_again(void) {
    bench *b = powered();
    CHECK(byte_at(b, 0) == 0xff);
    /* Four bytes from 0x1e: two of them come round to 0x10 and 0x11. */
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x1e, 1, 2, 3, 4}, 5, true) == 5);
    /* Nobody answers while it writes. */
    later(b, 4900 * NH_US);
    CHECK(byte_at(b, 0x1e) == -1);
    later(b, 200 * NH_US);
    CHECK(byte_at(b, 0x1e) == 1 && byte_at(b, 0x1f) == 2);
    CHECK(byte_at(b, 0x10) == 3 && byte_at(b, 0x11) == 4);
    CHECK(byte_at(b, 0x20) == 0xff);
    bench_free(b);
}

static void without_a_stop_nothing_is_kept(void) {
    bench *b = powered();
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x40, 9}, 2, false) == 2);
    CHECK(byte_at(b, 0x40) == 0xff);
    later(b, 10 * NH_MS);
    CHECK(byte_at(b, 0x40) == 0xff);
    /* With WC high the address is taken, the data is not. */
    bench_wire(b, PIN_WC, NH_HIGH);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x40, 9}, 2, true) == 1);
    bench_wire(b, PIN_WC, NH_LOW);
    CHECK(byte_at(b, 0x40) == 0xff);
    bench_free(b);
}

static void the_supply_goes(void) {
    bench *b = powered();
    bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x40, 9}, 2, true);
    later(b, 10 * NH_MS);
    bench_volts(b, PIN_VCC, 0);
    later(b, NH_MS);
    CHECK(byte_at(b, 0x40) == -1);
    bench_volts(b, PIN_VCC, 3.3);
    later(b, NH_MS);
    CHECK(byte_at(b, 0x40) == 9);
    /* In the middle of a write: not the old value, not the new one. */
    bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x40, 8}, 2, true);
    bench_volts(b, PIN_VCC, 0);
    later(b, 2 * NH_MS);
    bench_volts(b, PIN_VCC, 3.3);
    later(b, 10 * NH_MS);
    CHECK(byte_at(b, 0x40) != 9 && byte_at(b, 0x40) != 8);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    a_page_begins_again();
    without_a_stop_nothing_is_kept();
    the_supply_goes();
    return 0;
}
