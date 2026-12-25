/* Vishay VEML6040 16-bit RGBW colour sensor I2C model (Doc. 84276 Rev. 1.7).
 *
 * Enforces Table 2-2 integration times (40/80/160/320/640/1280 ms) before updating R/G/B/W registers,
 * both in auto mode (AF=0) and active-force mode (AF=1, TRIG=1), using 16-bit LSB-first protocol. */
#include "nh_model.h"

#include <math.h>

enum {
    CMD_CONF = 0x00,
    CMD_R_DATA = 0x08,
    CMD_G_DATA = 0x09,
    CMD_B_DATA = 0x0A,
    CMD_W_DATA = 0x0B,
};

typedef struct {
    bool powered;
    uint16_t conf;
    uint16_t r_data;
    uint16_t g_data;
    uint16_t b_data;
    uint16_t w_data;

    uint8_t cmd;
    uint8_t wr_idx;
    uint8_t wr_lo;
    uint8_t rd_idx;
    uint16_t rd_word;

    nh_time integ_done;
} veml_state;

static nh_time integ_time_ns(uint16_t conf) {
    static const nh_time IT_MS[6] = {40, 80, 160, 320, 640, 1280};
    unsigned it = (conf >> 4) & 0x07u;
    if (it > 5u)
        it = 5u;
    return IT_MS[it] * NH_MS;
}

static double green_lux_per_step(uint16_t conf) {
    /* Table 6 p. 9: 0.25168 / 2^IT lux per step. */
    static const double SENS[6] = {0.25168, 0.12584, 0.06292, 0.03146, 0.01573, 0.007865};
    unsigned it = (conf >> 4) & 0x07u;
    if (it > 5u)
        it = 5u;
    return SENS[it];
}

static uint16_t clamp_u16(double v) {
    if (v <= 0.0)
        return 0u;
    if (v >= 65535.0)
        return 65535u;
    return (uint16_t)llround(v);
}

static void latch_sample(nh_part *p, veml_state *s) {
    double lux = nh_stimulus(p, STIM_LUX);
    double r_rat = nh_stimulus(p, STIM_RED_RATIO);
    double b_rat = nh_stimulus(p, STIM_BLUE_RATIO);
    double g = lux / green_lux_per_step(s->conf);
    double r = g * r_rat;
    double b = g * b_rat;
    s->g_data = clamp_u16(g);
    s->r_data = clamp_u16(r);
    s->b_data = clamp_u16(b);
    s->w_data = clamp_u16(r + g + b);
}

static void update_load(nh_part *p, const veml_state *s) {
    if (!s->powered)
        return;
    bool sd = (s->conf & 0x0001u) != 0u;
    nh_load(p, PIN_VDD, sd ? 800e-9 : 200e-6);
}

static void power(nh_part *p, void *st, bool on) {
    veml_state *s = st;
    if (!on) {
        s->powered = false;
        return;
    }
    *s = (veml_state){
        .powered = true,
        .conf = 0x0001u, /* POR shutdown */
        .integ_done = NH_NEVER,
    };
    update_load(p, s);
    nh_wake_at(p, NH_NEVER);
}

static void wake(nh_part *p, void *st) {
    veml_state *s = st;
    if (!s->powered || s->integ_done == NH_NEVER)
        return;
    nh_time now = nh_now(p);
    if (now >= s->integ_done) {
        latch_sample(p, s);
        bool sd = (s->conf & 0x0001u) != 0u;
        bool af = (s->conf & 0x0002u) != 0u;
        if (!sd && !af)
            s->integ_done = now + integ_time_ns(s->conf);
        else
            s->integ_done = NH_NEVER;
        nh_wake_at(p, s->integ_done);
    }
}

static bool i2c_start(nh_part *p, void *st, int port, bool read) {
    veml_state *s = st;
    (void)p;
    (void)port;
    if (!s->powered)
        return false;
    if (!read) {
        s->wr_idx = 0u;
    } else {
        s->rd_idx = 0u;
        switch (s->cmd) {
        case CMD_CONF:
            s->rd_word = s->conf;
            break;
        case CMD_R_DATA:
            s->rd_word = s->r_data;
            break;
        case CMD_G_DATA:
            s->rd_word = s->g_data;
            break;
        case CMD_B_DATA:
            s->rd_word = s->b_data;
            break;
        case CMD_W_DATA:
            s->rd_word = s->w_data;
            break;
        default:
            s->rd_word = 0u;
            break;
        }
    }
    return true;
}

static bool i2c_write(nh_part *p, void *st, int port, uint8_t byte) {
    veml_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    if (s->wr_idx == 0u) {
        s->cmd = byte;
        s->wr_idx = 1u;
    } else if (s->wr_idx == 1u) {
        s->wr_lo = byte;
        s->wr_idx = 2u;
    } else if (s->wr_idx == 2u) {
        if (s->cmd == CMD_CONF) {
            uint8_t it = (s->wr_lo >> 4) & 0x07u;
            if (it > 5u)
                nh_fault(p, "VEML6040 reserved IT setting %u in CONF", it);
            bool sd = (s->wr_lo & 0x01u) != 0u;
            bool af = (s->wr_lo & 0x02u) != 0u;
            bool trig = (s->wr_lo & 0x04u) != 0u;
            /* TRIG bit self-clears once started; store remaining config bits. */
            s->conf = (uint16_t)(s->wr_lo & 0x73u);
            if (sd) {
                s->integ_done = NH_NEVER;
            } else if (!af || trig) {
                s->integ_done = nh_now(p) + integ_time_ns(s->conf);
            }
            update_load(p, s);
            nh_wake_at(p, s->integ_done);
        }
        s->wr_idx = 3u;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *st, int port) {
    veml_state *s = st;
    (void)p;
    (void)port;
    if (!s->powered)
        return 0xFFu;
    /* LSB first, then MSB (Fig. 8 p. 7). */
    if (s->rd_idx == 0u) {
        s->rd_idx = 1u;
        return (uint8_t)(s->rd_word & 0xFFu);
    }
    s->rd_idx = 2u;
    return (uint8_t)(s->rd_word >> 8);
}

const nh_model veml6040_model = {
    .name = "veml6040_model",
    .state_size = sizeof(veml_state),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
