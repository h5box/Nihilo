/* TI DRV2605L haptic driver after datasheet SLOS854D (Rev. D, March 2018).
 *
 * Models the I2C register map (0x00..0x22, address 0x5A), EN hardware shutdown (retaining registers,
 * 1.83 V REG LDO with short-circuit protection), Real-Time Playback (MODE=5), Internal and External
 * Edge/Level Trigger ROM waveform sequencer (MODE=0..2), Diagnostics (MODE=6, checking open load and
 * < 4 ohm overcurrent threshold), Auto-Calibration (MODE=7), and live VBAT monitoring (0x21).
 *
 * Not modelled: PWM/analog/audio-to-vibe continuous modulation on IN_TRIG, Immersion TS2200 ROM
 * envelope shapes (each non-zero ROM effect plays a representative 20 ms pulse at rated voltage),
 * closed-loop LRA back-EMF resonance tracking, and OTP programming (MODE/OTP_PROGRAM faults). */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_LAST 0x22
#define REGMAP_WRAP 0x00
#include "model/regmap/regmap.h"

#include <math.h>

enum {
    REG_STATUS = 0x00,
    REG_MODE = 0x01,
    REG_RTP = 0x02,
    REG_LIB = 0x03,
    REG_SEQ1 = 0x04,
    REG_SEQ8 = 0x0b,
    REG_GO = 0x0c,
    REG_RATED = 0x16,
    REG_CLAMP = 0x17,
    REG_CAL_COMP = 0x18,
    REG_CAL_BEMF = 0x19,
    REG_FEEDBACK = 0x1a,
    REG_CTRL2 = 0x1c,
    REG_CTRL3 = 0x1d,
    REG_CTRL4 = 0x1e,
    REG_VBAT = 0x21,
};

enum {
    STAT_OC = 1u << 0,
    STAT_OVERTEMP = 1u << 1,
    STAT_DIAG_FAIL = 1u << 3,
    MODE_RESET = 1u << 7,
    MODE_STANDBY = 1u << 6,
    LIB_HIZ = 1u << 4,
    CTRL2_BIDIR = 1u << 7,
    CTRL3_ERM_OL = 1u << 5,
    CTRL3_RTP_UNSIGNED = 1u << 3,
};

/* Section 6.5 (p. 7) typical electrical values. */
#define VREG_VOLTS 1.83
#define SD_AMPS 4e-6
#define STANDBY_AMPS 4.1e-6
#define QUIESCENT_AMPS 0.5e-3
#define ACTIVE_BASE_AMPS 2.3e-3
#define SD_OHMS 15e3
#define DRIVE_OHMS 1.5 /* estimate per half-bridge leg (3 ohm total) */
#define OC_OHMS 4.0    /* p. 7: ZL(th) = 4 ohm typ */
#define OPEN_OHMS 2000.0
#define SETTLE_TIME (50 * NH_US)
#define EFFECT_TIME (20 * NH_MS)
#define DIAG_TIME (5 * NH_MS)
#define AUTOCAL_TIME (15 * NH_MS)

typedef struct chip {
    regmap map;
    bool enabled;
    bool driving;
    bool faulted_oc;
    double target_diff;
    uint8_t seq_idx;
    bool seq_waiting;
    nh_time step_at;
    nh_time check_at;
} chip;

static nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}

static void set_status_bit(nh_part *p, chip *c, uint8_t bit, bool on) {
    uint8_t s = (uint8_t)regmap_get(p, &c->map, REG_STATUS);
    s = on ? (uint8_t)(s | bit) : (uint8_t)(s & ~bit);
    regmap_set(p, &c->map, REG_STATUS, (s & 0x1fu) | 0xe0u);
}

static void park_outputs(nh_part *p, chip *c) {
    c->driving = false;
    c->target_diff = 0.0;
    nh_tune(p, ELEM_OUTP_VOLTS, 0.0);
    nh_tune(p, ELEM_OUTN_VOLTS, 0.0);
    nh_tune(p, ELEM_OUTP_OHMS, SD_OHMS);
    nh_tune(p, ELEM_OUTN_OHMS, SD_OHMS);
}

