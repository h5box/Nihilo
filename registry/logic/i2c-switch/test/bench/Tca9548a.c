/* TCA9548A against SCPS207H: the register, STOP, RESET, and what the transistors carry. */
#include "bench.h"

extern const nh_model tca9548a;

static bench *powered(void) {
    bench *b = bench_new(&tca9548a, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_wire(b, PIN_RESET, NH_HIGH);
    for (int i = PIN_SD0; i <= PIN_SC7; i++)
        if (i != PIN_GND)
            bench_pull_up(b, i);
    bench_pull_up(b, PIN_SDA);
    bench_pull_up(b, PIN_SCL);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static int chosen(bench *b) {
    uint8_t got = 0;
    CHECK(bench_i2c_read(b, PORT_I2C, &got, 1) == 1);
    return got;
}

static bool closed(bench *b, int element) {
    return bench_tuned(b, element) == 1;
}

static void a_channel_opens_with_the_stop(void) {
    bench *b = powered();
    const uint8_t channel = 0x20;
    CHECK(chosen(b) == 0);
    bench_wire(b, PIN_SDA, NH_LOW);
    CHECK(bench_i2c_write(b, PORT_I2C, &channel, 1, false) == 1);
    CHECK(!closed(b, ELEM_SD5_CLOSED));
    CHECK(bench_i2c_write(b, PORT_I2C, &channel, 1, true) == 1);
    CHECK(closed(b, ELEM_SD5_CLOSED) && !closed(b, ELEM_SD4_CLOSED) && !closed(b, ELEM_SC5_CLOSED));
    CHECK(chosen(b) == 0x20);
    /* High on both sides: each at its own supply. */
    bench_wire(b, PIN_SDA, NH_Z);
    CHECK(!closed(b, ELEM_SD5_CLOSED));
    /* A chip on the branch pulls its side down. */
    bench_wire(b, PIN_SD5, NH_LOW);
    CHECK(closed(b, ELEM_SD5_CLOSED));
    bench_free(b);
}

static void reset(void) {
    bench *b = powered();
    const uint8_t all = 0xff;
    CHECK(bench_i2c_write(b, PORT_I2C, &all, 1, true) == 1);
    bench_wire(b, PIN_SCL, NH_LOW);
    CHECK(closed(b, ELEM_SC0_CLOSED) && closed(b, ELEM_SC7_CLOSED));
    bench_wire(b, PIN_RESET, NH_LOW);
    CHECK(!closed(b, ELEM_SC0_CLOSED) && !closed(b, ELEM_SC7_CLOSED));
    CHECK(bench_i2c_write(b, PORT_I2C, &all, 1, true) == -1);
    bench_wire(b, PIN_RESET, NH_HIGH);
    CHECK(chosen(b) == 0);
    bench_free(b);
}

int main(void) {
    a_channel_opens_with_the_stop();
    reset();
    return 0;
}
