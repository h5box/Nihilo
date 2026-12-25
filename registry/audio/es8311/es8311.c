/* Everest Semiconductor ES8311 mono audio CODEC behavioral model (Rev. 7.0 & User Guide Rev. 1.11).
 *
 * Models I2C register map (address 0x18 if CE=0, 0x19 if CE=1), VMID/ADCVREF/DACVREF bias startup
 * with short-to-ground checking, 24-bit I2S mono ADC tone generation scaled by PGA gain (0x14) and
 * ADC digital volume (0x17), and 24-bit I2S DAC playback driving OUTP/OUTN scaled by DAC volume (0x32). */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_LAST 0xff
#define REGMAP_WRAP 0x00
#include "model/regmap/regmap.h"

#include <math.h>

#define TURN 6.283185307179586
#define FULL24 8388607.0

enum {
    REG_RESET = 0x00,
    REG_CLK1 = 0x01,
    REG_SDP_IN = 0x09,
    REG_SDP_OUT = 0x0a,
    REG_SYS_0D = 0x0d,
    REG_SYS_0E = 0x0e,
    REG_SYS_12 = 0x12,
    REG_SYS_13 = 0x13,
    REG_SYS_14 = 0x14,
    REG_ADC_VOL = 0x17,
    REG_DAC_31 = 0x31,
    REG_DAC_VOL = 0x32,
};

typedef struct chip {
    regmap map;
    double phase;
    bool analog_on;
    bool ref_checked;
    nh_time check_at;
    double dac_peak;
} chip;

static double db_to_lin(double db) {
    return pow(10.0, db / 20.0);
}

static bool adc_active(nh_part *p, const chip *c) {
    uint8_t r00 = (uint8_t)regmap_get(p, &c->map, REG_RESET);
    uint8_t r01 = (uint8_t)regmap_get(p, &c->map, REG_CLK1);
    uint8_t r0a = (uint8_t)regmap_get(p, &c->map, REG_SDP_OUT);
    uint8_t r0e = (uint8_t)regmap_get(p, &c->map, REG_SYS_0E);
    /* CSM_ON (0x00 bit 7), ADC clock on (0x01 bit 3), SDP_OUT unmuted (0x0A bit 6 = 0), ADC powered (0x0E bit 5 = 0).
     */
    return (r00 & 0x80u) && (r01 & 0x08u) && !(r0a & 0x40u) && !(r0e & 0x20u);
}

static bool dac_active(nh_part *p, const chip *c) {
    uint8_t r00 = (uint8_t)regmap_get(p, &c->map, REG_RESET);
    uint8_t r01 = (uint8_t)regmap_get(p, &c->map, REG_CLK1);
    uint8_t r09 = (uint8_t)regmap_get(p, &c->map, REG_SDP_IN);
    uint8_t r12 = (uint8_t)regmap_get(p, &c->map, REG_SYS_12);
    uint8_t r31 = (uint8_t)regmap_get(p, &c->map, REG_DAC_31);
    return (r00 & 0x80u) && (r01 & 0x04u) && !(r09 & 0x40u) && !(r12 & 0x02u) && !(r31 & 0x60u);
}

static void update_analog(nh_part *p, chip *c) {
    uint8_t r00 = (uint8_t)regmap_get(p, &c->map, REG_RESET);
    uint8_t r0d = (uint8_t)regmap_get(p, &c->map, REG_SYS_0D);
    uint8_t r13 = (uint8_t)regmap_get(p, &c->map, REG_SYS_13);
    /* Normal analog startup clears PDN_ANA (0x0D bit 7) and enables VMID (bits 1:0 != 0) with CSM_ON (0x00 bit 7). */
    bool on = (r00 & 0x80u) && !(r0d & 0x80u) && (r0d & 0x03u) != 0;
    double avdd = nh_volts(p, PIN_AVDD);
    double vmid = on ? 0.5 * avdd : 0.0;
    nh_tune(p, ELEM_VMID_SRC_VOLTS, vmid);
    nh_tune(p, ELEM_ADCREF_SRC_VOLTS, vmid);
    nh_tune(p, ELEM_DACREF_SRC_VOLTS, vmid);
    bool hp_on = on && (r13 & 0x10u) != 0;
    if (!hp_on) {
        nh_tune(p, ELEM_OUTP_DRV_VOLTS, 0.0);
        nh_tune(p, ELEM_OUTN_DRV_VOLTS, 0.0);
    } else if (!dac_active(p, c)) {
        nh_tune(p, ELEM_OUTP_DRV_VOLTS, vmid);
        nh_tune(p, ELEM_OUTN_DRV_VOLTS, vmid);
    }
    nh_load(p, PIN_AVDD, on ? 8e-3 : 10e-6);
    if (on && !c->analog_on) {
        c->ref_checked = false;
        c->check_at = nh_now(p) + 2 * NH_MS;
        nh_wake_at(p, c->check_at);
    }
    c->analog_on = on;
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
    if (address == REG_RESET && (value & 0x1fu) == 0x1fu && !(value & 0x80u)) {
        regmap_reset(p, &c->map, REG_RESET);
        c->dac_peak = 0.0;
    }
    update_analog(p, c);
}

