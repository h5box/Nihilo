/* TE Connectivity MS5837-30BA behavioral model after TE datasheet (2019).
 *
 * Models:
 *   - Fixed I2C 0x76 command interface (Fig. 1 p. 7): Reset (0x1E), Convert D1 (0x40..0x4A),
 *     Convert D2 (0x50..0x5A), ADC Read (0x00, 3 bytes), PROM Read (0xA0..0xAC, 2 bytes)
 *   - 7-word 112-bit factory PROM with MS5837-30BA01 version code 0x00 and exact CRC-4 (p. 9-10)
 *   - Exact OSR 256..8192 max conversion delays (0.60..18.08 ms, p. 2) and 1.25 mA conversion load
 *   - Exact inverse of 1st- and 2nd-order temperature/pressure compensation (Figs. 9-10 pp. 11-12)
 *   - Overpressure fault above 50 bar (5 MPa, p. 2).
 */
#include "nh_model.h"
#include <math.h>

#define RESET_TIME (2800 * NH_US) /* Estimate for PROM reload after 0x1E reset */
#define STANDBY_AMPS 10e-9        /* Page 2: 0.01 uA typ at 25 C */
#define ACTIVE_AMPS 1.25e-3       /* Page 2: 1.25 mA peak conversion current */
#define OVERPRESSURE_PA 5000000.0 /* Page 2: 50 bar overpressure limit */

/* Datasheet p. 2 maximum conversion times (us) for OSR 256, 512, 1024, 2048, 4096, 8192. */
static const uint32_t CONV_US[6] = {600, 1170, 2280, 4540, 9040, 18080};

/* Typical calibration coefficients matching TE datasheet Fig. 9 p. 11 magnitudes. */
static const uint16_t CAL_C[6] = {34982, 36352, 20328, 22354, 26646, 26146};

typedef struct {
    bool powered;
    bool reset_done;
    bool busy;
    bool overpressure_faulted;
    uint16_t prom[7];
    uint32_t adc_val;
    uint8_t read_buf[3];
    uint8_t read_len;
    uint8_t read_pos;
    bool conv_is_d2;
    nh_time busy_until;
} ms5837_state;

/* TE datasheet p. 10 CRC-4 algorithm over 8 x 16-bit array (word 7 = 0). */
static uint8_t crc4_compute(const uint16_t words[7]) {
    uint16_t n_prom[8];
    for (int i = 0; i < 7; i++)
        n_prom[i] = words[i];
    n_prom[0] &= 0x0FFFu;
    n_prom[7] = 0u;
    uint16_t n_rem = 0u;
    for (int cnt = 0; cnt < 16; cnt++) {
        if (cnt & 1)
            n_rem ^= (uint16_t)(n_prom[cnt >> 1] & 0x00FFu);
        else
            n_rem ^= (uint16_t)(n_prom[cnt >> 1] >> 8);
        for (int n_bit = 8; n_bit > 0; n_bit--) {
            if (n_rem & 0x8000u)
                n_rem = (uint16_t)((n_rem << 1) ^ 0x3000u);
            else
                n_rem = (uint16_t)(n_rem << 1);
        }
    }
    return (uint8_t)((n_rem >> 12) & 0x000Fu);
}

static void init_prom(ms5837_state *s) {
    s->prom[0] = 0x0000u; /* Version 0000000b = MS5837-30BA01 (p. 9) */
    for (int i = 0; i < 6; i++)
        s->prom[i + 1] = CAL_C[i];
    uint8_t crc = crc4_compute(s->prom);
    s->prom[0] |= (uint16_t)((uint16_t)crc << 12);
}

static void compute_raw_d1_d2(double press_pa, double temp_c, uint32_t *out_d1, uint32_t *out_d2) {
    int64_t c1 = CAL_C[0], c2 = CAL_C[1], c3 = CAL_C[2];
    int64_t c4 = CAL_C[3], c5 = CAL_C[4], c6 = CAL_C[5];

    /* Invert 2nd-order temperature equation iteratively for exact D2. */
    double target_temp = temp_c * 100.0;
    double dt_f = (target_temp - 2000.0) * 8388608.0 / (double)c6;
    for (int iter = 0; iter < 5; iter++) {
        double t_raw = 2000.0 + dt_f * (double)c6 / 8388608.0;
        double ti = t_raw < 2000.0 ? (3.0 * dt_f * dt_f) / 8589934592.0 : (2.0 * dt_f * dt_f) / 137438953472.0;
        double err = target_temp - (t_raw - ti);
        dt_f += err * 8388608.0 / (double)c6;
    }
    int64_t d2 = (int64_t)llround((double)(c5 * 256) + dt_f);
    if (d2 < 0)
        d2 = 0;
    if (d2 > 16777215)
        d2 = 16777215;

    /* Run exact integer forward compensation to get OFF2 and SENS2, then invert for D1. */
    int64_t dT = d2 - c5 * 256;
    int64_t temp = 2000 + (dT * c6) / 8388608;
    int64_t off = c2 * 65536 + (c4 * dT) / 128;
    int64_t sens = c1 * 32768 + (c3 * dT) / 256;
    int64_t offi = 0, sensi = 0;
    if (temp < 2000) {
        int64_t diff = temp - 2000;
        offi = (3 * diff * diff) / 2;
        sensi = (5 * diff * diff) / 8;
        if (temp < -1500) {
            int64_t diff2 = temp + 1500;
            offi += 7 * diff2 * diff2;
            sensi += 4 * diff2 * diff2;
        }
    } else {
        int64_t diff = temp - 2000;
        offi = (diff * diff) / 16;
        sensi = 0;
    }
    int64_t off2 = off - offi;
    int64_t sens2 = sens - sensi;

    /* Target P in 0.1 mbar (10 Pa) units: P = ((D1 * sens2 / 2^21) - off2) / 2^13. */
    double p_tenths = press_pa / 10.0;
    double d1_f = (p_tenths * 8192.0 + (double)off2) * 2097152.0 / (double)sens2;
    int64_t d1 = (int64_t)llround(d1_f);
    if (d1 < 0)
        d1 = 0;
    if (d1 > 16777215)
        d1 = 16777215;

    *out_d1 = (uint32_t)d1;
    *out_d2 = (uint32_t)d2;
}

