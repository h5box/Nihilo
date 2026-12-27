/* Nuvoton NAU7802 after its datasheet, revision 1.7 of January 2012.
 *
 * Not in here, but reported to whoever asks for it: a crystal, the clock at DRDY, results that
 * begin by themselves on the bus, the strong pull-ups, the current that finds a broken sensor, the
 * extended common mode, the inverted amplifier.
 *
 * The datasheet does not tell how long a calibration takes, here it is six conversions, nor how
 * large the offset is that it takes away. */
#include "model/filter/filter.h"
#include "nh_math.h"
#include "nh_model.h"
#include "noise.h"
#include <math.h>
#include <string.h>

enum {
    PU_CTRL = 0x00,
    CTRL1 = 0x01,
    CTRL2 = 0x02,
    OCAL = 0x03,
    GCAL = 0x06,
    I2C_CONTROL = 0x11,
    RESULT = 0x12,
    ADC = 0x15,
    PGA = 0x1b,
    PGA_POWER = 0x1c,
    REVISION = 0x1f
};
enum { AVDDS = 0x80, OSCS = 0x40, CR = 0x20, CS = 0x10, PUR = 0x08, PUA = 0x04, PUD = 0x02, RR = 0x01 };
enum { CAL_ERR = 0x08, CALS = 0x04 };

#define FULL 8388608.0
#define STARTS (200 * NH_US)
#define SETTLES 6 /* conversions, page 22: "to stabilize all functions and to flush all data" */

typedef struct nau7802 {
    uint8_t own[0x20];
    uint8_t latched[2]; /* the lower bytes of the result whose highest was read */
    uint8_t reg;
    bool pointed;
    nh_time up, done, calibrated;
    uint64_t dice;
    filter filter;
} nau7802;

static nh_time period(const nau7802 *a) {
    static const int RATE[8] = {10, 20, 40, 80, 0, 0, 0, 320};
    int rate = RATE[a->own[CTRL2] >> 4 & 7];
    return NH_S / (rate ? rate : 10);
}

static void ask(nh_part *p, const nau7802 *a) {
    nh_time t = a->up < a->done ? a->up : a->done;
    nh_wake_at(p, t < a->calibrated ? t : a->calibrated);
}

static bool runs(const nau7802 *a) {
    return (a->own[PU_CTRL] & (CS | PUA | PUD | RR)) == (CS | PUA | PUD);
}

static void show(nh_part *p, const nau7802 *a) {
    bool ready = a->own[PU_CTRL] & CR;
    nh_drive(p, PIN_DRDY, ready == !(a->own[CTRL1] & 0x80) ? NH_HIGH : NH_LOW);
}

static void settle(nh_part *p, nau7802 *a) {
    a->own[PU_CTRL] &= (uint8_t)~CR;
    filter_clear(&a->filter);
    a->done = runs(a) ? nh_now(p) + SETTLES * period(a) : NH_NEVER;
    show(p, a);
}

static void reset(nh_part *p, nau7802 *a) {
    memset(a->own, 0, sizeof a->own);
    a->own[GCAL + 1] = a->own[GCAL + 8] = 0x80;
    a->own[REVISION] = 0x0f;
    a->up = a->done = a->calibrated = NH_NEVER;
    show(p, a);
}

/* Power and the regulator as PU_CTRL and CTRL1 want them. */
static void supply(nh_part *p, const nau7802 *a) {
    static const double VOLTS[8] = {4.5, 4.2, 3.9, 3.6, 3.3, 3.0, 2.7, 2.4};
    uint8_t c = a->own[PU_CTRL];
    bool on = (c & (PUA | PUD)) == (PUA | PUD), ldo = on && c & AVDDS;
    nh_tune(p, ELEM_LDO_VOLTS, VOLTS[a->own[CTRL1] >> 3 & 7]);
    nh_tune(p, ELEM_ON_VOLTS, ldo ? 1 : 0);
    nh_load(p, PIN_DVDD, on ? ldo ? 2.1e-3 : 2e-3 : 0.2e-6);
    nh_pull(p, PIN_SDIO, a->own[I2C_CONTROL] & 0x10 ? NH_Z : NH_HIGH);
    nh_pull(p, PIN_SCLK, a->own[I2C_CONTROL] & 0x10 ? NH_Z : NH_HIGH);
}

/* Effective bits at 10 results a second, page 11, for a reference of 3.3 V and of 4.5 V. */
static double bits(double reference, int gain) {
    static const double LOW[8] = {21.14, 21.11, 21.1, 21.03, 20.8, 20.41, 19.84, 19.16},
                        HIGH[8] = {22.29, 22.15, 22.01, 21.88, 21.39, 21.09, 20.42, 19.73};
    double share = fmin(fmax((reference - 3.3) / 1.2, 0), 1);
    return LOW[gain] + share * (HIGH[gain] - LOW[gain]);
}

