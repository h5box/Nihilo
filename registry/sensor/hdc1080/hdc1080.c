/* Texas Instruments HDC1080 I2C 14-bit humidity & temperature sensor model (SNAS672A).
 *
 * Models 15 ms startup busy NACK, pointer-triggered conversions with datasheet conversion-time NACK
 * (TEMPCT 6.35/3.65 ms, RHCT 6.50/3.85/2.50 ms), sequential (MODE=1) and single (MODE=0) reads,
 * Configuration (0x02) with live BTST (< 2.8 V) status, and ID registers (0xFE = 0x5449, 0xFF = 0x1050). */
#include "nh_model.h"

#include <math.h>

enum {
    REG_TEMP = 0x00,
    REG_HUM = 0x01,
    REG_CONFIG = 0x02,
    REG_SER_ID1 = 0xFB,
    REG_SER_ID2 = 0xFC,
    REG_SER_ID3 = 0xFD,
    REG_MFR_ID = 0xFE,
    REG_DEV_ID = 0xFF,
};

#define STARTUP_TIME (15 * NH_MS) /* Sec. 7.7 p. 6: tSTART max 15 ms */

typedef struct {
    bool powered;
    uint8_t ptr;
    uint16_t config;
    uint16_t temp_raw;
    uint16_t hum_raw;

    uint8_t wr_idx;
    uint8_t wr_hi;
    uint8_t rd_idx;
    uint8_t rd_buf[4];
    uint8_t rd_len;

    nh_time busy_until;
    bool pending_temp;
    bool pending_hum;
} hdc_state;

static nh_time temp_conv_ns(uint16_t cfg) {
    /* Sec. 7.5 p. 5: TRES=0 -> 14-bit (6.35 ms), TRES=1 -> 11-bit (3.65 ms). */
    return (cfg & 0x0400u) ? (3650 * NH_US) : (6350 * NH_US);
}

static nh_time hum_conv_ns(uint16_t cfg) {
    /* Sec. 7.5 p. 5: HRES 00=14-bit (6.50 ms), 01=11-bit (3.85 ms), 10=8-bit (2.50 ms). */
    unsigned hres = (cfg >> 8) & 0x03u;
    if (hres == 2u)
        return 2500 * NH_US;
    if (hres == 1u)
        return 3850 * NH_US;
    return 6500 * NH_US;
}

static uint16_t sample_temp(nh_part *p, uint16_t cfg) {
    double tc = nh_stimulus(p, STIM_TEMPERATURE);
    double v = ((tc + 40.0) / 165.0) * 65536.0;
    long raw = lround(v);
    if (raw < 0L)
        raw = 0L;
    if (raw > 65535L)
        raw = 65535L;
    uint16_t mask = (cfg & 0x0400u) ? 0xFFE0u : 0xFFFCu;
    return (uint16_t)raw & mask;
}

static uint16_t sample_hum(nh_part *p, uint16_t cfg) {
    double rh = nh_stimulus(p, STIM_HUMIDITY);
    double v = rh * 65536.0;
    long raw = lround(v);
    if (raw < 0L)
        raw = 0L;
    if (raw > 65535L)
        raw = 65535L;
    unsigned hres = (cfg >> 8) & 0x03u;
    uint16_t mask = (hres == 2u) ? 0xFF00u : (hres == 1u ? 0xFFE0u : 0xFFFCu);
    return (uint16_t)raw & mask;
}

static void update_load(nh_part *p, const hdc_state *s) {
    if (!s->powered)
        return;
    bool busy = s->busy_until != NH_NEVER && nh_now(p) < s->busy_until;
    bool heat = (s->config & 0x2000u) != 0u && busy;
    double amps = heat ? 7.2e-3 : (busy ? 190e-6 : 100e-9);
    nh_load(p, PIN_VDD, amps);
}

static void reset_chip(nh_part *p, hdc_state *s) {
    *s = (hdc_state){
        .powered = true,
        .config = 0x1000u, /* POR default: MODE=1 (T and RH in sequence), 14-bit */
        .busy_until = nh_now(p) + STARTUP_TIME,
    };
    update_load(p, s);
    nh_wake_at(p, s->busy_until);
}

static void power(nh_part *p, void *st, bool on) {
    hdc_state *s = st;
    if (!on) {
        s->powered = false;
        return;
    }
    reset_chip(p, s);
}

