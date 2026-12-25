/* TI ADS1232 after datasheet SBAS350H (June 2025).
 *
 * Models pin-strapped GAIN[1:0] (1/2/64/128), SPEED (10/80 SPS), A0 (Ch1/Ch2), TEMP (internal
 * diode 111.7 mV + 379 uV/C), PDWN reset, 24-bit two's complement serial readout on SCLK rising
 * edges, 25th SCLK forcing DRDY_DOUT HIGH, 26th SCLK falling edge running internal offset
 * calibration, and SCLK-held-HIGH standby mode. */
#include "nh_model.h"

#include <math.h>

#define FULL 8388607.0            /* 2^23 - 1 full-scale code (p. 22) */
#define UPDATE_WIN (39 * NH_US)   /* p. 23: t6 = 39 us update blanking before new DRDY */
#define SCLK_MIN (100 * NH_NS)    /* p. 6, 23: t3 >= 100 ns high/low (5 MHz max) */
#define PERIOD_10 (100 * NH_MS)   /* 10 SPS */
#define PERIOD_80 (12500 * NH_US) /* 80 SPS */
#define CAL_10 (801 * NH_MS)      /* p. 25: t8 = 801.0 ms @ 10 SPS */
#define CAL_80 (101300 * NH_US)   /* p. 25: t8 = 101.3 ms @ 80 SPS */
#define STBY_10 (99960 * NH_US)   /* p. 25: t10 = 99.96 ms @ 10 SPS */
#define STBY_80 (12460 * NH_US)   /* p. 25: t10 = 12.46 ms @ 80 SPS */

typedef struct ads1232 {
    int32_t result;
    double cal_offset; /* offset removed by 26th-SCLK internal calibration */
    bool ready;        /* DRDY_DOUT is low with unread data */
    bool asleep;       /* PDWN low or SCLK-high standby */
    bool calibrating;
    bool told_cm, told_ref, told_temp;
    uint8_t pulses;
    nh_time done, blank, stby, sclk_at;
} ads1232;

static bool fast_mode(nh_part *p) {
    return nh_level(p, PIN_SPEED);
}

static nh_time conv_period(nh_part *p) {
    return fast_mode(p) ? PERIOD_80 : PERIOD_10;
}

static int pga_gain(nh_part *p) {
    static const int G[4] = {1, 2, 64, 128};
    int code = (nh_level(p, PIN_GAIN1) ? 2 : 0) | (nh_level(p, PIN_GAIN0) ? 1 : 0);
    return G[code];
}

static void update_supply(nh_part *p, const ads1232 *c) {
    if (!nh_level(p, PIN_PDWN)) {
        nh_load(p, PIN_AVDD, 0.1e-6);
        nh_load(p, PIN_DVDD, 0.2e-6);
        return;
    }
    if (c->asleep) {
        nh_load(p, PIN_AVDD, 0.1e-6);
        nh_load(p, PIN_DVDD, 55e-6);
        return;
    }
    int g = pga_gain(p);
    nh_load(p, PIN_AVDD, g >= 64 ? 1.35e-3 : 0.625e-3);
    nh_load(p, PIN_DVDD, 80e-6);
}

static void schedule(nh_part *p, const ads1232 *c) {
    nh_time next = c->done;
    if (c->blank < next)
        next = c->blank;
    if (c->stby < next)
        next = c->stby;
    nh_wake_at(p, next);
}

static void start_settling(nh_part *p, ads1232 *c, nh_time delay) {
    c->ready = false;
    c->pulses = 0;
    c->done = nh_now(p) + delay;
    c->blank = NH_NEVER;
    nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
    update_supply(p, c);
}

static int32_t sample_adc(nh_part *p, ads1232 *c) {
    double avdd = nh_volts(p, PIN_AVDD);
    double vref = nh_volts(p, PIN_REFP) - nh_volts(p, PIN_REFN);
    if (vref < 1.49 || vref > avdd + 0.11) {
        if (!c->told_ref) {
            c->told_ref = true;
            nh_fault(p, "ADS1232 VREF is %.2f V: requires 1.5 V to AVDD + 0.1 V (SBAS350H p. 6)", vref);
        }
        return 0;
    }
    int g = pga_gain(p);
    double vin = 0.0;
    if (nh_level(p, PIN_TEMP)) {
        if (g > 2 && !c->told_temp) {
            c->told_temp = true;
            nh_fault(p, "ADS1232 TEMP sensor selected with PGA gain %d: datasheet p. 16 requires gain 1 or 2", g);
        }
        /* Page 16: 111.7 mV at 25 C with 379 uV/C slope. */
        vin = 0.1117 + 379e-6 * (nh_ambient(p) - 25.0);
    } else {
        bool ch2 = nh_level(p, PIN_A0);
        double vp = nh_volts(p, ch2 ? PIN_AINP2 : PIN_AINP1);
        double vn = nh_volts(p, ch2 ? PIN_AINN2 : PIN_AINN1);
        if (g >= 64) {
            double lo = 1.5 - 0.01;
            double hi = avdd - 1.5 + 0.01;
            if ((vp < lo || vp > hi || vn < lo || vn > hi) && !c->told_cm) {
                c->told_cm = true;
                nh_fault(p, "ADS1232 inputs (%.2f V, %.2f V) outside PGA gain %d CM range (1.5 V to %.2f V, p. 6)", vp,
                         vn, g, avdd - 1.5);
            }
        }
        vin = vp - vn;
    }
    double seen = (vin + (nh_stimulus(p, STIM_OFFSET) - c->cal_offset)) * (1.0 + nh_stimulus(p, STIM_GAIN_ERROR));
    double fs = 0.5 * vref / (double)g;
    double code = floor(seen / fs * FULL + 0.5);
    if (code > FULL)
        code = FULL;
    if (code < -(FULL + 1.0))
        code = -(FULL + 1.0);
    return (int32_t)code;
}

