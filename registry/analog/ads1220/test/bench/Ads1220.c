/* ADS1220 against SBAS501B: tables 11 to 14, equation 16, the settings of the inputs and the currents. */
#include "bench.h"

extern const nh_model ads1220;

static bench *b;

static uint8_t swap(uint8_t out) {
    uint8_t in = 0;
    for (int i = 7; i >= 0; i--) {
        bench_wire(b, PIN_SCLK, NH_HIGH);
        bench_wire(b, PIN_DIN, out >> i & 1 ? NH_HIGH : NH_LOW);
        in = (uint8_t)(in << 1 | (bench_drives(b, PIN_DOUT) == NH_HIGH));
        bench_wire(b, PIN_SCLK, NH_LOW);
    }
    return in;
}
static int32_t data(void) {
    uint32_t raw = swap(0);
    raw = raw << 8 | swap(0);
    raw = raw << 8 | swap(0);
    return (int32_t)(raw << 8) / 256;
}
static void set(uint8_t r0, uint8_t r1, uint8_t r2, uint8_t r3) {
    swap(0x43);
    swap(r0);
    swap(r1);
    swap(r2);
    swap(r3);
}
static bool ready(void) {
    return bench_drives(b, PIN_DRDY) == NH_LOW;
}
static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
/* Microseconds until DRDY falls. */
static int wait(void) {
    int us = 0;
    while (!ready() && us < 300000) {
        later(NH_US);
        us++;
    }
    return us;
}
static int32_t value(uint8_t r0, uint8_t r1, uint8_t r2, uint8_t r3) {
    set(r0, r1, r2, r3);
    wait();
    return data();
}

int main(void) {
    b = bench_new(&ads1220, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_AVDD, 3.3);
    bench_volts(b, PIN_DVDD, 3.3);
    bench_volts(b, PIN_AIN0, 1.65);
    bench_volts(b, PIN_AIN1, 1.65);
    bench_volts(b, PIN_AIN2, 0.5);
    bench_volts(b, PIN_AIN3, 1.6);
    bench_volts(b, PIN_REFP0, 2.5);
    bench_volts(b, PIN_REFN0, 0);
    bench_wire(b, PIN_CLK, NH_LOW);
    bench_wire(b, PIN_SCLK, NH_LOW);
    bench_wire(b, PIN_DIN, NH_LOW);
    bench_wire(b, PIN_CS, NH_LOW);
    bench_power(b, true);
    /* By itself one conversion at 20 SPS: 50 us, 50 us and 204850 cycles of 4.096 MHz are 50.11 ms. */
    int us = wait();
    CHECK(us >= 50110 && us <= 50114);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 0.1e-6, 1e-9);
    CHECK(data() == 0 && !ready());
    /* What is read again without a new result is only ones. */
    CHECK(swap(0) == 0xff);
    /* Registers: written, read back from the second on. */
    set(0x01, 0xc0, 0x40, 0x02);
    swap(0x26);
    CHECK(swap(0) == 0xc0 && swap(0) == 0x40 && swap(0) == 0x02);
    /* 1000 SPS once: 4242 cycles and 50 us. */
    swap(0x08);
    us = wait();
    CHECK(us >= 1085 && us <= 1087);
    CHECK(bench_drives(b, PIN_DOUT) == NH_LOW); /* DRDYM */
    /* Table 13 with a gain of 1 and 2.5 V: 0.5 V against 1.6 V. */
    data();
    CHECK(value(0x51, 0xc0, 0x40, 0) == -3690988);
    /* Without the amplifier against ground, a gain of 4: 2 V by 2.5 V. */
    CHECK(value(0xa5, 0xc0, 0x40, 0) == 6710886);
    CHECK(bench_faults(b) == 0);
    /* Beyond the scale. */
    bench_volts(b, PIN_AIN2, 0.7);
    CHECK(value(0xa5, 0xc0, 0x40, 0) == 0x7fffff);
    /* The monitors: 2.5 V / 4 and 3.3 V / 4 by 2.048 V. */
    CHECK(value(0xc0, 0xc0, 0x40, 0) == 2560000);
    CHECK(value(0xd0, 0xc0, 0x40, 0) == 3379200);
    /* Table 12. */
    bench_ambient(b, -25);
    CHECK(value(0, 0xc2, 0, 0) == (int32_t)0xfff38000);
    /* 0.05 V with a gain of 32 is 1.6 V: with the inputs at 0.7 V one half of the amplifier would be below ground. */
    bench_volts(b, PIN_AIN3, 0.65);
    value(0x5a, 0xc0, 0x40, 0);
    CHECK(bench_faults(b) == 1);
    /* In turns at 1000 SPS: 4144 cycles from one to the next, and DRDY is high for 7.8 us before each. */
    set(0x01, 0xc4, 0, 0);
    swap(0x08);
    wait();
    later(1000 * NH_US);
    CHECK(ready());
    later(7 * NH_US);
    CHECK(!ready());
    us = wait();
    CHECK(us >= 4 && us <= 5);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 240e-6, 1e-9);
    /* 500 uA out of AIN1 and 10 uA burn-out from AIN0 to AIN1; the switch waits for START. */
    set(0x01, 0xc1, 0x0d, 0x40);
    CHECK_NEAR(bench_tuned(b, ELEM_INTO_AIN1_AMPS), 500e-6, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_INTO_AIN0_AMPS), 10e-6, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_OUT_AIN1_AMPS), 10e-6, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_PSW_CLOSED), 0, 0);
    swap(0x08);
    CHECK_NEAR(bench_tuned(b, ELEM_PSW_CLOSED), 1, 0);
    /* Power-down waits for the conversion. */
    swap(0x02);
    CHECK_NEAR(bench_tuned(b, ELEM_PSW_CLOSED), 1, 0);
    wait();
    CHECK_NEAR(bench_tuned(b, ELEM_PSW_CLOSED), 0, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_INTO_AIN1_AMPS), 0, 0);
    /* A command that was broken off is forgotten after 54.5 ms, and when CS goes high. */
    data();
    swap(0x43);
    later(56 * NH_MS);
    swap(0x20);
    CHECK(swap(0) == 0x01);
    swap(0x43);
    bench_wire(b, PIN_CS, NH_HIGH);
    CHECK(bench_drives(b, PIN_DOUT) == NH_Z);
    bench_wire(b, PIN_CS, NH_LOW);
    swap(0x20);
    CHECK(swap(0) == 0x01);
    /* A clock of 2 MHz, edge by edge: 4242 of its cycles, and no oscillator that has to start. */
    for (int i = 0; i < 4; i++) {
        bench_wire(b, PIN_CLK, NH_HIGH);
        later(250 * NH_NS);
        bench_wire(b, PIN_CLK, NH_LOW);
        later(250 * NH_NS);
    }
    set(0x01, 0xc0, 0, 0);
    swap(0x08);
    us = wait();
    CHECK_NEAR(us, 2121, 1);
    /* The timeout is the same for whole bytes: 14000 modulator cycles of 16, 109 ms with this clock. */
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_CS, NH_LOW);
    bench_spi(b, PORT_SPI, 0, 0);
    bench_word(b, PORT_SPI, 0x43, 8, NH_US);
    later(100 * NH_MS);
    bench_word(b, PORT_SPI, 0x11, 8, NH_US);
    bench_word(b, PORT_SPI, 0x43, 8, NH_US);
    later(130 * NH_MS);
    bench_word(b, PORT_SPI, 0x20, 8, NH_US);
    CHECK(bench_word(b, PORT_SPI, 0, 8, NH_US) == 0x11);
    bench_free(b);
    return 0;
}
