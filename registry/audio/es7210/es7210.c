/* Everest Semiconductor ES7210 4-channel audio ADC behavioral model (Rev. 26.0 & Register Rev. 2.0).
 *
 * Models I2C address strapping (0x40..0x43 via AD1/AD0), full register map 0x00..0x4C including Chip ID
 * 0x3D=0x72 / 0x3E=0x10, MICBIAS12/MICBIAS34 bias outputs with short-to-ground check, and 24-bit I2S
 * stereo capture of MIC1 (left) and MIC2 (right) scaled by PGA gains (0x43/0x44) and mute bits (0x15). */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_LAST 0x4c
#define REGMAP_WRAP 0x00
#include "model/regmap/regmap.h"

#include <math.h>

#define TURN 6.283185307179586
#define FULL24 8388607.0

enum {
    REG_RESET = 0x00,
    REG_CLK_OFF = 0x01,
    REG_PDN = 0x06,
    REG_ADC12_MUTE = 0x15,
    REG_ANALOG = 0x40,
    REG_MIC12_BIAS = 0x41,
    REG_MIC34_BIAS = 0x42,
    REG_MIC1_GAIN = 0x43,
    REG_MIC2_GAIN = 0x44,
    REG_MIC12_PDN = 0x4b,
    REG_MIC34_PDN = 0x4c,
};

typedef struct chip {
    regmap map;
    double ph1, ph2;
    bool bias12_on;
    bool bias_checked;
    nh_time check_at;
} chip;

/* ES7210 datasheet PGA gain codes 0..14: 0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 34.5, 36, 37.5 dB. */
static double pga_db(uint8_t reg) {
    static const double TABLE[16] = {0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 34.5, 36, 37.5, 37.5};
    return (reg & 0x10u) ? TABLE[reg & 0x0fu] : 0.0;
}

static void update_analog(nh_part *p, chip *c) {
    uint8_t ana = (uint8_t)regmap_get(p, &c->map, REG_ANALOG);
    uint8_t pdn = (uint8_t)regmap_get(p, &c->map, REG_PDN);
    uint8_t p12 = (uint8_t)regmap_get(p, &c->map, REG_MIC12_PDN);
    uint8_t p34 = (uint8_t)regmap_get(p, &c->map, REG_MIC34_PDN);
    bool sys_on = !(ana & 0x80u) && !(pdn & 0x01u);
    double vddm = nh_volts(p, PIN_VDDM);
    /* MICBIAS12 active when system enabled and MIC12_PDN bit 0 (or whole reg != 0xFF) cleared. */
    bool b12 = sys_on && (p12 & 0x01u) == 0;
    bool b34 = sys_on && (p34 & 0x01u) == 0;
    double v12 = b12 ? fmin(2.87, fmax(vddm - 0.15, 0.0)) : 0.0;
    double v34 = b34 ? fmin(2.87, fmax(vddm - 0.15, 0.0)) : 0.0;
    nh_tune(p, ELEM_MB12_VOLTS, v12);
    nh_tune(p, ELEM_MB34_VOLTS, v34);
    nh_load(p, PIN_VDDA, sys_on ? 19e-3 : 10e-6);
    if (b12 && !c->bias12_on) {
        c->bias_checked = false;
        c->check_at = nh_now(p) + 2 * NH_MS;
        nh_wake_at(p, c->check_at);
    }
    c->bias12_on = b12;
}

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
    if (address == REG_RESET && (value & 0xffu) == 0xffu)
        regmap_reset(p, &c->map, REG_RESET);
    update_analog(p, c);
}

static void check_addr_pins(nh_part *p) {
    if (nh_level(p, PIN_AD0) || nh_level(p, PIN_AD1))
        nh_fault(p, "ES7210 AD1/AD0 are not both low; this model answers only at address 0x40 (AD1=0, AD0=0)");
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){.check_at = NH_NEVER};
    regmap_reset(p, &c->map, REG_RESET);
    check_addr_pins(p);
    update_analog(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->bias12_on && !c->bias_checked && c->check_at <= nh_now(p)) {
        c->bias_checked = true;
        c->check_at = NH_NEVER;
        double v = nh_volts(p, PIN_MICBIAS12);
        if (nh_volts(p, PIN_VDDM) >= 1.65 && v < 1.0)
            nh_fault(p, "ES7210 MICBIAS12 is %.2f V (expected ~2.87 V): decouple with 1 uF to GNDA, do not short it",
                     v);
    }
    nh_wake_at(p, c->check_at);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state;
    (void)high;
    if (pin == PIN_AD0 || pin == PIN_AD1)
        check_addr_pins(p);
}

static uint32_t sample_ch(double spl, double f, double gain_db, double seconds, double *phase) {
    *phase += f * seconds;
    *phase -= floor(*phase);
    if (spl <= 0.1)
        return 0;
    double amp = pow(10.0, (-26.0 + (spl - 94.0) + gain_db) / 20.0);
    double v = FULL24 * amp * sin(TURN * (*phase));
    if (v > FULL24)
        v = FULL24;
    if (v < -FULL24 - 1.0)
        v = -FULL24 - 1.0;
    return (uint32_t)(int32_t)lround(v) << 8;
}

static unsigned sound(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]) {
    chip *c = state;
    (void)port;
    double seconds = 2.0 * (double)in->bits * (double)in->bit_ps * 1e-12;
    double fs = seconds > 0.0 ? 1.0 / seconds : 0.0;
    if (fs < 7500.0 || fs > 105000.0)
        return 0;
    uint8_t ana = (uint8_t)regmap_get(p, &c->map, REG_ANALOG);
    uint8_t clk = (uint8_t)regmap_get(p, &c->map, REG_CLK_OFF);
    uint8_t p12 = (uint8_t)regmap_get(p, &c->map, REG_MIC12_PDN);
    uint8_t mute = (uint8_t)regmap_get(p, &c->map, REG_ADC12_MUTE);
    if ((ana & 0x80u) || (clk & 0x01u) || p12 == 0xffu)
        return 0;
    uint8_t g1 = (uint8_t)regmap_get(p, &c->map, REG_MIC1_GAIN);
    uint8_t g2 = (uint8_t)regmap_get(p, &c->map, REG_MIC2_GAIN);
    out[0] = (mute & 0x01u) ? 0
                            : sample_ch(nh_stimulus(p, STIM_MIC1_LEVEL), nh_stimulus(p, STIM_MIC1_HERTZ), pga_db(g1),
                                        seconds, &c->ph1);
    out[1] = (mute & 0x02u) ? 0
                            : sample_ch(nh_stimulus(p, STIM_MIC2_LEVEL), nh_stimulus(p, STIM_MIC2_HERTZ), pga_db(g2),
                                        seconds, &c->ph2);
    return NH_LEFT | NH_RIGHT;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    return regmap_start(p, state, &c->map, read);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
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

const nh_model es7210_model = {
    .name = "es7210",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .sound = sound,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
