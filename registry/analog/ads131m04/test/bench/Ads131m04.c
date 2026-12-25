/* ADS131M04 against SBAS890D: tables 8-1, 8-3, 8-6, 8-8, 8-10, 8-11 and pages 28 to 44. */
#include "bench.h"

extern const nh_model ads131m04;

static bench *b;
static uint32_t got[32];

static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
/* Words of `width` bytes; the values are in their upper 16 bits. */
static void frame(int width, int words, const uint16_t *out) {
    bench_wire(b, PIN_CS, NH_LOW);
    later(20 * NH_NS);
    for (int i = 0; i < words; i++) {
        uint32_t v = out ? (uint32_t)out[i] << (8 * width - 16) : 0, in = 0;
        for (int k = 8 * width - 1; k >= 0; k--) {
            bench_wire(b, PIN_SCLK, NH_HIGH);
            bench_wire(b, PIN_DIN, v >> k & 1 ? NH_HIGH : NH_LOW);
            later(50 * NH_NS);
            in = in << 1 | (bench_drives(b, PIN_DOUT) == NH_HIGH);
            bench_wire(b, PIN_SCLK, NH_LOW);
            later(50 * NH_NS);
        }
        got[i] = in;
    }
    bench_wire(b, PIN_CS, NH_HIGH);
    later(NH_US);
}
/* A command, and what the next frame begins with. */
static uint16_t say(uint16_t command) {
    const uint16_t out[6] = {command};
    frame(3, 6, out);
    frame(3, 6, 0);
    CHECK((got[0] & 0xff) == 0);
    return (uint16_t)(got[0] >> 8);
}
static uint16_t put(int at, uint16_t v) {
    const uint16_t out[6] = {(uint16_t)(0x6000 | at << 7), v};
    frame(3, 6, out);
    frame(3, 6, 0);
    return (uint16_t)(got[0] >> 8);
}
static uint16_t get(int at) {
    return say((uint16_t)(0xa000 | at << 7));
}
static bool ready(void) {
    return bench_drives(b, PIN_DRDY) == NH_LOW;
}
static double wait(void) {
    nh_time from = bench_now(b);
    for (int i = 0; i < 1000000 && !ready(); i++)
        later(100 * NH_NS);
    CHECK(ready());
    return (double)(bench_now(b) - from) * 1e-6;
}
static void inputs(int channel, double plus, double minus) {
    static const int at[4][2] = {
        {PIN_AIN0P, PIN_AIN0N}, {PIN_AIN1P, PIN_AIN1N}, {PIN_AIN2P, PIN_AIN2N}, {PIN_AIN3P, PIN_AIN3N}};
    bench_volts(b, at[channel][0], plus);
    bench_volts(b, at[channel][1], minus);
}
/* Bit by bit after the polynomial, over words of 24 bits. */
static uint16_t sum(const uint32_t *w, int n, uint16_t with) {
    uint16_t s = 0xffff;
    for (int i = 0; i < n; i++)
        for (int k = 23; k >= 0; k--)
            s = (uint16_t)(s << 1 ^ ((s >> 15 ^ (w[i] >> k & 1)) ? with : 0));
    return s;
}
static void settle(int results) {
    for (int i = 0; i < results; i++) {
        wait();
        frame(3, 6, 0);
    }
}

/* A frame of whole bytes that is broken off: 32768 cycles later, 4 ms, the next byte begins a new one. CS low for
 * longer before the first byte takes nothing from a frame. */
static void words(void) {
    for (int broken = 0; broken < 2; broken++) {
        bench_wire(b, PIN_CS, NH_LOW);
        bench_spi(b, PORT_SPI, 0, 0);
        later(20 * NH_MS);
        for (int i = 0; broken && i < 5; i++)
            bench_word(b, PORT_SPI, 0, 8, 100 * NH_NS);
        later(broken * 20 * NH_MS);
        /* Reads register 3. */
        const uint8_t out[3] = {0xa1, 0x80, 0};
        for (int i = 0; i < 18; i++)
            bench_word(b, PORT_SPI, i < 3 ? out[i] : 0, 8, 100 * NH_NS);
        uint32_t v = bench_word(b, PORT_SPI, 0, 8, 100 * NH_NS) << 8;
        v |= bench_word(b, PORT_SPI, 0, 8, 100 * NH_NS);
        CHECK(v == 0x0f0c);
        bench_wire(b, PIN_CS, NH_HIGH);
        later(NH_US);
    }
    int before = bench_faults(b);
    bench_volts(b, PIN_DVDD, 1.8);
    bench_wire(b, PIN_CS, NH_LOW);
    bench_word(b, PORT_SPI, 0, 8, 64 * NH_NS);
    CHECK(bench_faults(b) == before);
    bench_word(b, PORT_SPI, 0, 8, 50 * NH_NS);
    CHECK(bench_faults(b) == before + 1);
}

