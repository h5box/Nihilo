/* The DS18B20 and its driver against datasheet 19-7487, Rev 6. */
#include "bench.h"
#include "ds18b20_drv.h"

#include <string.h>

extern const nh_model ds18b20;

/* Up to four sensors on one wire, and a master whose clock may be wrong. */
static struct {
    bench *part[4];
    int parts;
    bool low, stuck;
    double fast;           /* by which part its clock is too fast */
    double hurry;          /* seconds by which hal_sleep_ms() is too short */
    double slow_us;        /* what each access to the pin takes */
    long pauses, pause_at; /* number of the hal_delay_us() that an interrupt makes 30 us longer */
    double micros;
} W;

static bool level(void) {
    bool low = W.low || W.stuck;
    for (int i = 0; i < W.parts; i++)
        low |= bench_drives(W.part[i], PIN_DQ) == NH_LOW;
    return !low;
}
static void settle(void) {
    for (int i = 0; i < W.parts; i++)
        bench_wire(W.part[i], PIN_DQ, level() ? NH_Z : NH_LOW);
}
static void pass_us(double us, double step) {
    W.micros += us;
    for (; us > 0; us -= step) {
        double now = us < step ? us : step;
        for (int i = 0; i < W.parts; i++)
            bench_run(W.part[i], bench_now(W.part[i]) + (nh_time)(now * NH_US));
        settle();
    }
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    (void)pin;
    CHECK(mode == HAL_OUT_OPEN_DRAIN);
}
void hal_pin_write(hal_pin pin, bool high) {
    (void)pin;
    W.low = !high;
    settle();
    pass_us(W.slow_us, 1);
}
bool hal_pin_read(hal_pin pin) {
    (void)pin;
    bool seen = level();
    pass_us(W.slow_us, 1);
    return seen;
}
/* Dear on a processor that cannot divide. */
uint32_t hal_micros(void) {
    pass_us(13, 1);
    return (uint32_t)(W.micros * (1 + W.fast));
}
uint32_t hal_millis(void) {
    pass_us(W.slow_us + 0.5, 1);
    return (uint32_t)(W.micros * (1 + W.fast) / 1000);
}
void hal_delay_us(uint32_t us) {
    pass_us(us * (1 - W.fast) + (W.pauses++ == W.pause_at ? 30 : 0), 1);
}
void hal_sleep_ms(uint32_t ms) {
    pass_us(ms * 1e3 * (1 - W.fast) - W.hurry * 1e6, 50);
}

static bench *add(double celsius, double serial, double slowness) {
    bench *b = bench_new(&ds18b20, 3);
    bench_volts(b, PIN_VDD, 3.3);
    bench_pull_up(b, PIN_DQ);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, slowness);
    bench_stimulus(b, STIM_SERIAL, serial);
    bench_power(b, true);
    W.part[W.parts++] = b;
    return b;
}
static void fresh(void) {
    for (int i = 0; i < W.parts; i++)
        bench_free(W.part[i]);
    memset(&W, 0, sizeof W);
    W.slow_us = 0.5;
    W.pause_at = -1;
}

/* A master of its own, with the times of figure 2. */
static bool m_reset(void) {
    W.low = true, settle(), pass_us(480, 1);
    W.low = false, settle(), pass_us(67, 1);
    bool there = !level();
    pass_us(420, 1);
    return there;
}
static bool m_bit(bool one) {
    W.low = true, settle(), pass_us(one ? 1 : 60, 1);
    W.low = false, settle(), pass_us(one ? 13 : 0, 1);
    bool seen = level();
    pass_us(one ? 48 : 2, 1);
    return seen;
}
static void m_put(unsigned byte) {
    for (int i = 0; i < 8; i++)
        m_bit(byte >> i & 1);
}
static unsigned m_get(void) {
    unsigned byte = 0;
    for (int i = 0; i < 8; i++)
        byte |= (unsigned)m_bit(true) << i;
    return byte;
}
static void m_say(unsigned command) {
    CHECK(m_reset());
    m_put(0xcc);
    m_put(command);
}
static unsigned m_raw(void) {
    m_say(0xbe);
    unsigned low = m_get();
    return m_get() << 8 | low;
}

/* Table 1 of the sheet, figure 9, and the times of a conversion. */
static void measures_as_the_sheet_says(void) {
    static const struct {
        double celsius;
        unsigned raw;
    } ROWS[] = {{125, 0x07d0},  {25.0625, 0x0191}, {10.125, 0x00a2},   {0.5, 0x0008}, {0, 0},
                {-0.5, 0xfff8}, {-10.125, 0xff5e}, {-25.0625, 0xfe6f}, {-55, 0xfc90}};
    for (int slow = 0; slow < 2; slow++) {
        fresh();
        bench *b = add(20, 1, slow);
        CHECK(m_raw() == 0x0550);
        CHECK_NEAR(bench_load(b, PIN_VDD), 750e-9, 1e-12);
        for (int i = 0; i < 9; i++) {
            bench_stimulus(b, STIM_TEMPERATURE, ROWS[i].celsius);
            m_say(0x44);
            CHECK(!m_bit(true) && bench_load(b, PIN_VDD) > 0.9e-3);
            pass_us(slow ? 748e3 : 560e3, 50);
            CHECK(!m_bit(true));
            pass_us(slow ? 3e3 : 5e3, 50);
            CHECK(m_bit(true));
            CHECK(m_raw() == ROWS[i].raw);
        }
        /* 9 bits: 0.5 C, and an eighth of the time. Alarm at 30 and 10 C. */
        m_say(0x4e), m_put(30), m_put(10), m_put(0x1f);
        bench_stimulus(b, STIM_TEMPERATURE, 25.4);
        m_say(0x44);
        pass_us(94e3, 50);
        CHECK(m_bit(true) && m_raw() == 0x0190);
        CHECK(m_reset());
        m_put(0xec);
        CHECK(m_bit(true) && m_bit(true)); /* no alarm: nobody answers */
        bench_stimulus(b, STIM_TEMPERATURE, 30);
        m_say(0x44);
        pass_us(94e3, 50);
        CHECK(m_reset());
        m_put(0xec);
        CHECK(!m_bit(true) && m_bit(true)); /* the family code 28 begins with a 0 */
        /* What is not stored is gone with a recall. */
        m_say(0xb8);
        m_say(0xbe);
        (void)m_get(), (void)m_get();
        CHECK(m_get() == 75 && m_get() == 70 && m_get() == 0x7f);
        m_say(0xb4);
        CHECK(m_bit(true)); /* it has a supply */
        CHECK(!*bench_log(b));
    }
}