static void check_overpressure(nh_part *p, ms5837_state *s, double pa) {
    if (pa > OVERPRESSURE_PA && !s->overpressure_faulted) {
        s->overpressure_faulted = true;
        nh_fault(p, "pressure %.1f bar (%.0f Pa) exceeds 50 bar overpressure limit (p. 2)", pa / 1e5, pa);
    }
}

static void power(nh_part *p, void *state, bool on) {
    ms5837_state *s = state;
    *s = (ms5837_state){.powered = on, .busy_until = NH_NEVER};
    if (!on)
        return;
    init_prom(s);
    nh_load(p, PIN_VDD, STANDBY_AMPS);
    check_overpressure(p, s, nh_stimulus(p, STIM_PRESSURE));
}

static void wake(nh_part *p, void *state) {
    ms5837_state *s = state;
    if (!s->powered)
        return;
    if (s->busy && s->busy_until <= nh_now(p)) {
        s->busy = false;
        s->busy_until = NH_NEVER;
        nh_load(p, PIN_VDD, STANDBY_AMPS);
        if (s->reset_done) {
            double pa = nh_stimulus(p, STIM_PRESSURE);
            double tc = nh_stimulus(p, STIM_TEMPERATURE);
            check_overpressure(p, s, pa);
            uint32_t d1 = 0, d2 = 0;
            compute_raw_d1_d2(pa, tc, &d1, &d2);
            s->adc_val = s->conv_is_d2 ? d2 : d1;
        } else {
            s->reset_done = true;
        }
    }
    nh_wake_at(p, s->busy_until);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    ms5837_state *s = state;
    if (index == STIM_PRESSURE && s->powered)
        check_overpressure(p, s, value);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    ms5837_state *s = state;
    (void)p;
    (void)port;
    if (!s->powered)
        return false;
    if (read) {
        /* If read during active conversion, MS5837 outputs 0x000000 (p. 7). */
        if (s->busy) {
            s->read_buf[0] = s->read_buf[1] = s->read_buf[2] = 0;
            s->read_len = 3;
        }
        s->read_pos = 0;
    }
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t cmd) {
    ms5837_state *s = state;
    (void)port;
    if (!s->powered)
        return false;
    if (cmd == 0x1Eu) {
        /* Reset command: reload factory PROM. */
        s->reset_done = false;
        s->busy = true;
        s->adc_val = 0;
        s->busy_until = nh_now(p) + RESET_TIME;
        nh_load(p, PIN_VDD, ACTIVE_AMPS);
        nh_wake_at(p, s->busy_until);
        return true;
    }
    if (cmd == 0x00u) {
        /* ADC Read command: stage 24-bit result MSB-first. */
        if (s->busy) {
            nh_fault(p, "MS5837 ADC read (0x00) issued before conversion completed");
            s->read_buf[0] = s->read_buf[1] = s->read_buf[2] = 0;
        } else {
            s->read_buf[0] = (uint8_t)((s->adc_val >> 16) & 0xFFu);
            s->read_buf[1] = (uint8_t)((s->adc_val >> 8) & 0xFFu);
            s->read_buf[2] = (uint8_t)(s->adc_val & 0xFFu);
        }
        s->read_len = 3;
        s->read_pos = 0;
        return true;
    }
    if ((cmd & 0xF1u) == 0xA0u) {
        uint8_t idx = (uint8_t)((cmd >> 1) & 0x07u);
        if (idx < 7u) {
            s->read_buf[0] = (uint8_t)((s->prom[idx] >> 8) & 0xFFu);
            s->read_buf[1] = (uint8_t)(s->prom[idx] & 0xFFu);
            s->read_len = 2;
            s->read_pos = 0;
            return true;
        }
    }
    if ((cmd & 0xE1u) == 0x40u) {
        uint8_t osr_idx = (uint8_t)((cmd >> 1) & 0x07u);
        if (osr_idx < 6u) {
            if (!s->reset_done)
                nh_fault(p, "MS5837 conversion started before Reset (0x1E) loaded PROM");
            s->conv_is_d2 = (cmd & 0x10u) != 0u;
            s->busy = true;
            s->busy_until = nh_now(p) + (nh_time)CONV_US[osr_idx] * NH_US;
            nh_load(p, PIN_VDD, ACTIVE_AMPS);
            nh_wake_at(p, s->busy_until);
            return true;
        }
    }
    nh_fault(p, "MS5837 received unsupported I2C command 0x%02x", (unsigned)cmd);
    return false;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    ms5837_state *s = state;
    (void)p;
    (void)port;
    if (s->read_pos < s->read_len)
        return s->read_buf[s->read_pos++];
    return 0xFFu;
}

const nh_model ms5837_model = {
    .name = "ms5837",
    .state_size = sizeof(ms5837_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
