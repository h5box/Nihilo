/* Microchip MCP3421, after DS22003B.
 *
 * A result is what the inputs are at the end of the conversion. Left out: noise, the filter and the high
 * speed mode of the bus. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

#define WAKING (300 * NH_US)
#define AT_REST 1e9
#define BETWEEN 2.25e6
#define COMMON 25e6
enum { READY = 0x80, IN_TURN = 0x10, DEFAULT = 0x90 };
enum { GENERAL_RESET = 6, GENERAL_CONVERT = 8 };

typedef struct chip {
    nh_time due; /* or NH_NEVER */
    int32_t result;
    uint8_t config; /* without the flag */
    bool fresh;     /* a result that nobody has read */
    bool written;   /* the byte of this transfer */
    uint8_t out[3], length, at;
    bool new_ones; /* these */
} chip;

static void load(nh_part *p, const chip *c) {
    bool on = c->due != NH_NEVER;
    /* 145 uA at 3 V and 155 uA at 5 V. */
    nh_load(p, PIN_VDD, on ? 145e-6 + 5e-6 * (nh_volts(p, PIN_VDD) - 3) : 0.1e-6);
    nh_tune(p, ELEM_BETWEEN_OHMS, on ? BETWEEN / (1 << (c->config & 3)) : AT_REST);
    nh_tune(p, ELEM_COMMON_P_OHMS, on ? COMMON : AT_REST);
    nh_tune(p, ELEM_COMMON_N_OHMS, on ? COMMON : AT_REST);
}

static void convert(nh_part *p, chip *c, nh_time from) {
    static const double rate[4] = {240, 60, 15, 3.75};
    c->due = from + (nh_time)(NH_S / (rate[c->config >> 2 & 3] * (1 + nh_stimulus(p, STIM_TEMPO))) + 0.5);
    load(p, c);
    nh_wake_at(p, c->due);
}

static void reset(nh_part *p, chip *c) {
    memset(c, 0, sizeof *c);
    c->config = DEFAULT & 0x7f;
    convert(p, c, nh_now(p) + WAKING);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (on)
        reset(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    double full = 1 << (11 + 2 * (c->config >> 2 & 3)); /* steps for 2.048 V */
    double v = nh_volts(p, PIN_VINP) - nh_volts(p, PIN_VINN) + nh_stimulus(p, STIM_OFFSET);
    v *= (1 << (c->config & 3)) * (1 + nh_stimulus(p, STIM_GAIN));
    c->result = (int32_t)fmax(-full, fmin(full - 1, floor(v / 2.048 * full + 0.5)));
    c->result = nh_converted_from(p, PIN_VINP, c->result, -(int32_t)full, (int32_t)full - 1);
    c->fresh = true;
    if (c->config & IN_TURN) {
        convert(p, c, nh_now(p));
    } else {
        c->due = NH_NEVER;
        load(p, c);
    }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port;
    c->written = false;
    if (read) {
        uint32_t r = (uint32_t)c->result;
        const uint8_t all[3] = {(uint8_t)(r >> 16), (uint8_t)(r >> 8), (uint8_t)r};
        c->length = (c->config >> 2 & 3) == 3 ? 3 : 2;
        memcpy(c->out, all + 3 - c->length, c->length);
        c->at = 0;
        c->new_ones = c->fresh;
        if (c->config & IN_TURN)
            c->fresh = false;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)p, (void)port;
    if (c->at < c->length)
        return c->out[c->at++];
    /* First about what has just been read, then about what comes next. */
    bool is_new = c->at == c->length ? c->new_ones : c->fresh;
    c->at = (uint8_t)(c->length + 1);
    return (uint8_t)(c->config | (is_new ? 0 : READY));
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (c->written)
        return true; /* only one counts */
    c->written = true;
    uint8_t config = byte & 0x7f;
    bool other = config != c->config;
    c->config = config;
    if (other || config & IN_TURN || byte & READY) {
        c->fresh = false;
        convert(p, c, nh_now(p));
    }
    return true;
}

static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (byte == GENERAL_RESET) {
        reset(p, c);
    } else if (byte == GENERAL_CONVERT) {
        c->config &= (uint8_t)~IN_TURN;
        c->fresh = false;
        convert(p, c, nh_now(p));
    }
    return true;
}

const nh_model mcp3421 = {
    .name = "mcp3421",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_general = i2c_general,
};