/* The example of application note 27: 02 1C B8 01 00 00 00 has the checksum A2. */
static void checks_like_the_note(void) {
    fresh();
    add(20, 0x123456, 0);
    CHECK(m_reset());
    m_put(0x33);
    unsigned crc = 0;
    for (int i = 0; i < 8; i++) {
        unsigned byte = m_get();
        CHECK(i != 0 || byte == 0x28);
        CHECK(i != 1 || byte == 0x56);
        for (int bit = 0; bit < 8; bit++, byte >>= 1)
            crc = (crc ^ byte) & 1 ? crc >> 1 ^ 0x8c : crc >> 1;
    }
    CHECK(crc == 0);
    static const uint8_t NOTE[] = {0x02, 0x1c, 0xb8, 0x01, 0, 0, 0, 0xa2};
    for (int i = 0; i < 64; i++)
        crc = (crc ^ NOTE[i / 8] >> i % 8) & 1 ? crc >> 1 ^ 0x8c : crc >> 1;
    CHECK(crc == 0);
}

static void reads(void) {
    static const double ROWS[] = {-55, -10.13, -0.06, 0, 23.4375, 85, 125};
    for (int how = 0; how < 8; how++)
        for (int i = 0; i < 7; i++) {
            int16_t c = 0;
            fresh();
            bench *b = add(ROWS[i], 7, how & 1);
            W.fast = how & 2 ? 0.05 : -0.05;
            W.hurry = how & 4 ? 0.99e-3 : 0;
            W.slow_us = how & 4 ? 1 : 0.1;
            CHECK(ds18b20_read(0, NULL, &c) == HAL_OK);
            CHECK_NEAR(c, ROWS[i] * 100, 3.7); /* half a step, and half of 0.01 C */
            CHECK(!*bench_log(b));
        }
}

static void tells_many_apart(void) {
    static const double SERIAL[4] = {5, 1, 0x20000001, 0x1fffffff};
    uint8_t roms[4][8];
    fresh();
    for (int i = 0; i < 4; i++)
        add(20 + i, SERIAL[i], i / 3.0);
    CHECK(ds18b20_find(0, roms, 4) == 4);
    unsigned seen = 0;
    for (int i = 0; i < 4; i++) {
        int16_t c;
        double serial = roms[i][1] + 256.0 * roms[i][2] + 65536.0 * roms[i][3] + 16777216.0 * roms[i][4];
        CHECK(ds18b20_read(0, roms[i], &c) == HAL_OK);
        int who = (c - 2000) / 100;
        CHECK(who >= 0 && who < 4 && c == 2000 + 100 * who && serial == SERIAL[who]);
        seen |= 1u << who;
    }
    CHECK(seen == 15);
    uint8_t few[1][8];
    CHECK(ds18b20_find(0, few, 1) == 4 && !memcmp(few, roms, 8));
}

static void bears_what_goes_wrong(void) {
    int16_t c = 7;
    uint8_t roms[1][8];
    fresh();
    CHECK(ds18b20_read(0, NULL, &c) == HAL_ENACK && ds18b20_find(0, roms, 1) == HAL_ENACK);
    W.stuck = true;
    CHECK(ds18b20_read(0, NULL, &c) == HAL_EBUS && c == 7);
    /* One interrupt of 30 us at any place: the right value or an error, never a wrong one. */
    int errors = 0;
    for (long at = 0; at < 560; at++) {
        fresh();
        add(-12.5, 7, at % 2);
        W.pause_at = at;
        c = 7;
        int e = ds18b20_read(0, NULL, &c);
        errors += e != 0;
        CHECK(e ? c == 7 : c == -1250);
    }
    CHECK(errors < 20);
    /* Its supply fails while it measures. */
    fresh();
    bench *b = add(40, 7, 1);
    W.pause_at = -1;
    CHECK(ds18b20_read(0, NULL, &c) == HAL_OK && c == 4000);
    bench_power(b, false);
    bench_power(b, true);
    CHECK(m_raw() == 0x0550);
}

int main(void) {
    measures_as_the_sheet_says();
    checks_like_the_note();
    reads();
    tells_many_apart();
    bears_what_goes_wrong();
    fresh();
    return 0;
}