/* The input as a share of full scale, before calibration; `through` the filter, or as it is now. */
static double measure(nh_part *p, nau7802 *a, bool shorted, bool through) {
    uint8_t special = a->own[I2C_CONTROL], pga = a->own[PGA];
    bool second = a->own[CTRL2] & 0x80, bypass = pga & 0x10;
    int gain = bypass ? 0 : a->own[CTRL1] & 7;
    double reference = nh_volts(p, PIN_REFP) - nh_volts(p, PIN_REFN), analog = nh_volts(p, PIN_AVDD_LDO);
    double plus = nh_volts(p, second ? PIN_VIN2P : PIN_VIN1P), minus = nh_volts(p, second ? PIN_VIN2N : PIN_VIN1N);
    if (analog < 2.35)
        nh_fault(p, "AVDD is at %.2f V: it needs 2.7 V, or its own regulator turned on", analog);
    if (reference < 1.5) {
        nh_fault(p, "REFP is %.2f V above REFN: it needs 1.5 V at least", reference);
        return 0;
    }
    double low = bypass ? -0.1 : 1.5, high = bypass ? analog + 0.1 : analog - 1.5;
    if (special & 2) {
        plus = 0.109 + 360e-6 * (nh_stimulus(p, STIM_TEMPERATURE) - 25);
        minus = 0;
        if (gain > 1)
            nh_fault(p, "the temperature is measured with a gain of 1 or 2, and it is %d", 1 << gain);
    } else if (shorted || special & 8) {
        plus = minus = 0;
    } else if ((gain >= 6 || bypass) && (fmin(plus, minus) < low || fmax(plus, minus) > high)) {
        nh_fault(p, "the inputs are at %.2f V and %.2f V: they have to be between %.2f V and %.2f V", plus, minus, low,
                 high);
    }
    double x = (plus - minus + nh_stimulus(p, STIM_OFFSET) * 1e-6) * (1 << gain) / (reference / 2);
    if (through)
        x = filter_step(&a->filter, SETTLES, x);
    double spread = 2 / nh_pow(2, bits(reference, gain)) * sqrt((double)NH_S / 10 / (double)period(a));
    return x + spread * noise(&a->dice) * nh_stimulus(p, STIM_NOISE);
}

static int32_t offset(const uint8_t *r) {
    return (int32_t)((uint32_t)r[0] << 24 | (uint32_t)r[1] << 16 | (uint32_t)r[2] << 8) / 256;
}

static void convert(nh_part *p, nau7802 *a) {
    const uint8_t *cal = a->own + (a->own[CTRL2] & 0x80 ? 7 : 0), *g = cal + GCAL;
    double gain = ((uint32_t)g[0] << 24 | (uint32_t)g[1] << 16 | (uint32_t)g[2] << 8 | g[3]) / FULL;
    double x = floor(gain * (measure(p, a, false, true) * FULL - offset(cal + OCAL)) + 0.5);
    int32_t code = (int32_t)fmin(fmax(x, -FULL), FULL - 1);
    /* What is below the noise says nothing of the voltage. How many steps that are is taken for a reference of 3 V. */
    int steps = a->own[PGA] & 0x10 ? 0 : a->own[CTRL1] & 7;
    double spread = 2 / nh_pow(2, bits(3, steps)) * sqrt((double)NH_S / 10 / (double)period(a));
    code = nh_converted_within(p, a->own[CTRL2] & 0x80 ? PIN_VIN2P : PIN_VIN1P, code, -(int32_t)FULL, (int32_t)FULL - 1,
                               spread * FULL * gain);
    a->own[RESULT] = (uint8_t)(code >> 16);
    a->own[RESULT + 1] = (uint8_t)(code >> 8);
    a->own[RESULT + 2] = (uint8_t)code;
    a->own[PU_CTRL] |= CR;
    a->done += period(a);
}

static void calibrate(nh_part *p, nau7802 *a) {
    uint8_t *cal = a->own + (a->own[CTRL2] & 0x80 ? 7 : 0), mode = a->own[CTRL2] & 3;
    /* 32 conversions in one: the datasheet promises 0.3 ppm for what is left. */
    double x = 0;
    for (int i = 0; i < 32; i++)
        x += measure(p, a, mode == 0, false) / 32;
    a->own[CTRL2] &= (uint8_t) ~(CALS | CAL_ERR);
    if (mode == 3) {
        double gain = 1 / (x - offset(cal + OCAL) / FULL);
        if (gain <= 0 || gain >= 256) {
            a->own[CTRL2] |= CAL_ERR;
            return;
        }
        uint32_t w = (uint32_t)fmin(gain * FULL, 4294967295.0);
        for (int i = 0; i < 4; i++)
            cal[GCAL + i] = (uint8_t)(w >> (24 - 8 * i));
        return;
    }
    int32_t w = (int32_t)lrint(fmin(fmax(x, -1), 1 - 1 / FULL) * FULL);
    for (int i = 0; i < 3; i++)
        cal[OCAL + i] = (uint8_t)(w >> (16 - 8 * i));
}

