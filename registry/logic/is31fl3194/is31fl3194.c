/* Lumissil IS31FL3194 3-channel I2C constant-current RGB LED driver model (Rev C).
 *
 * Models Product ID (0x00 = 0xCE), SDB hardware shutdown, software shutdown (0x01 bit 0),
 * per-channel output enable (0x02), per-channel 10/20/30/40 mA band (0x03), non-contiguous
 * pending current levels (0x10, 0x21, 0x32) latched on 0x40 = 0xC5, and soft reset (0x4F = 0xC5). */
#include "nh_model.h"

enum {
    REG_PRODUCT_ID = 0x00,
    REG_OP_CONFIG = 0x01,
    REG_OUT_ENABLE = 0x02,
    REG_CURRENT_BAND = 0x03,
    REG_OUT1_CL = 0x10,
    REG_OUT2_CL = 0x21,
    REG_OUT3_CL = 0x32,
    REG_COLOR_UPDATE = 0x40,
    REG_RESET = 0x4F,
    KEY_LATCH = 0xC5,
};

static const double BAND_AMPS[4] = {10e-3, 20e-3, 30e-3, 40e-3};

typedef struct {
    bool powered;
    uint8_t op_config;
    uint8_t out_enable;
    uint8_t current_band;
    uint8_t pending[3];
    uint8_t active[3];
    uint8_t ptr;
    bool pointed;
} is31_state;

static void apply_outputs(nh_part *p, const is31_state *s) {
    bool sdb = s->powered && nh_level(p, PIN_SDB);
    bool normal = sdb && ((s->op_config & 0x01u) != 0u);
    nh_load(p, PIN_VCC, normal ? 800e-6 : 1e-6);

    static const int ELEMS[3] = {ELEM_SINK1_AMPS, ELEM_SINK2_AMPS, ELEM_SINK3_AMPS};
    for (int i = 0; i < 3; i++) {
        bool en = normal && (((s->out_enable >> i) & 1u) != 0u);
        unsigned band = (s->current_band >> (2 * i)) & 3u;
        /* Formula (1) p. 9: I_OUT = I_MAX * CL / 256. */
        double amps = en ? (BAND_AMPS[band] * (double)s->active[i] / 256.0) : 0.0;
        nh_tune(p, ELEMS[i], amps);
    }
}

static void reset_regs(nh_part *p, is31_state *s) {
    s->op_config = 0x00u;    /* Table 1 p. 8: SSD = 0 (software shutdown) */
    s->out_enable = 0x07u;   /* Table 3 p. 9: all 3 outputs enabled */
    s->current_band = 0x15u; /* Table 4 p. 9: 20 mA band on all 3 channels */
    for (int i = 0; i < 3; i++) {
        s->pending[i] = 0u;
        s->active[i] = 0u;
    }
    apply_outputs(p, s);
}

static void power(nh_part *p, void *st, bool on) {
    is31_state *s = st;
    *s = (is31_state){.powered = on};
    if (!on)
        return;
    reset_regs(p, s);
}

static void edge(nh_part *p, void *st, int pin, bool high) {
    is31_state *s = st;
    if (!s->powered || pin != PIN_SDB)
        return;
    if (!high)
        reset_regs(p, s);
    else
        apply_outputs(p, s);
}

static bool i2c_start(nh_part *p, void *st, int port, bool read) {
    is31_state *s = st;
    (void)port;
    if (!s->powered || !nh_level(p, PIN_SDB))
        return false;
    if (!read)
        s->pointed = false;
    return true;
}

static bool i2c_write(nh_part *p, void *st, int port, uint8_t byte) {
    is31_state *s = st;
    (void)port;
    if (!s->powered || !nh_level(p, PIN_SDB))
        return false;
    if (!s->pointed) {
        s->ptr = byte;
        s->pointed = true;
        return true;
    }
    uint8_t r = s->ptr++;
    switch (r) {
    case REG_OP_CONFIG:
        s->op_config = byte & 0x77u;
        if (byte & 0x70u)
            nh_note_once(p, "IS31FL3194 autonomous Pattern Mode (0x01[6:4]) is not modelled");
        apply_outputs(p, s);
        break;
    case REG_OUT_ENABLE:
        s->out_enable = byte & 0x07u;
        apply_outputs(p, s);
        break;
    case REG_CURRENT_BAND:
        s->current_band = byte & 0x3Fu;
        apply_outputs(p, s);
        break;
    case REG_OUT1_CL:
        s->pending[0] = byte;
        break;
    case REG_OUT2_CL:
        s->pending[1] = byte;
        break;
    case REG_OUT3_CL:
        s->pending[2] = byte;
        break;
    case REG_COLOR_UPDATE:
        if (byte == KEY_LATCH) {
            for (int i = 0; i < 3; i++)
                s->active[i] = s->pending[i];
            apply_outputs(p, s);
        }
        break;
    case REG_RESET:
        if (byte == KEY_LATCH)
            reset_regs(p, s);
        break;
    default:
        break;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *st, int port) {
    is31_state *s = st;
    (void)p;
    (void)port;
    uint8_t r = s->ptr++;
    if (r == REG_PRODUCT_ID)
        return 0xCEu;
    return 0x00u;
}

const nh_model is31fl3194_model = {
    .name = "is31fl3194",
    .state_size = sizeof(is31_state),
    .power = power,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
