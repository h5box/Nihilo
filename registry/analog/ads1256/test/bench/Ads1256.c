/* ADS1256 against SBAS288K: tables 13 to 23, figures 18, 20, 30 to 37. */
#include "bench.h"

extern const nh_model ads1256;

static bench *b;

static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
static uint8_t swap(uint8_t out) {
    uint8_t in = 0;
    for (int i = 7; i >= 0; i--) {
        bench_wire(b, PIN_SCLK, NH_HIGH);
        bench_wire(b, PIN_DIN, out >> i & 1 ? NH_HIGH : NH_LOW);
        later(300 * NH_NS);
        in = (uint8_t)(in << 1 | (bench_drives(b, PIN_DOUT) == NH_HIGH));
        bench_wire(b, PIN_SCLK, NH_LOW);
        later(300 * NH_NS);
    }
    return in;
}
/* 4 cycles after the command before, 0.52 us. */
static void pause(void) {
    later(300 * NH_NS);
}
static void put(uint8_t at, uint8_t v) {
    pause();
    swap((uint8_t)(0x50 | at));
    swap(0);
    swap(v);
}
static uint8_t get(uint8_t at) {
    pause();
    swap((uint8_t)(0x10 | at));
    swap(0);
    later(7 * NH_US);
    uint8_t v = swap(0);
    CHECK(bench_drives(b, PIN_DOUT) == NH_Z);
    return v;
}
static uint32_t get24(uint8_t at) {
    return get(at) | (uint32_t)get((uint8_t)(at + 1)) << 8 | (uint32_t)get((uint8_t)(at + 2)) << 16;
}
static bool ready(void) {
    return bench_drives(b, PIN_DRDY) == NH_LOW;
}
/* Microseconds until DRDY goes low. */
static double wait(void) {
    nh_time from = bench_now(b);
    for (int i = 0; i < 3000000 && !ready(); i++)
        later(NH_US);
    CHECK(ready());
    return (double)(bench_now(b) - from) * 1e-6;
}
static uint32_t result(void) {
    pause();
    swap(0x01);
    later(7 * NH_US);
    uint32_t r = swap(0);
    r = r << 8 | swap(0);
    return r << 8 | swap(0);
}
static uint32_t fresh(void) {
    pause();
    swap(0xfc);
    later(4 * NH_US); /* 24 cycles */
    swap(0x00);
    wait();
    return result();
}
static void inputs(double plus, double minus) {
    bench_volts(b, PIN_AIN0, plus);
    bench_volts(b, PIN_AIN1, minus);
}

static uint8_t word(uint8_t v, nh_time bit) {
    return (uint8_t)bench_word(b, PORT_SPI, v, 8, bit);
}
static uint32_t three(nh_time bit) {
    uint32_t r = word(0, bit);
    r = r << 8 | word(0, bit);
    return r << 8 | word(0, bit);
}
static void selected(bool on) {
    if (!on)
        later(2 * NH_US);
    bench_wire(b, PIN_CS, on ? NH_LOW : NH_HIGH);
    if (on)
        bench_spi(b, PORT_SPI, 0, 0);
}
static void chip(void) {
    b = bench_new(&ads1256, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_AVDD, 5);
    bench_volts(b, PIN_DVDD, 3.3);
    bench_volts(b, PIN_VREFP, 2.5);
    bench_volts(b, PIN_VREFN, 0);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_SCLK, NH_LOW);
    inputs(1.25, 0);
    bench_power(b, true);
    wait();
    selected(true);
}
/* The same from a controller that sends whole bytes. Its first edge comes half a bit after the start of a byte, so
 * that at 1 MHz 0.5 us of the pause are already in the next one. */