static void check_addr_pin(nh_part *p) {
    if (nh_level(p, PIN_CE))
        nh_fault(p, "ES8311 CE is high (address 0x19); this model answers only at address 0x18 (CE=0)");
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){.check_at = NH_NEVER};
    regmap_reset(p, &c->map, REG_RESET);
    check_addr_pin(p);
    update_analog(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->analog_on && !c->ref_checked && c->check_at <= nh_now(p)) {
        c->ref_checked = true;
        c->check_at = NH_NEVER;
        double avdd = nh_volts(p, PIN_AVDD);
        double vmid = nh_volts(p, PIN_VMID);
        if (avdd >= 1.65 && vmid < 0.25 * avdd)
            nh_fault(p, "ES8311 VMID is %.2f V (expected %.2f V): decouple VMID with 1 uF to AGND, do not short it",
                     vmid, 0.5 * avdd);
    }
    nh_wake_at(p, c->check_at);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state;
    if (pin == PIN_CE && high)
        check_addr_pin(p);
}

static unsigned sound(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]) {
    chip *c = state;
    (void)port;
    double seconds = 2.0 * (double)in->bits * (double)in->bit_ps * 1e-12;
    double fs = seconds > 0.0 ? 1.0 / seconds : 0.0;
    if (fs < 7500.0 || fs > 100000.0)
        return 0;

    /* DAC playback: reflect audio sample amplitude on differential OUTP/OUTN when enabled. */
    uint8_t r13 = (uint8_t)regmap_get(p, &c->map, REG_SYS_13);
    if (c->analog_on && (r13 & 0x10u) && dac_active(p, c) && in->length >= 4) {
        int32_t s_l = (int32_t)((uint32_t)in->data[0] | ((uint32_t)in->data[1] << 8) | ((uint32_t)in->data[2] << 16) |
                                ((uint32_t)in->data[3] << 24));
        double norm = (double)(s_l >> 8) / FULL24;
        uint8_t dv = (uint8_t)regmap_get(p, &c->map, REG_DAC_VOL);
        double gain = dv == 0 ? 0.0 : db_to_lin(((double)dv - 191.0) * 0.5);
        double avdd = nh_volts(p, PIN_AVDD);
        double vmid = 0.5 * avdd;
        double swing = fmax(-0.4 * avdd, fmin(0.4 * avdd, norm * gain * 0.4 * avdd));
        nh_tune(p, ELEM_OUTP_DRV_VOLTS, vmid + swing);
        nh_tune(p, ELEM_OUTN_DRV_VOLTS, vmid - swing);
    }

    if (!c->analog_on || !adc_active(p, c))
        return 0;

    double spl = nh_stimulus(p, STIM_MIC_LEVEL);
    double f = nh_stimulus(p, STIM_MIC_HERTZ);
    c->phase += f * seconds;
    c->phase -= floor(c->phase);
    uint8_t pga_code = (uint8_t)(regmap_get(p, &c->map, REG_SYS_14) & 0x0fu);
    double pga_db = (pga_code <= 10 ? (double)pga_code : 10.0) * 3.0;
    uint8_t av = (uint8_t)regmap_get(p, &c->map, REG_ADC_VOL);
    double vol_db = av == 0 ? -95.5 : ((double)av - 191.0) * 0.5;
    double amp = spl <= 0.1 || av == 0 ? 0.0 : db_to_lin(-26.0 + (spl - 94.0) + pga_db + vol_db);
    double val = FULL24 * amp * sin(TURN * c->phase);
    if (val > FULL24)
        val = FULL24;
    if (val < -FULL24 - 1.0)
        val = -FULL24 - 1.0;
    uint32_t word = (uint32_t)(int32_t)lround(val) << 8;
    out[0] = word;
    out[1] = word;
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

const nh_model es8311_model = {
    .name = "es8311",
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
