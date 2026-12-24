/* MCP23017 against DS20001952C: both maps of the registers, pull-ups, and chapter 3.6. */
#include "bench.h"

extern const nh_model mcp23017;

static bench *powered(void) {
    bench *b = bench_new(&mcp23017, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void put(bench *b, uint8_t at, uint8_t value) {
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){at, value}, 2, true) == 2);
}

static int get(bench *b, uint8_t at) {
    uint8_t in[1] = {0};
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 1) == 1);
    return in[0];
}

static void maps(void) {
    bench *b = powered();
    uint8_t in[23];
    CHECK(get(b, 0x00) == 0xff && get(b, 0x01) == 0xff && get(b, 0x0a) == 0);
    put(b, 0x15, 0x81);
    put(b, 0x01, 0x7e);
    CHECK(bench_drives(b, PIN_GPB0) == NH_HIGH && bench_drives(b, PIN_GPB7) == NH_HIGH);
    CHECK(bench_drives(b, PIN_GPB1) == NH_Z && bench_drives(b, PIN_GPA0) == NH_Z);
    put(b, 0x13, 0x01); /* to GPIO is to OLAT */
    CHECK(get(b, 0x15) == 0x01 && bench_drives(b, PIN_GPB7) == NH_LOW);
    put(b, 0x0c, 0x02);
    CHECK(bench_pulls(b, PIN_GPA1) == NH_HIGH && bench_pulls(b, PIN_GPA0) == NH_Z && get(b, 0x12) == 0x02);
    /* From the last register on to the first. */
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x15}, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 3) == 3 && in[0] == 0x01 && in[1] == 0xff && in[2] == 0x7e);
    /* Without the sequence it goes back and forth within a pair. */
    put(b, 0x0a, 0x21);
    CHECK(get(b, 0x0b) == 0x20);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x01}, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 3) == 3 && in[0] == 0x7e && in[1] == 0xff && in[2] == 0x7e);
    /* The other map: B begins at 0x10. */
    put(b, 0x0a, 0xa0);
    CHECK(get(b, 0x10) == 0x7e && get(b, 0x1a) == 0x01 && get(b, 0x05) == 0xa0 && get(b, 0x06) == 0x02);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 1) == 1 && in[0] == 0x02);
    bench_wire(b, PIN_RESET, NH_LOW);
    CHECK(bench_drives(b, PIN_GPB0) == NH_Z);
    CHECK(bench_i2c_write(b, PORT_I2C, in, 1, true) == -1);
    bench_wire(b, PIN_RESET, NH_HIGH);
    CHECK(get(b, 0x01) == 0xff);
    bench_free(b);
}

static void change(void) {
    bench *b = powered();
    CHECK(bench_drives(b, PIN_INTA) == NH_HIGH); /* pushes and pulls, active low */
    put(b, 0x04, 0x03);
    bench_wire(b, PIN_GPA0, NH_HIGH);
    CHECK(bench_drives(b, PIN_INTA) == NH_LOW && bench_drives(b, PIN_INTB) == NH_HIGH);
    CHECK(get(b, 0x0e) == 0x01);
    /* The second one waits, and the port stays as it was caught. */
    bench_wire(b, PIN_GPA1, NH_HIGH);
    CHECK(get(b, 0x0e) == 0x01);
    CHECK(get(b, 0x10) == 0x01);
    CHECK(get(b, 0x0e) == 0x02 && bench_drives(b, PIN_INTA) == NH_LOW);
    CHECK(get(b, 0x12) == 0x03);
    CHECK(get(b, 0x0e) == 0 && bench_drives(b, PIN_INTA) == NH_HIGH);
    bench_free(b);
}

/* Against DEFVAL it goes on for as long as it lasts, whatever has been read. */
static void level(void) {
    bench *b = powered();
    put(b, 0x0a, 0x44); /* joined, open drain */
    CHECK(bench_drives(b, PIN_INTA) == NH_Z && bench_drives(b, PIN_INTB) == NH_Z);
    bench_wire(b, PIN_GPB4, NH_HIGH);
    put(b, 0x07, 0x10);
    put(b, 0x09, 0x10);
    put(b, 0x05, 0x10);
    CHECK(bench_drives(b, PIN_INTA) == NH_Z);
    bench_wire(b, PIN_GPB4, NH_LOW);
    CHECK(bench_drives(b, PIN_INTA) == NH_LOW && bench_drives(b, PIN_INTB) == NH_LOW);
    CHECK(get(b, 0x13) == 0 && bench_drives(b, PIN_INTA) == NH_LOW);
    bench_wire(b, PIN_GPB4, NH_HIGH);
    CHECK(get(b, 0x11) == 0 && bench_drives(b, PIN_INTA) == NH_Z);
    put(b, 0x0a, 0x02); /* active high, and each on its own */
    CHECK(bench_drives(b, PIN_INTA) == NH_LOW);
    bench_wire(b, PIN_GPB4, NH_LOW);
    CHECK(bench_drives(b, PIN_INTB) == NH_HIGH && bench_drives(b, PIN_INTA) == NH_LOW);
    bench_free(b);
}

int main(void) {
    maps();
    change();
    level();
    return 0;
}