static void power(nh_part *p, void *state, bool on) {
    nau7802 *a = state;
    if (!on)
        return;
    reset(p, a);
    supply(p, a);
    ask(p, a);
}

static void wake(nh_part *p, void *state) {
    nau7802 *a = state;
    nh_time now = nh_now(p);
    if (now >= a->up) {
        a->own[PU_CTRL] |= PUR;
        a->up = NH_NEVER;
    }
    if (now >= a->calibrated) {
        calibrate(p, a);
        a->calibrated = NH_NEVER;
        settle(p, a);
    }
    if (now >= a->done) {
        convert(p, a);
        show(p, a);
    }
    ask(p, a);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    nau7802 *a = state;
    (void)p;
    (void)port;
    a->pointed = read;
    return true;
}

static void control(nh_part *p, nau7802 *a, uint8_t byte) {
    uint8_t before = a->own[PU_CTRL];
    if (byte & RR) {
        reset(p, a);
        a->own[PU_CTRL] = RR;
        supply(p, a);
        return;
    }
    a->own[PU_CTRL] = (uint8_t)((byte & ~(CR | PUR)) | (before & (CR | PUR)));
    if (byte & OSCS)
        nh_fault(p, "it is told to run from a crystal, and this model has only the oscillator inside");
    if (byte & PUA && !(byte & PUD))
        nh_fault(p, "PUA without PUD: the analog half needs the digital one");
    if (!(byte & PUD)) {
        a->own[PU_CTRL] &= (uint8_t)~PUR;
        a->up = NH_NEVER;
    } else if (!(before & PUD)) {
        a->up = nh_now(p) + STARTS;
    }
    if (!runs(a))
        a->done = NH_NEVER;
    else if ((before & (CS | PUA | PUD)) != (CS | PUA | PUD))
        settle(p, a);
    supply(p, a);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    nau7802 *a = state;
    (void)port;
    if (!a->pointed) {
        a->reg = byte & 0x7f;
        a->pointed = true;
        return true;
    }
    uint8_t reg = a->reg;
    a->reg = (a->reg + 1) & 0x7f;
    if (reg == PU_CTRL) {
        control(p, a, byte);
        ask(p, a);
        return true;
    }
    if (reg > PGA_POWER || (reg >= RESULT && reg < ADC) || (reg > ADC && reg < PGA)) {
        nh_fault(p, "register 0x%02x cannot be written", reg);
        return true;
    }
    if (a->own[PU_CTRL] & RR) {
        nh_fault(p, "register 0x%02x is written while RR holds it in reset", reg);
        return true;
    }
    uint8_t before = a->own[reg];
    if ((reg == CTRL1 && byte & 0x40) || (reg == I2C_CONTROL && byte & 0xe4) || (reg == PGA && byte & 0x88) ||
        (reg == ADC && byte & 0x8f))
        nh_fault(p, "0x%02x in register 0x%02x asks for something that this model does not have", byte, reg);
    if (reg == CTRL2) {
        int rate = byte >> 4 & 7;
        if (rate > 3 && rate < 7)
            nh_fault(p, "CRS is %d, and the datasheet knows 0 to 3 and 7", rate);
        if (a->calibrated != NH_NEVER)
            byte |= CALS;
        byte = (uint8_t)((byte & ~CAL_ERR) | (before & CAL_ERR));
    }
    a->own[reg] = byte;
    if (reg == CTRL2 && byte & CALS && a->calibrated == NH_NEVER) {
        if ((byte & 3) == 1)
            nh_fault(p, "CALMOD is 1, which is reserved");
        if (!runs(a))
            nh_note(p, "a calibration waits for conversions, and CS, PUA or PUD is 0");
        else
            a->calibrated = nh_now(p) + SETTLES * period(a);
    }
    if ((reg == CTRL1 && (byte ^ before) & 0x3f) || (reg == CTRL2 && (byte ^ before) & 0xf0) ||
        (reg == I2C_CONTROL && (byte ^ before) & 0x0a) || (reg == PGA && (byte ^ before) & 0x10))
        settle(p, a);
    supply(p, a);
    show(p, a);
    ask(p, a);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    nau7802 *a = state;
    (void)port;
    uint8_t reg = a->reg, byte = reg < sizeof a->own ? a->own[reg] : 0;
    a->reg = (a->reg + 1) & 0x7f;
    if (reg == RESULT) {
        a->latched[0] = a->own[RESULT + 1];
        a->latched[1] = a->own[RESULT + 2];
        a->own[PU_CTRL] &= (uint8_t)~CR;
        show(p, a);
    } else if (reg > RESULT && reg < ADC) {
        byte = a->latched[reg - RESULT - 1];
    }
    return byte;
}

const nh_model nau7802_model = {.name = "nau7802",
                                .state_size = sizeof(nau7802),
                                .power = power,
                                .wake = wake,
                                .i2c_start = i2c_start,
                                .i2c_write = i2c_write,
                                .i2c_read = i2c_read};