static void drive_diff(nh_part *p, chip *c, double diff) {
    double vdd = nh_volts(p, PIN_VDD);
    double max_v = fmax(vdd - 0.1, 0.0);
    if (diff > max_v)
        diff = max_v;
    if (diff < -max_v)
        diff = -max_v;
    double mid = 0.5 * vdd;
    c->driving = true;
    c->target_diff = diff;
    nh_tune(p, ELEM_OUTP_OHMS, DRIVE_OHMS);
    nh_tune(p, ELEM_OUTN_OHMS, DRIVE_OHMS);
    nh_tune(p, ELEM_OUTP_VOLTS, mid + 0.5 * diff);
    nh_tune(p, ELEM_OUTN_VOLTS, mid - 0.5 * diff);
    /* Table 30 (p. 54): VBAT updated while actively sending a waveform. */
    unsigned vbat = (unsigned)lround(fmin(fmax(vdd * 255.0 / 5.6, 0.0), 255.0));
    regmap_set(p, &c->map, REG_VBAT, vbat);
    c->check_at = nh_now(p) + SETTLE_TIME;
}

static double full_scale_volts(nh_part *p, const chip *c) {
    uint8_t ctrl3 = (uint8_t)regmap_get(p, &c->map, REG_CTRL3);
    double clamp = 21.59e-3 * (double)regmap_get(p, &c->map, REG_CLAMP);
    double rated = 21.18e-3 * (double)regmap_get(p, &c->map, REG_RATED);
    double v = (ctrl3 & CTRL3_ERM_OL) ? clamp : fmin(rated, clamp);
    return fmin(v, nh_volts(p, PIN_VDD));
}

static double rtp_volts(nh_part *p, const chip *c) {
    uint8_t raw = (uint8_t)regmap_get(p, &c->map, REG_RTP);
    uint8_t ctrl2 = (uint8_t)regmap_get(p, &c->map, REG_CTRL2);
    uint8_t ctrl3 = (uint8_t)regmap_get(p, &c->map, REG_CTRL3);
    double fs = full_scale_volts(p, c);
    double frac;
    if (ctrl3 & CTRL3_RTP_UNSIGNED) {
        if (ctrl2 & CTRL2_BIDIR)
            frac = ((double)raw - 127.5) / 127.5;
        else
            frac = (double)raw / 255.0;
    } else {
        int8_t s = (int8_t)raw;
        frac = (double)s / 127.0;
    }
    if (!(ctrl3 & CTRL3_ERM_OL) && frac < 0.0)
        frac = 0.0;
    return frac * fs;
}

static void start_seq_slot(nh_part *p, chip *c, uint8_t idx) {
    while (idx < 8) {
        uint8_t val = (uint8_t)regmap_get(p, &c->map, REG_SEQ1 + idx);
        if (val == 0)
            break;
        c->seq_idx = idx;
        if (val & 0x80u) {
            c->seq_waiting = true;
            park_outputs(p, c);
            c->step_at = nh_now(p) + (nh_time)(val & 0x7fu) * (10 * NH_MS);
            return;
        }
        c->seq_waiting = false;
        drive_diff(p, c, full_scale_volts(p, c));
        c->step_at = nh_now(p) + EFFECT_TIME;
        return;
    }
    regmap_set(p, &c->map, REG_GO, 0);
    c->step_at = NH_NEVER;
    park_outputs(p, c);
}

