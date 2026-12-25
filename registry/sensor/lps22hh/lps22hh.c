/* STMicroelectronics LPS22HH I2C barometric pressure & temperature sensor model (DocID030890 Rev 2).
 *
 * Models WHO_AM_I (0x0F = 0xB3), CTRL_REG1 ODR/BDU, CTRL_REG2 SWRESET/ONE_SHOT/IF_ADD_INC/INT_H_L/PP_OD,
 * CTRL_REG3 DRDY routing to INT_DRDY, STATUS (P_DA/T_DA), 24-bit pressure (4096 LSB/hPa), and 16-bit
 * temperature (100 LSB/C). One-shot conversion time (5 ms) is an estimate (not published in datasheet). */
#include "nh_model.h"

#include <math.h>

enum {
    REG_INTERRUPT_CFG = 0x0B,
    REG_IF_CTRL = 0x0E,
    REG_WHO_AM_I = 0x0F,
    REG_CTRL_REG1 = 0x10,
    REG_CTRL_REG2 = 0x11,
    REG_CTRL_REG3 = 0x12,
    REG_FIFO_CTRL = 0x13,
    REG_STATUS = 0x27,
    REG_PRESS_OUT_XL = 0x28,
    REG_PRESS_OUT_L = 0x29,
    REG_PRESS_OUT_H = 0x2A,
    REG_TEMP_OUT_L = 0x2B,
    REG_TEMP_OUT_H = 0x2C,
};

#define ONE_SHOT_TIME (5 * NH_MS) /* Estimate: datasheet does not publish one-shot conversion time */

typedef struct {
    bool powered;
    uint8_t regs[0x80];
    uint8_t ptr;
    bool pointed;
    bool bdu_locked;
    uint8_t snap[5];
    nh_time next_sample;
} lps_state;

static nh_time odr_period(uint8_t odr_code) {
    static const nh_time PERIODS[8] = {
        NH_NEVER,      /* 000: power-down / one-shot */
        1000 * NH_MS,  /* 001: 1 Hz */
        100 * NH_MS,   /* 010: 10 Hz */
        40 * NH_MS,    /* 011: 25 Hz */
        20 * NH_MS,    /* 100: 50 Hz */
        13333 * NH_US, /* 101: 75 Hz */
        10 * NH_MS,    /* 110: 100 Hz */
        5 * NH_MS,     /* 111: 200 Hz */
    };
    return PERIODS[odr_code & 0x07u];
}

static void update_drdy(nh_part *p, const lps_state *s) {
    bool drdy_en = (s->regs[REG_CTRL_REG3] & 0x04u) != 0u;
    bool ready = (s->regs[REG_STATUS] & 0x01u) != 0u;
    bool active = s->powered && drdy_en && ready;
    bool act_low = (s->regs[REG_CTRL_REG2] & 0x40u) != 0u;
    bool od = (s->regs[REG_CTRL_REG2] & 0x20u) != 0u;
    bool high = act_low ? !active : active;
    if (high)
        nh_drive(p, PIN_INT_DRDY, od ? NH_Z : NH_HIGH);
    else
        nh_drive(p, PIN_INT_DRDY, NH_LOW);
}

static void update_supply_load(nh_part *p, const lps_state *s) {
    if (!s->powered)
        return;
    uint8_t odr = (s->regs[REG_CTRL_REG1] >> 4) & 0x07u;
    bool ln = (s->regs[REG_CTRL_REG2] & 0x02u) != 0u && odr < 6u;
    double amps = (odr == 0u && s->next_sample == NH_NEVER) ? 0.9e-6 : (ln ? 12e-6 : 4e-6);
    nh_load(p, PIN_VDD, amps);
}

static void sample_now(nh_part *p, lps_state *s) {
    double hpa = nh_stimulus(p, STIM_PRESSURE);
    double temp = nh_stimulus(p, STIM_TEMPERATURE);
    long p_raw = lround(hpa * 4096.0);
    if (p_raw < -8388608L)
        p_raw = -8388608L;
    if (p_raw > 8388607L)
        p_raw = 8388607L;
    long t_raw = lround(temp * 100.0);
    if (t_raw < -32768L)
        t_raw = -32768L;
    if (t_raw > 32767L)
        t_raw = 32767L;
    uint32_t pu = (uint32_t)p_raw;
    uint16_t tu = (uint16_t)(int16_t)t_raw;
    s->regs[REG_PRESS_OUT_XL] = (uint8_t)(pu & 0xFFu);
    s->regs[REG_PRESS_OUT_L] = (uint8_t)((pu >> 8) & 0xFFu);
    s->regs[REG_PRESS_OUT_H] = (uint8_t)((pu >> 16) & 0xFFu);
    s->regs[REG_TEMP_OUT_L] = (uint8_t)(tu & 0xFFu);
    s->regs[REG_TEMP_OUT_H] = (uint8_t)((tu >> 8) & 0xFFu);
    if (s->regs[REG_STATUS] & 0x01u)
        s->regs[REG_STATUS] |= 0x10u; /* P_OR */
    if (s->regs[REG_STATUS] & 0x02u)
        s->regs[REG_STATUS] |= 0x20u;          /* T_OR */
    s->regs[REG_STATUS] |= 0x03u;              /* P_DA | T_DA */
    s->regs[REG_CTRL_REG2] &= (uint8_t)~0x01u; /* Clear ONE_SHOT self-clearing bit */
    update_drdy(p, s);
}