static void wake(nh_part *p, void *st) {
    hdc_state *s = st;
    if (!s->powered || s->busy_until == NH_NEVER)
        return;
    if (nh_now(p) >= s->busy_until) {
        if (s->pending_temp)
            s->temp_raw = sample_temp(p, s->config);
        if (s->pending_hum)
            s->hum_raw = sample_hum(p, s->config);
        s->pending_temp = false;
        s->pending_hum = false;
        s->busy_until = NH_NEVER;
        update_load(p, s);
        nh_wake_at(p, NH_NEVER);
    }
}

static bool i2c_start(nh_part *p, void *st, int port, bool read) {
    hdc_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    nh_time now = nh_now(p);
    if (s->busy_until != NH_NEVER && now < s->busy_until)
        return false; /* NACK during startup or active conversion (pp. 11-12) */
    if (!read) {
        s->wr_idx = 0u;
        return true;
    }
    s->rd_idx = 0u;
    if (s->ptr == REG_TEMP) {
        s->rd_buf[0] = (uint8_t)(s->temp_raw >> 8);
        s->rd_buf[1] = (uint8_t)(s->temp_raw & 0xFFu);
        s->rd_buf[2] = (uint8_t)(s->hum_raw >> 8);
        s->rd_buf[3] = (uint8_t)(s->hum_raw & 0xFFu);
        s->rd_len = (s->config & 0x1000u) ? 4u : 2u;
    } else if (s->ptr == REG_HUM) {
        s->rd_buf[0] = (uint8_t)(s->hum_raw >> 8);
        s->rd_buf[1] = (uint8_t)(s->hum_raw & 0xFFu);
        s->rd_len = 2u;
    } else {
        uint16_t word = 0u;
        if (s->ptr == REG_CONFIG) {
            uint16_t btst = (nh_volts(p, PIN_VDD) < 2.8) ? 0x0800u : 0x0000u;
            word = (s->config & 0x3700u) | btst;
        } else if (s->ptr == REG_MFR_ID) {
            word = 0x5449u;
        } else if (s->ptr == REG_DEV_ID) {
            word = 0x1050u;
        } else if (s->ptr == REG_SER_ID1) {
            word = 0x0123u;
        } else if (s->ptr == REG_SER_ID2) {
            word = 0x4567u;
        } else if (s->ptr == REG_SER_ID3) {
            word = 0x8900u;
        }
        s->rd_buf[0] = (uint8_t)(word >> 8);
        s->rd_buf[1] = (uint8_t)(word & 0xFFu);
        s->rd_len = 2u;
    }
    return true;
}

static bool i2c_write(nh_part *p, void *st, int port, uint8_t byte) {
    hdc_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    if (s->wr_idx == 0u) {
        s->ptr = byte;
        s->wr_idx = 1u;
    } else if (s->ptr == REG_CONFIG && s->wr_idx == 1u) {
        s->wr_hi = byte;
        s->wr_idx = 2u;
    } else if (s->ptr == REG_CONFIG && s->wr_idx == 2u) {
        uint16_t val = ((uint16_t)s->wr_hi << 8) | byte;
        if (val & 0x8000u) {
            reset_chip(p, s);
        } else {
            s->config = val & 0x3700u;
        }
        s->wr_idx = 3u;
    }
    return true;
}

static void i2c_stop(nh_part *p, void *st, int port) {
    hdc_state *s = st;
    (void)port;
    if (!s->powered)
        return;
    /* A pointer-only write to 0x00 or 0x01 triggers measurement (Sec. 8.5.2 pp. 11-12). */
    if (s->wr_idx == 1u) {
        nh_time now = nh_now(p);
        if (s->ptr == REG_TEMP) {
            s->pending_temp = true;
            s->pending_hum = (s->config & 0x1000u) != 0u;
            nh_time dur = temp_conv_ns(s->config) + (s->pending_hum ? hum_conv_ns(s->config) : 0);
            s->busy_until = now + dur;
            update_load(p, s);
            nh_wake_at(p, s->busy_until);
        } else if (s->ptr == REG_HUM && (s->config & 0x1000u) == 0u) {
            s->pending_temp = false;
            s->pending_hum = true;
            s->busy_until = now + hum_conv_ns(s->config);
            update_load(p, s);
            nh_wake_at(p, s->busy_until);
        }
    }
    s->wr_idx = 0u;
}

static uint8_t i2c_read(nh_part *p, void *st, int port) {
    hdc_state *s = st;
    (void)p;
    (void)port;
    if (!s->powered || s->rd_idx >= s->rd_len)
        return 0xFFu;
    return s->rd_buf[s->rd_idx++];
}

const nh_model hdc1080_model = {
    .name = "hdc1080_model",
    .state_size = sizeof(hdc_state),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