static void apply_state(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    c->enabled = nh_level(p, PIN_EN);
    if (!c->enabled) {
        nh_tune(p, ELEM_REG_VOLTS, 0.0);
        park_outputs(p, c);
        c->step_at = NH_NEVER;
        c->check_at = NH_NEVER;
        nh_load(p, PIN_VDD, SD_AMPS);
        nh_wake_at(p, NH_NEVER);
        return;
    }
    nh_tune(p, ELEM_REG_VOLTS, VREG_VOLTS);
    uint8_t mode_reg = (uint8_t)regmap_get(p, &c->map, REG_MODE);
    uint8_t lib_reg = (uint8_t)regmap_get(p, &c->map, REG_LIB);
    uint8_t mode = mode_reg & 7u;
    bool standby = (mode_reg & MODE_STANDBY) != 0;
    bool hiz = (lib_reg & LIB_HIZ) != 0;

    if (standby || hiz || c->faulted_oc) {
        park_outputs(p, c);
        c->step_at = NH_NEVER;
        nh_load(p, PIN_VDD, standby ? STANDBY_AMPS : QUIESCENT_AMPS);
        nh_wake_at(p, c->check_at);
        return;
    }

    if (mode == 5) {
        c->step_at = NH_NEVER;
        drive_diff(p, c, rtp_volts(p, c));
        nh_load(p, PIN_VDD, ACTIVE_BASE_AMPS);
    } else if (mode <= 2) {
        if ((regmap_get(p, &c->map, REG_GO) & 1u) && c->step_at == NH_NEVER)
            start_seq_slot(p, c, 0);
        else if (!(regmap_get(p, &c->map, REG_GO) & 1u)) {
            c->step_at = NH_NEVER;
            park_outputs(p, c);
        }
        nh_load(p, PIN_VDD, c->driving ? ACTIVE_BASE_AMPS : QUIESCENT_AMPS);
    } else if (mode == 6 || mode == 7) {
        if ((regmap_get(p, &c->map, REG_GO) & 1u) && c->step_at == NH_NEVER) {
            /* Probe actuator with 1.5 V differential (capped below VDD) to check load impedance. */
            drive_diff(p, c, fmin(1.5, 0.5 * nh_volts(p, PIN_VDD)));
            c->step_at = now + (mode == 6 ? DIAG_TIME : AUTOCAL_TIME);
        } else if (!(regmap_get(p, &c->map, REG_GO) & 1u)) {
            c->step_at = NH_NEVER;
            park_outputs(p, c);
        }
        nh_load(p, PIN_VDD, c->driving ? ACTIVE_BASE_AMPS : QUIESCENT_AMPS);
    } else {
        c->step_at = NH_NEVER;
        park_outputs(p, c);
        nh_load(p, PIN_VDD, QUIESCENT_AMPS);
    }
    nh_wake_at(p, earlier(c->step_at, c->check_at));
}

static void check_settled(nh_part *p, chip *c) {
    c->check_at = NH_NEVER;
    if (!c->enabled)
        return;
    /* Section 8.3.12.3: REG pin shorted resets device and disables operation. */
    if (nh_volts(p, PIN_REG) < 1.0) {
        nh_fault(p, "REG pin pulled down to %.2f V (expected 1.83 V): do not load or short REG", nh_volts(p, PIN_REG));
        regmap_reset(p, &c->map, REG_STATUS);
        park_outputs(p, c);
        return;
    }
    if (!c->driving || fabs(c->target_diff) < 0.05)
        return;
    /* Passive sign convention: current magnitude through OUTP supply equals actuator current. */
    double i_load = fabs(nh_amps(p, ELEMENT_OUTP));
    double v_load = fabs(nh_volts(p, PIN_OUTP) - nh_volts(p, PIN_OUTN));
    double z_load = i_load > 1e-6 ? v_load / i_load : 1e9;
    if (z_load < OC_OHMS) {
        set_status_bit(p, c, STAT_OC | STAT_DIAG_FAIL, true);
        c->faulted_oc = true;
        regmap_set(p, &c->map, REG_GO, 0);
        c->step_at = NH_NEVER;
        park_outputs(p, c);
        nh_fault(p, "DRV2605L overcurrent: load impedance %.2f ohm is below 4 ohm threshold", z_load);
        return;
    }
    nh_load(p, PIN_VDD, ACTIVE_BASE_AMPS + i_load);
}