int main(void) {
    b = bench_new(&ads131m04, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_AVDD, 3);
    bench_volts(b, PIN_DVDD, 3);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_SCLK, NH_LOW);
    inputs(0, 1.2, 0);
    inputs(1, 0, 1.25);
    inputs(2, 0.6, 0);
    inputs(3, -1.2 / 8388608, 0);
    bench_power(b, true);
    bench_pwm(b, PIN_CLKIN, 8.192e6, 0.5);
    /* DRDY rises after 250 us; the first result comes 323 us later, and is right. */
    CHECK(ready());
    later(249 * NH_US);
    CHECK(ready());
    later(2 * NH_US);
    CHECK(!ready());
    CHECK_NEAR(wait(), 323.2 - 1, 0.3);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 3.5e-3, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_IN0_OHMS), 330e3, 1);
    frame(3, 6, 0);
    CHECK(got[0] == 0x050f00);
    CHECK(got[1] == 0x7fffff && got[2] == 0x800000 && got[3] == 0x400000 && got[4] == 0xffffff);
    CHECK(got[5] == (uint32_t)sum(got, 5, 0x1021) << 8);
    CHECK(!ready());
    /* 4000 results a second; DRDY goes up for 4 cycles before the next. */
    wait();
    CHECK_NEAR(wait(), 0, 0.1);
    later(249 * NH_US);
    CHECK(ready());
    later(700 * NH_NS);
    CHECK(!ready());
    later(NH_US);
    CHECK(ready());
    /* Two are kept. */
    frame(3, 6, 0);
    CHECK(ready());
    frame(3, 6, 0);
    CHECK(!ready() && (got[0] >> 8 & 15) == 15);
    frame(3, 6, 0);
    CHECK((got[0] >> 8 & 15) == 0);
    /* Registers. */
    CHECK(get(0) >> 8 == 0x24 && get(2) == 0x0510 && get(3) == 0x0f0e && get(6) == 0x0600 && get(12) == 0x8000);
    CHECK(put(2, 0x0110) == 0x4100);
    CHECK((say(0) & 0xfff0) == 0x0100);
    CHECK(put(0, 0x1234) >> 13 == 2 && get(0) >> 8 == 0x24);
    const uint16_t several[6] = {0x6000 | 9 << 7 | 2, 0x0002, 0x0100, 0x0000};
    frame(3, 6, several);
    frame(3, 6, 0);
    CHECK(got[0] >> 8 == (0x4000 | 9 << 7 | 2));
    const uint16_t read[6] = {0xa000 | 9 << 7 | 3};
    frame(3, 6, read);
    frame(3, 6, 0);
    CHECK(got[0] >> 8 == (0xe000 | 9 << 7 | 3) && got[1] == 0x000200 && got[2] == 0x010000 && got[4] == 0x800000);
    CHECK(got[5] == (uint32_t)sum(got, 5, 0x1021) << 8);
    /* The test voltage less the offset; then a gain of 1.5 for it. */
    settle(5);
    CHECK_NEAR(got[1], 8388608 * 2 / 15.0 - 0x010000, 1);
    put(12, 0xc000);
    settle(5);
    CHECK_NEAR(got[1], (8388608 * 2 / 15.0 - 0x010000) * 1.5, 2);
    put(9, 1);
    settle(5);
    CHECK_NEAR((int32_t)(got[1] << 8) / 256, -0x010000 * 1.5, 2);
    /* Gains; the inputs of the high ones take 1 uA per volt. */
    inputs(2, 0.0375, 0);
    put(4, 0x0400);
    settle(5);
    CHECK(got[3] == 0x400000);
    CHECK_NEAR(bench_tuned(b, ELEM_IN2_OHMS), 1e6, 1);
    /* A step goes through the sinc3 filter in three periods: 1/6, 5/6, 1. */
    inputs(2, 0, 0);
    settle(5);
    CHECK(got[3] == 0);
    inputs(2, 0.0375, 0);
    settle(1);
    CHECK_NEAR(got[3], 0x400000 / 6.0, 1);
    settle(1);
    CHECK_NEAR(got[3], 0x400000 * 5 / 6.0, 1);
    settle(1);
    CHECK(got[3] == 0x400000);
    /* The other sum, over words of 32 bits with the sign, and of 16. */
    inputs(1, 0, 0.6);
    settle(3);
    put(2, 0x0b10);
    frame(4, 6, 0);
    CHECK(got[2] == 0xffc00000 && got[3] == 0x00400000);
    const uint16_t shorter[6] = {0x6100, 0x0010};
    frame(4, 6, shorter);
    frame(2, 6, 0);
    CHECK(got[0] == 0x4100 && got[2] == 0xc000 && got[3] == 0x4000);
    const uint16_t normal[6] = {0x6100, 0x1110};
    frame(2, 6, normal);
    /* A sum for what comes in: a wrong one stops all but WREG, and is told once. */
    const uint32_t word = 0xa18000;
    uint16_t with[6] = {0xa180, sum(&word, 1, 0x1021)};
    frame(3, 6, with);
    with[1] ^= 1;
    frame(3, 6, with);
    CHECK(got[0] == 0x0f0e00);
    const uint32_t none = 0;
    const uint16_t nothing[6] = {0, sum(&none, 1, 0x1021)};
    frame(3, 6, nothing);
    CHECK((got[0] >> 8 & 0xfff0) == 0x1100);
    frame(3, 6, nothing);
    CHECK((got[0] >> 8 & 0xfff0) == 0x0100);
    const uint32_t off[2] = {0x610000, 0x011000};
    const uint16_t without[6] = {0x6100, 0x0110, sum(off, 2, 0x1021)};
    frame(3, 6, without);
    /* Locked. */
    CHECK(say(0x0555) == 0x0555);
    CHECK((say(0) & 0xfff0) == 0x8100);
    put(4, 0x1111);
    CHECK(get(4) == 0x0400);
    CHECK(say(0x0655) == 0x0655 && (say(0) & 0x8000) == 0);
    /* The registers have a sum of their own. */
    put(2, 0x2110);
    CHECK((say(0) & 0x2000) == 0);
    put(4, 0x0401);
    say(0);
    uint16_t before = get(0x3e);
    put(4, 0x0400);
    CHECK(before != get(0x3e));
    put(2, 0x0110);
    /* Standby, and out of it: 8 cycles of the modulator until the filter fills. */
    say(0x0022);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 0.3e-6, 1e-12);
    later(NH_MS);
    CHECK(!ready());
    const uint16_t up[6] = {0x0033};
    frame(3, 6, up);
    CHECK_NEAR(wait(), 2 * (8 + 1024) / 8.192 - 1, 0.3);
    /* Other rates: table 8-3. */
    const uint16_t rate[6] = {0x6180, 0x0f16};
    frame(3, 6, rate);
    CHECK_NEAR(wait(), 8792 / 8.192 - 1, 0.3);
    const uint16_t turbo[6] = {0x6180, 0x0f22};
    frame(3, 6, turbo);
    CHECK_NEAR(wait(), 728 / 8.192 - 1, 0.3);
    /* A pulse at SYNC begins anew, a long one resets. */
    later(5 * NH_US);
    bench_wire(b, PIN_SYNC, NH_LOW);
    later(NH_US);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    CHECK(!ready());
    CHECK_NEAR(wait(), 728 / 8.192, 0.3);
    CHECK((get(1) & 0x4000) != 0);
    bench_wire(b, PIN_SYNC, NH_LOW);
    later(251 * NH_US);
    bench_wire(b, PIN_SYNC, NH_HIGH);
    later(5 * NH_US);
    CHECK(get(3) == 0x0f0e);
    CHECK(say(0x0011) == 0xff24);
    const uint16_t cut[2] = {0x0011};
    frame(3, 2, cut);
    frame(3, 6, 0);
    CHECK(got[0] == 0x001100);
    CHECK(bench_faults(b) == 0);
    /* The clock edge by edge. */
    bench_pwm(b, PIN_CLKIN, 0, 0);
    for (int i = 0; i < 8192 * 3; i++) {
        bench_wire(b, PIN_CLKIN, NH_HIGH);
        later(80 * NH_NS);
        bench_wire(b, PIN_CLKIN, NH_LOW);
        later(80 * NH_NS);
    }
    CHECK_NEAR(bench_tuned(b, ELEM_IN0_OHMS), 330e3 * 4.096 / 3.125, 1);
    CHECK(ready());
    /* An input above the supply less 1.8 V at a high gain; a clock that the slowest mode does not take. */
    put(4, 0x0400);
    inputs(2, 1.5, 1.5);
    settle(1);
    CHECK(bench_faults(b) == 1);
    put(3, 0x0f0c);
    CHECK(bench_faults(b) == 2);
    words();
    bench_free(b);
    return 0;
}
