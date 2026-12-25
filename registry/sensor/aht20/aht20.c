/* Aosong AHT20, after its manual of July 2024.
 *
 * Left out: noise; the larger errors at the ends of the ranges; how slowly it follows the
 * air; and the modes other than one measurement at a time, which the manual names and does
 * not explain. That a measurement may be done after 75 ms is an estimate: the manual gives
 * 80 ms to wait, and no typical time. */
#include "nh_model.h"

enum { BUSY = 0x80, CHECKED = 0x10, CALIBRATED = 0x08 };

#define ASLEEP_AMPS 0.2e-6
#define MEASURING_AMPS 570e-6

typedef struct chip {
    nh_time wake; /* it listens from then on */
    nh_time done; /* end of a measurement, or NH_NEVER */
    uint8_t answer[7];
    uint8_t in[3], came, sent;
    bool writing;
} chip;

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static uint8_t checksum(const uint8_t *b, int n) {
    unsigned crc = 0xff;
    for (int i = 0; i < 8 * n; i++) {
        if (i % 8 == 0)
            crc ^= b[i / 8];
        crc = crc & 0x80 ? (crc << 1 ^ 0x31) & 0xff : crc << 1;
    }
    return (uint8_t)crc;
}

static void update(nh_part *p, chip *c) {
    nh_load(p, PIN_VDD, c->done != NH_NEVER ? MEASURING_AMPS : ASLEEP_AMPS);
    nh_wake_at(p, c->done);
}

static uint32_t ticks(double part) {
    double v = part * 1048576 + 0.5;
    return v > 0 ? (v < 1048575 ? (uint32_t)v : 1048575) : 0;
}

static void finish(nh_part *p, chip *c) {
    double off = knob(p, STIM_DEVIATION, -3, 3);
    uint32_t rh = ticks(knob(p, STIM_HUMIDITY, 0, 1) + 0.02 * off);
    uint32_t t = ticks((knob(p, STIM_TEMPERATURE, -50, 150) + 0.3 * off + 50) / 200);
    uint8_t *a = c->answer;
    a[0] = CHECKED | CALIBRATED;
    a[1] = (uint8_t)(rh >> 12);
    a[2] = (uint8_t)(rh >> 4);
    a[3] = (uint8_t)(rh << 4 | t >> 16);
    a[4] = (uint8_t)(t >> 8);
    a[5] = (uint8_t)t;
    a[6] = checksum(a, 6);
    c->done = NH_NEVER;
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->wake = nh_now(p) + 5 * NH_MS;
    c->done = NH_NEVER;
    c->answer[0] = CHECKED | CALIBRATED;
    c->answer[6] = checksum(c->answer, 6);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    finish(p, state);
    update(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (nh_now(p) < c->wake) {
        nh_note(p, "it is spoken to less than 5 ms after its supply came");
        return false;
    }
    c->writing = !read;
    c->came = c->sent = 0;
    if (read) {
        /* While it measures these are the values from before. */
        c->answer[0] = (uint8_t)(CHECKED | CALIBRATED | (c->done != NH_NEVER ? BUSY : 0));
        c->answer[6] = checksum(c->answer, 6);
    }
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    static const uint8_t MEASURE[3] = {0xac, 0x33, 0x00};
    chip *c = state;
    (void)port;
    if (!c->writing || c->came >= 3)
        return false;
    if (byte != MEASURE[c->came]) {
        nh_note(p, "byte 0x%02x does not belong to 0xac 0x33 0x00, the only command of its manual", byte);
        c->writing = false;
        return false;
    }
    if (++c->came == 3 && c->done == NH_NEVER) {
        c->done = nh_now(p) + (nh_time)((75 + 5 * knob(p, STIM_SLOWNESS, 0, 1)) * NH_MS);
        update(p, c);
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)p, (void)port;
    return c->sent < 7 ? c->answer[c->sent++] : 0xff;
}

const nh_model aht20 = {
    .name = "aht20",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