/* ------------------------------------------------------------------ regmap */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p;
    (void)state;
    (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p;
    (void)state;
    (void)address;
    (void)value;
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == REG_MODE && (value & MODE_RESET)) {
        regmap_reset(p, &c->map, REG_STATUS);
        c->faulted_oc = false;
        c->step_at = NH_NEVER;
        apply_state(p, c);
        return;
    }
    if (address == REG_CTRL4 && (value & 1u)) {
        nh_fault(p, "OTP_PROGRAM written: DRV2605L OTP is one-time programmable and not modelled");
        return;
    }
    if (address == REG_MODE)
        c->faulted_oc = false;
    apply_state(p, c);
}

/* ---------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){.step_at = NH_NEVER, .check_at = NH_NEVER};
    regmap_reset(p, &c->map, REG_STATUS);
    nh_pull(p, PIN_EN, NH_LOW);
    apply_state(p, c);
    if (c->enabled) {
        c->check_at = nh_now(p) + SETTLE_TIME;
        nh_wake_at(p, earlier(c->step_at, c->check_at));
    }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->check_at <= now)
        check_settled(p, c);
    if (c->step_at <= now) {
        uint8_t mode = (uint8_t)regmap_get(p, &c->map, REG_MODE) & 7u;
        if (mode <= 2) {
            start_seq_slot(p, c, (uint8_t)(c->seq_idx + 1u));
        } else if (mode == 6 || mode == 7) {
            double i_load = fabs(nh_amps(p, ELEMENT_OUTP));
            double v_load = fabs(nh_volts(p, PIN_OUTP) - nh_volts(p, PIN_OUTN));
            double z_load = i_load > 1e-6 ? v_load / i_load : 1e9;
            bool bad = z_load < OC_OHMS || z_load > OPEN_OHMS;
            set_status_bit(p, c, STAT_DIAG_FAIL, bad);
            if (!bad && mode == 7) {
                regmap_set(p, &c->map, REG_CAL_COMP, 0x0du);
                regmap_set(p, &c->map, REG_CAL_BEMF, 0x70u);
            }
            regmap_set(p, &c->map, REG_GO, 0);
            c->step_at = NH_NEVER;
            park_outputs(p, c);
        } else {
            c->step_at = NH_NEVER;
        }
    }
    nh_wake_at(p, earlier(c->step_at, c->check_at));
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_EN) {
        c->faulted_oc = false;
        apply_state(p, c);
        if (high) {
            c->check_at = nh_now(p) + SETTLE_TIME;
            nh_wake_at(p, earlier(c->step_at, c->check_at));
        }
        return;
    }
    if (pin == PIN_IN_TRIG && c->enabled) {
        uint8_t mode_reg = (uint8_t)regmap_get(p, &c->map, REG_MODE);
        if (mode_reg & MODE_STANDBY)
            return;
        uint8_t mode = mode_reg & 7u;
        if (mode == 1 && high) {
            bool running = (regmap_get(p, &c->map, REG_GO) & 1u) != 0;
            regmap_set(p, &c->map, REG_GO, running ? 0 : 1);
            if (running)
                c->step_at = NH_NEVER;
            apply_state(p, c);
        } else if (mode == 2) {
            regmap_set(p, &c->map, REG_GO, high ? 1 : 0);
            if (!high)
                c->step_at = NH_NEVER;
            apply_state(p, c);
        }
    }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (!c->enabled)
        return false;
    return regmap_start(p, state, &c->map, read);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->enabled)
        return false;
    return regmap_write(p, state, &c->map, byte);
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    return regmap_next(p, state, &c->map);
}

static void i2c_stop(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    regmap_stop(p, state, &c->map);
}

const nh_model drv2605l_model = {
    .name = "drv2605l",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
