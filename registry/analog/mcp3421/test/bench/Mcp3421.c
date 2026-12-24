/* MCP3421 against DS22003B: tables 4-1 to 4-3 and 5-1 to 5-3, the general calls, the times. */
#include "bench.h"

extern const nh_model mcp3421;

static bench *b;

static void put(uint8_t config) {
    CHECK(bench_i2c_write(b, PORT_I2C, &config, 1, true) == 1);
}
static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
static uint32_t get(int n) {
    uint8_t in[5];
    uint32_t all = 0;
    CHECK(bench_i2c_read(b, PORT_I2C, in, n) == n);
    for (int i = 0; i < n; i++)
        all = all << 8 | in[i];
    return all;
}
static void inputs(double plus, double minus) {
    bench_volts(b, PIN_VINP, plus);
    bench_volts(b, PIN_VINN, minus);
}

int main(void) {
    b = bench_new(&mcp3421, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    inputs(1.0004, 0);
    bench_power(b, true);
    /* 12 bits in turn by itself, the first one after 300 us and 1/240 s; the flag is high before. */
    later(4400 * NH_US);
    CHECK((get(3) & 0xff) == 0x90);
    later(100 * NH_US);
    CHECK(get(3) == 0x03e810); /* 1000 steps of 1 mV */
    CHECK((get(3) & 0xff) == 0x90);
    CHECK_NEAR(bench_load(b, PIN_VDD), 155e-6, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_BETWEEN_OHMS), 2.25e6, 1);
    /* 18 bits once: 266.7 ms, table 4-2, and at rest afterwards. */
    inputs(0, 2 * 15.625e-6);
    put(0x8c);
    later(266 * NH_MS);
    CHECK((get(4) & 0xff) == 0x8c);
    later(NH_MS);
    CHECK(get(4) == 0xfffffe0c);
    CHECK(get(4) == 0xfffffe0c); /* stays until the next command */
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.1e-6, 1e-12);
    /* The ends of the scale; a gain of 8. */
    inputs(2.5, 0);
    put(0x8c);
    later(267 * NH_MS);
    CHECK(get(4) == 0x01ffff0c);
    inputs(0, 2.5);
    put(0x88);
    later(67 * NH_MS);
    CHECK(get(3) == 0x800008);
    inputs(0.1, 0);
    put(0x87);
    CHECK_NEAR(bench_tuned(b, ELEM_BETWEEN_OHMS), 281250, 1);
    later(17 * NH_MS);
    CHECK(get(3) == 0x0c8007); /* 3200 steps of 250 uV */
    /* The same byte without the flag starts nothing. */
    inputs(0.05, 0);
    put(0x07);
    later(50 * NH_MS);
    CHECK(get(3) == 0x0c8007);
    /* The general calls: one conversion, and a reset. */
    CHECK(bench_i2c_general(b, PORT_I2C, 0x08));
    later(17 * NH_MS);
    CHECK(get(3) == 0x064007);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06));
    later(5 * NH_MS);
    CHECK(get(3) == 0x003210);
    bench_free(b);
    return 0;
}