static void finish_conversion(nh_part *p, ads1232 *c) {
    if (c->calibrating) {
        c->cal_offset = nh_stimulus(p, STIM_OFFSET);
        c->calibrating = false;
    }
    c->result = sample_adc(p, c);
    c->ready = true;
    c->pulses = 0;
    nh_drive(p, PIN_DRDY_DOUT, NH_LOW);
    nh_time per = conv_period(p);
    c->done = nh_now(p) + per;
    c->blank = c->done - UPDATE_WIN;
}

static void power(nh_part *p, void *state, bool on) {
    ads1232 *c = state;
    if (!on)
        return;
    *c = (ads1232){.done = NH_NEVER, .blank = NH_NEVER, .stby = NH_NEVER};
    if (nh_level(p, PIN_PDWN)) {
        /* 4 settling periods on power-up with PDWN high (p. 21). */
        start_settling(p, c, 4 * conv_period(p));
    } else {
        c->asleep = true;
        nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
        update_supply(p, c);
    }
    schedule(p, c);
}

static void wake(nh_part *p, void *state) {
    ads1232 *c = state;
    nh_time now = nh_now(p);
    if (now >= c->stby) {
        c->stby = NH_NEVER;
        c->asleep = true;
        c->ready = false;
        c->done = c->blank = NH_NEVER;
        nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
        update_supply(p, c);
        schedule(p, c);
        return;
    }
    if (now >= c->blank) {
        c->blank = NH_NEVER;
        c->ready = false;
        nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
    }
    if (now >= c->done)
        finish_conversion(p, c);
    schedule(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    ads1232 *c = state;
    nh_time now = nh_now(p);
    if (pin == PIN_PDWN) {
        if (!high) {
            c->asleep = true;
            c->ready = false;
            c->calibrating = false;
            c->done = c->blank = c->stby = NH_NEVER;
            nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
            update_supply(p, c);
        } else {
            c->asleep = false;
            c->cal_offset = 0.0;
            start_settling(p, c, 4 * conv_period(p));
        }
        schedule(p, c);
        return;
    }
    if (!nh_level(p, PIN_PDWN))
        return;
    if (pin == PIN_A0 || pin == PIN_TEMP || pin == PIN_GAIN0 || pin == PIN_GAIN1 || pin == PIN_SPEED) {
        if (!c->asleep)
            start_settling(p, c, 4 * conv_period(p));
        schedule(p, c);
        return;
    }
    if (pin != PIN_SCLK)
        return;
    if (c->sclk_at && now - c->sclk_at < SCLK_MIN * 95 / 100)
        nh_fault(p, "ADS1232 SCLK pulse width is %.0f ns: minimum is 100 ns (5 MHz max, p. 23)",
                 (double)(now - c->sclk_at) / NH_NS);
    c->sclk_at = now;
    if (high) {
        if (!c->asleep)
            c->stby = now + (fast_mode(p) ? STBY_80 : STBY_10);
        if (c->asleep || !c->ready) {
            schedule(p, c);
            return;
        }
        c->pulses++;
        if (c->pulses <= 24) {
            bool bit = ((uint32_t)c->result >> (24 - c->pulses)) & 1u;
            nh_drive(p, PIN_DRDY_DOUT, bit ? NH_HIGH : NH_LOW);
        } else if (c->pulses == 25) {
            nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
        }
    } else {
        c->stby = NH_NEVER;
        if (c->asleep) {
            c->asleep = false;
            start_settling(p, c, 4 * conv_period(p));
        } else if (c->ready && c->pulses == 26) {
            /* 26th SCLK falling edge initiates internal offset calibration (p. 25). */
            c->calibrating = true;
            start_settling(p, c, fast_mode(p) ? CAL_80 : CAL_10);
        } else if (c->ready && c->pulses > 26) {
            c->ready = false;
        }
    }
    schedule(p, c);
}

const nh_model ads1232_model = {
    .name = "ads1232",
    .state_size = sizeof(ads1232),
    .power = power,
    .wake = wake,
    .edge = edge,
};