static void words(void) {
    const nh_time bit = NH_US;
    chip();
    word(0x01, bit);
    later(6 * NH_US + 100 * NH_NS); /* 50.7 cycles */
    CHECK(three(bit) == 0x200000);
    word(0x13, bit);
    word(0x00, bit);
    later(7 * NH_US);
    CHECK(word(0x00, bit) == 0xf0);
    selected(false);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    /* Without a pause; and the bytes after the first come after their time. */
    chip();
    word(0x01, bit);
    CHECK(three(bit) != 0x200000);
    CHECK(bench_faults(b) == 1);
    later(NH_US);
    word(0x13, bit);
    word(0x00, bit);
    CHECK(word(0x00, bit) != 0xf0);
    bench_free(b);
    /* Half a microsecond too early is too early for one bit of it. */
    chip();
    word(0x01, bit);
    later(5 * NH_US + 500 * NH_NS);
    CHECK(three(bit) == 0xa00000);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
    /* 1.92 MHz are four cycles. */
    chip();
    word(0x00, 521 * NH_NS);
    CHECK(bench_faults(b) == 0);
    word(0x00, 400 * NH_NS);
    CHECK(bench_faults(b) == 1);
    /* 4 cycles after a register, 24 after SYNC. */
    later(NH_US);
    word(0x53, bit);
    word(0x00, bit);
    word(0xf0, bit);
    word(0xfc, 600 * NH_NS);
    CHECK(bench_faults(b) == 2);
    bench_free(b);
    chip();
    word(0xfc, bit);
    word(0x00, bit);
    CHECK(bench_faults(b) == 1);
    /* 8 cycles before CS goes up, 1.04 us after the end of the byte. */
    bench_wire(b, PIN_CS, NH_HIGH);
    CHECK(bench_faults(b) == 2);
    bench_free(b);
    for (int tenths = 9; tenths <= 11; tenths += 2) {
        chip();
        word(0x00, bit);
        later(tenths * 100 * NH_NS);
        bench_wire(b, PIN_CS, NH_HIGH);
        CHECK(bench_faults(b) == (tenths < 10));
        bench_free(b);
    }
}