static void reset_chip(nh_part *p, lps_state *s) {
    *s = (lps_state){
        .powered = true,
        .next_sample = NH_NEVER,
    };
    s->regs[REG_WHO_AM_I] = 0xB3u;
    s->regs[REG_CTRL_REG2] = 0x10u; /* IF_ADD_INC = 1 POR default */
    update_supply_load(p, s);
    update_drdy(p, s);
    nh_wake_at(p, NH_NEVER);
}

static void power(nh_part *p, void *st, bool on) {
    lps_state *s = st;
    if (!on) {
        s->powered = false;
        nh_drive(p, PIN_INT_DRDY, NH_Z);
        return;
    }
    reset_chip(p, s);
}

static void wake(nh_part *p, void *st) {
    lps_state *s = st;
    if (!s->powered || s->next_sample == NH_NEVER)
        return;
    nh_time now = nh_now(p);
    if (now >= s->next_sample) {
        sample_now(p, s);
        uint8_t odr = (s->regs[REG_CTRL_REG1] >> 4) & 0x07u;
        nh_time per = odr_period(odr);
        s->next_sample = (per == NH_NEVER) ? NH_NEVER : (now + per);
        update_supply_load(p, s);
        nh_wake_at(p, s->next_sample);
    }
}

static bool i2c_start(nh_part *p, void *st, int port, bool read) {
    lps_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    /* Table 2 p. 8: CS must be high to enable I2C communication. */
    if (!nh_level(p, PIN_CS)) {
        nh_note(p, "I2C transaction while CS is low (SPI mode selected); ignoring");
        return false;
    }
    if (!read)
        s->pointed = false;
    return true;
}

static bool i2c_write(nh_part *p, void *st, int port, uint8_t byte) {
    lps_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    if (!s->pointed) {
        s->ptr = byte & 0x7Fu;
        s->pointed = true;
        return true;
    }
    uint8_t r = s->ptr;
    if (s->regs[REG_CTRL_REG2] & 0x10u)
        s->ptr = (uint8_t)((s->ptr + 1u) & 0x7Fu);

    if (r == REG_WHO_AM_I || r == REG_STATUS || (r >= REG_PRESS_OUT_XL && r <= REG_TEMP_OUT_H))
        return true;
    if (r == REG_FIFO_CTRL && (byte & 0x07u) != 0u)
        nh_fault(p, "LPS22HH FIFO mode (FIFO_CTRL=0x%02X) is not modelled", byte);
    if (r == REG_INTERRUPT_CFG && byte != 0u)
        nh_fault(p, "LPS22HH pressure threshold interrupt (INTERRUPT_CFG=0x%02X) is not modelled", byte);

    s->regs[r] = byte;
    if (r == REG_CTRL_REG2 && (byte & 0x04u)) {
        reset_chip(p, s);
        return true;
    }
    if (r == REG_CTRL_REG1 || r == REG_CTRL_REG2) {
        uint8_t odr = (s->regs[REG_CTRL_REG1] >> 4) & 0x07u;
        if (odr != 0u) {
            s->next_sample = nh_now(p) + odr_period(odr);
        } else if (s->regs[REG_CTRL_REG2] & 0x01u) {
            s->next_sample = nh_now(p) + ONE_SHOT_TIME;
        } else {
            s->next_sample = NH_NEVER;
        }
        update_supply_load(p, s);
        update_drdy(p, s);
        nh_wake_at(p, s->next_sample);
    } else if (r == REG_CTRL_REG3) {
        update_drdy(p, s);
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *st, int port) {
    lps_state *s = st;
    (void)port;
    if (!s->powered)
        return 0xFFu;
    uint8_t r = s->ptr;
    if (s->regs[REG_CTRL_REG2] & 0x10u)
        s->ptr = (uint8_t)((s->ptr + 1u) & 0x7Fu);

    bool bdu = (s->regs[REG_CTRL_REG1] & 0x02u) != 0u;
    if (r == REG_PRESS_OUT_XL && bdu) {
        for (int i = 0; i < 5; i++)
            s->snap[i] = s->regs[REG_PRESS_OUT_XL + i];
        s->bdu_locked = true;
    }
    uint8_t val =
        (s->bdu_locked && r >= REG_PRESS_OUT_XL && r <= REG_TEMP_OUT_H) ? s->snap[r - REG_PRESS_OUT_XL] : s->regs[r];
    if (r == REG_PRESS_OUT_H) {
        s->regs[REG_STATUS] &= (uint8_t)~0x11u; /* Clear P_DA & P_OR */
        update_drdy(p, s);
    }
    if (r == REG_TEMP_OUT_H) {
        s->regs[REG_STATUS] &= (uint8_t)~0x22u; /* Clear T_DA & T_OR */
        s->bdu_locked = false;
    }
    return val;
}

static void i2c_stop(nh_part *p, void *st, int port) {
    lps_state *s = st;
    (void)p;
    (void)port;
    s->bdu_locked = false;
}

const nh_model lps22hh_model = {
    .name = "lps22hh_model",
    .state_size = sizeof(lps_state),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
