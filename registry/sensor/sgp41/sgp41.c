/* Sensirion SGP41 VOC + NOx gas sensor I2C model (Datasheet version 1.0, Dec 2021).
 *
 * Uses Table 1 slopes (-870 ticks/doubling ethanol for VOC, +1480 ticks/doubling NO2 for NOx).
 * Baseline anchors (30000 ticks at 0.5 ppm VOC, 15000 ticks at 0.05 ppm NOx) are estimates because
 * Sensirion specifies relative log-resistance response only. Humidity/temperature compensation words
 * are CRC-verified by model/sensirion and accepted without shifting the modelled raw output. */
#include "model/sensirion/sensirion.h"

#include <math.h>

enum {
    CMD_CONDITIONING = 0x2612,
    CMD_MEASURE_RAW = 0x2619,
    CMD_SELF_TEST = 0x280E,
    CMD_HEATER_OFF = 0x3615,
    CMD_GET_SERIAL = 0x3682,
};

#define IDLE_AMPS 34e-6
#define VOC_BASE_TICKS 30000.0
#define VOC_TICKS_PER_DOUBLING 870.0
#define NOX_BASE_TICKS 15000.0
#define NOX_TICKS_PER_DOUBLING 1480.0
#define SURGE_TIME (5 * NH_MS)

typedef struct {
    sensirion bus;
    nh_time busy;
    nh_time surge;
    uint16_t doing;
    bool heated;
    bool conditioning;
} sgp41_state;

static uint16_t clamp_u16(double v) {
    if (v <= 0.0)
        return 0u;
    if (v >= 65535.0)
        return 65535u;
    return (uint16_t)llround(v);
}

static void update_load(nh_part *p, sgp41_state *c) {
    double vdd = nh_volts(p, PIN_VDD);
    double amps = 0.0;
    if (c->conditioning)
        amps = 6.5e-3 - (vdd - 1.8) * (2.3e-3 / 1.5); /* 6.5 mA @ 1.8 V -> 4.2 mA @ 3.3 V */
    else if (c->heated || c->doing == CMD_SELF_TEST)
        amps = 4.3e-3 - (vdd - 1.8) * (1.3e-3 / 1.5); /* 4.3 mA @ 1.8 V -> 3.0 mA @ 3.3 V */
    if (amps < 0.0)
        amps = 0.0;
    nh_load(p, PIN_VDD, IDLE_AMPS);
    nh_load(p, PIN_VDDH, amps * (c->surge != NH_NEVER ? 1.2 : 1.0));
    nh_wake_at(p, c->busy < c->surge ? c->busy : c->surge);
}

static void take(nh_part *p, sgp41_state *c, double typ_ms, double max_ms) {
    double sl = sensirion_knob(p, STIM_SLOWNESS, 0.0, 1.0);
    c->busy = nh_now(p) + (nh_time)((typ_ms + sl * (max_ms - typ_ms)) * (double)NH_MS);
}

static void reset_chip(nh_part *p, sgp41_state *c) {
    sensirion_clear(&c->bus);
    c->heated = false;
    c->conditioning = false;
    c->doing = 0u;
    c->surge = NH_NEVER;
    take(p, c, 0.4, 0.6);
}

static int sensirion_words(nh_part *p, void *state, unsigned command) {
    (void)p;
    (void)state;
    if (command == CMD_CONDITIONING || command == CMD_MEASURE_RAW)
        return 2;
    if (command == CMD_SELF_TEST || command == CMD_HEATER_OFF || command == CMD_GET_SERIAL)
        return 0;
    return SENSIRION_NO;
}

static void sensirion_command(nh_part *p, void *state, unsigned command, const uint16_t *word, int words) {
    sgp41_state *c = state;
    (void)word;
    if ((command == CMD_CONDITIONING || command == CMD_MEASURE_RAW) && words != 2) {
        if (words >= 0)
            nh_note(p, "SGP41 command 0x%04x requires 2 compensation words with CRCs", command);
        return;
    }
    sensirion_clear(&c->bus);
    c->doing = (uint16_t)command;
    if (command == CMD_CONDITIONING) {
        if (!c->heated)
            c->surge = nh_now(p) + SURGE_TIME;
        c->heated = true;
        c->conditioning = true;
        take(p, c, 45.0, 50.0);
    } else if (command == CMD_MEASURE_RAW) {
        if (!c->heated)
            c->surge = nh_now(p) + SURGE_TIME;
        c->heated = true;
        c->conditioning = false;
        take(p, c, 45.0, 50.0);
    } else if (command == CMD_SELF_TEST) {
        take(p, c, 300.0, 320.0);
    } else {
        take(p, c, 0.1, 1.0);
        if (command == CMD_HEATER_OFF) {
            c->heated = false;
            c->conditioning = false;
        }
    }
    update_load(p, c);
}

static void finish(nh_part *p, sgp41_state *c) {
    double voc_ppm = sensirion_knob(p, STIM_VOC, 0.05, 1000.0);
    double nox_ppm = sensirion_knob(p, STIM_NOX, 0.005, 100.0);
    uint16_t sraw_voc = clamp_u16(VOC_BASE_TICKS - VOC_TICKS_PER_DOUBLING * log2(voc_ppm / 0.5));
    uint16_t sraw_nox = clamp_u16(NOX_BASE_TICKS + NOX_TICKS_PER_DOUBLING * log2(nox_ppm / 0.05));

    if (c->doing == CMD_CONDITIONING) {
        sensirion_put(&c->bus, sraw_voc);
    } else if (c->doing == CMD_MEASURE_RAW) {
        sensirion_put(&c->bus, sraw_voc);
        sensirion_put(&c->bus, sraw_nox);
    } else if (c->doing == CMD_SELF_TEST) {
        sensirion_put(&c->bus, 0x0000u); /* Table 15 p. 16: bits [1:0] = 00 -> VOC & NOx pass */
    } else if (c->doing == CMD_GET_SERIAL) {
        static const uint16_t SER[3] = {0x0000u, 0x0410u, 0x1234u};
        for (int i = 0; i < 3; i++)
            sensirion_put(&c->bus, SER[i]);
    }
    c->doing = 0u;
}

static void power(nh_part *p, void *state, bool on) {
    sgp41_state *c = state;
    if (!on)
        return;
    reset_chip(p, c);
    update_load(p, c);
}

static void wake(nh_part *p, void *state) {
    sgp41_state *c = state;
    nh_time now = nh_now(p);
    if (c->surge <= now)
        c->surge = NH_NEVER;
    if (c->busy <= now) {
        c->busy = NH_NEVER;
        finish(p, c);
    }
    update_load(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    sgp41_state *c = state;
    (void)port;
    return c->busy == NH_NEVER && sensirion_start(p, state, &c->bus, read);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return sensirion_write(p, state, &((sgp41_state *)state)->bus, byte);
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)p;
    (void)port;
    return sensirion_next(&((sgp41_state *)state)->bus);
}

static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    sensirion_stop(p, state, &((sgp41_state *)state)->bus);
}

static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    sgp41_state *c = state;
    (void)port;
    if (byte != 0x06u || c->busy != NH_NEVER)
        return false;
    reset_chip(p, c);
    update_load(p, c);
    return true;
}

const nh_model sgp41_model = {
    .name = "sgp41_model",
    .state_size = sizeof(sgp41_state),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
