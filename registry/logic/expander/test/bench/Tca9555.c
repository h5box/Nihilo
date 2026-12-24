/* TCA9555 against SCPS200E: registers in pairs, inversion, and the interrupt. */
#include "bench.h"

extern const nh_model tca9555;

static bench *powered(void) {
    bench *b = bench_new(&tca9555, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_pull_up(b, PIN_INT);
    bench_wire(b, PIN_P03, NH_HIGH);
    bench_wire(b, PIN_P13, NH_HIGH);
    bench_power(b, true);
    bench_run(b, 10 * NH_US);
    return b;
}

static void put(bench *b, uint8_t command, uint8_t first, uint8_t second) {
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){command, first, second}, 3, true) == 3);
    bench_run(b, bench_now(b) + 10 * NH_US);
}

/* Four bytes from one command on: the two ports take turns. */
static unsigned get(bench *b, uint8_t command) {
    uint8_t in[4];
    CHECK(bench_i2c_write(b, PORT_I2C, &command, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 4) == 4);
    CHECK(in[0] == in[2] && in[1] == in[3]);
    return in[0] | (unsigned)in[1] << 8;
}

static void wire(bench *b, int pin, nh_out level) {
    bench_wire(b, pin, level);
    bench_run(b, bench_now(b) + 10 * NH_US);
}

static void registers(void) {
    bench *b = powered();
    CHECK(get(b, 0) == 0x0808 && get(b, 2) == 0xffff && get(b, 4) == 0 && get(b, 6) == 0xffff);
    CHECK(bench_drives(b, PIN_P00) == NH_Z);
    put(b, 3, 0x12, 0x34); /* starts with the second of the pair */
    CHECK(get(b, 2) == 0x1234);
    put(b, 6, 0xfe, 0xeb); /* P00, P12 and P14 are outputs */
    CHECK(bench_drives(b, PIN_P00) == NH_LOW && bench_drives(b, PIN_P12) == NH_LOW);
    CHECK(bench_drives(b, PIN_P14) == NH_HIGH && bench_drives(b, PIN_P11) == NH_Z);
    put(b, 4, 0xff, 0x00);
    CHECK(get(b, 0) == (0x18 << 8 | 0xf7));
    put(b, 0, 0x55, 0x55); /* inputs cannot be written */
    CHECK(get(b, 0) == (0x18 << 8 | 0xf7));
    bench_free(b);
}

static void interrupt(void) {
    bench *b = powered();
    CHECK(bench_level(b, PIN_INT));
    bench_wire(b, PIN_P17, NH_HIGH);
    CHECK(bench_level(b, PIN_INT)); /* it takes up to 4 us */
    bench_run(b, bench_now(b) + 4 * NH_US);
    CHECK(!bench_level(b, PIN_INT));
    /* As it was before: nothing to tell. */
    wire(b, PIN_P17, NH_LOW);
    CHECK(bench_level(b, PIN_INT));
    wire(b, PIN_P17, NH_HIGH);
    /* Reading the other port alone does not count. */
    uint8_t in[1];
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0}, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 1) == 1 && !bench_level(b, PIN_INT));
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){1}, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 1) == 1 && in[0] == 0x88 && bench_level(b, PIN_INT));
    /* A pin that is an output tells nothing. */
    put(b, 6, 0xff, 0x7f);
    CHECK(bench_level(b, PIN_INT));
    bench_free(b);
}

int main(void) {
    registers();
    interrupt();
    return 0;
}