int main(void) {
    double duty;
    b = bench_new(&ads1256, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_AVDD, 5);
    bench_volts(b, PIN_DVDD, 3.3);
    bench_volts(b, PIN_VREFP, 2.5);
    bench_volts(b, PIN_VREFN, 0);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_wire(b, PIN_CS, NH_LOW);
    bench_wire(b, PIN_SCLK, NH_LOW);
    inputs(1.25, 0);
    bench_power(b, true);
    /* The calibration by itself, table 21; then 30000 results a second. */
    CHECK_NEAR(wait(), 596, 2);
    CHECK(result() == 0x200000);
    CHECK(!ready());
    later(60 * NH_US);
    CHECK_NEAR(bench_hertz(b, PIN_D0, &duty), 7.68e6, 1);
    CHECK(get(1) == 0x01 && get(2) == 0x20 && get(3) == 0xf0 && (get(0) & 0x0e) == 0);
    CHECK(get24(5) == 0 && get24(8) == 0x44ac08);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 7e-3, 1e-9);
    /* The full scale is twice the reference. */
    inputs(5, 0);
    CHECK(fresh() == 0x7fffff);
    inputs(0, 5.05);
    CHECK(fresh() == 0x800000);
    inputs(2, 2 + 5 / 8388607.0);
    CHECK(fresh() == 0xffffff);
    /* Another rate without calibration is off by the factors of table 18; with it, right. */
    inputs(1.25, 0);
    put(2, 0x00);
    CHECK_NEAR(bench_hertz(b, PIN_D0, &duty), 0, 0);
    put(3, 0xa1);
    CHECK_NEAR(fresh(), 0x200000 * (0x44ac08 / (double)0x494008), 2);
    pause();
    swap(0xf0);
    CHECK(!ready());
    CHECK_NEAR(wait(), 3600, 5);
    CHECK(get24(8) == 0x494008);
    CHECK(result() == 0x200000);
    pause();
    swap(0xfc);
    later(3 * NH_MS);
    CHECK(!ready());
    swap(0x00);
    CHECK_NEAR(wait(), 1180, 2);
    later(990 * NH_US);
    CHECK(ready());
    later(9 * NH_US); /* 16 cycles before the next one */
    CHECK(!ready());
    later(3 * NH_US);
    CHECK(ready());
    /* Once from standby: 256 cycles more. */
    swap(0xfd);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 20e-6, 1e-9);
    later(5 * NH_MS);
    CHECK(!ready());
    swap(0xff);
    CHECK_NEAR(wait(), 1180 + 33.3, 2);
    /* A system with 0.1 V at zero and 4.1 V at its end. */
    inputs(0.1, 0);
    swap(0xf3);
    CHECK_NEAR(wait(), 2300, 3);
    inputs(4.6, 0);
    swap(0xf4);
    CHECK_NEAR(wait(), 2400, 3);
    CHECK(result() == 0x7fffff);
    inputs(2.35, 0);
    CHECK_NEAR(fresh(), 0x400000, 4);
    /* Pins; the lowest bit first; the sensor currents, with which the buffer is on. */
    put(4, 0x7a);
    CHECK(bench_drives(b, PIN_D3) == NH_HIGH && bench_drives(b, PIN_D2) == NH_Z);
    bench_wire(b, PIN_D2, NH_HIGH);
    CHECK(get(4) == 0x7c);
    put(0, 0x08);
    CHECK(get(3) == 0x85); /* a1 */
    put(0, 0x00);
    put(2, 0x18);
    CHECK_NEAR(bench_tuned(b, ELEM_INTO_AIN0_AMPS), 10e-6, 1e-12);
    CHECK_NEAR(bench_tuned(b, ELEM_OUT_AIN1_AMPS), 10e-6, 1e-12);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 13e-3, 1e-9);
    put(2, 0x00);
    /* In turns until it is told to end. */
    inputs(0.1, 0);
    fresh();
    wait();
    swap(0x03);
    later(7 * NH_US);
    CHECK((swap(0) | swap(0) | swap(0)) == 0);
    wait();
    swap(0);
    swap(0);
    swap(0);
    wait();
    swap(0x0f);
    swap(0);
    swap(0);
    CHECK(get(3) == 0xa1);
    CHECK(bench_faults(b) == 0);
    /* SYNC low for more than 20 results puts it to sleep; the crystal needs 30 ms. */
    bench_wire(b, PIN_SYNC, NH_LOW);
    later(21 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 2e-6, 1e-9);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    CHECK_NEAR(wait(), 30000 + 1180, 5);
    /* The pin resets all. */
    bench_wire(b, PIN_RESET, NH_LOW);
    later(10 * NH_US);
    bench_wire(b, PIN_RESET, NH_HIGH);
    CHECK_NEAR(wait(), 596, 2);
    CHECK(get(2) == 0x20);
    /* Another clock, edge by edge. */
    for (int i = 0; i < 4; i++) {
        bench_wire(b, PIN_XTAL1, NH_HIGH);
        later(125 * NH_NS);
        bench_wire(b, PIN_XTAL1, NH_LOW);
        later(125 * NH_NS);
    }
    CHECK_NEAR(bench_hertz(b, PIN_D0, &duty), 4e6, 1);
    bench_pwm(b, PIN_XTAL1, 0, 0);
    /* With the buffer 3 V are the end; an answer that is fetched at once is not there yet. */
    put(0, 0x02);
    inputs(4, 0);
    fresh();
    CHECK(bench_faults(b) == 1);
    inputs(1, 0);
    put(3, 0xa1);
    later(NH_US);
    swap(0x13);
    swap(0);
    CHECK(swap(0) != 0xa1);
    CHECK(bench_faults(b) == 2);
    CHECK(get(3) == 0xa1);
    /* A command after 0.3 us instead of 4 cycles, 0.52 us, and one after SYNC, which needs 24. */
    put(3, 0xa1);
    CHECK(bench_faults(b) == 2);
    swap(0xfc);
    CHECK(bench_faults(b) == 3);
    later(4 * NH_US);
    swap(0x00);
    /* 8 cycles before CS goes up, 1.04 us. */
    bench_wire(b, PIN_CS, NH_HIGH);
    CHECK(bench_faults(b) == 4);
    bench_free(b);
    words();
    return 0;
}
