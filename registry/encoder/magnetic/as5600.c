/* ams AS5600 after its datasheet, v1-02 (November 2015).
 *
 * Not in here, but reported to whoever asks for it: burning its memory, by register or by the OUT
 * pin, the watchdog and the magnitude. Not in here either: the fast filter and the hysteresis; the
 * angle is never later than the slow filter makes it. */
#include "magnet.h"

#define START (10 * NH_MS)
#define LIMIT 1.0 /* figure 12, on the whole circle */
/* The document allows 0.25 mm between the axes and does not say what they cost: an estimate from
 * what others of this kind lose. */
#define SLOPE (0.5 / 0.25)
#define WEAKEST 30.0 /* figure 11, mT */
#define STRONGEST 90.0
#define NOTHING 8.0
#define PWM_ALL 4351
#define PWM_HEAD 128
#define ANALOG_LOOK (150 * NH_US) /* it takes a sample so often */

enum {
    ZMCO = 0x00,
    ZPOS = 0x01,
    MPOS = 0x03,
    MANG = 0x05,
    CONF = 0x07,
    STATUS = 0x0b,
    RAW_ANGLE = 0x0c,
    ANGLE = 0x0e,
    AGC = 0x1a,
    MAGNITUDE = 0x1b,
    BURN = 0xff
};

typedef struct as5600 {
    magnet magnet;
    pulse pwm;
    nh_time ready_at, output_at;
    uint8_t own[CONF + 2];
    uint8_t at;
    bool addressed; /* the pointer has been written since the START */
    uint16_t held;  /* the word whose high byte was read last */
} as5600;

static unsigned word(const as5600 *a, int reg) {
    return (a->own[reg] & 15u) << 8 | a->own[reg + 1];
}
static unsigned power_mode(const as5600 *a) {
    return a->own[CONF + 1] & 3;
}

/* It sleeps between two looks in its modes of low power: figure 6. */
static double sleeps(nh_part *p, const as5600 *a) {
    static const nh_time EVERY[] = {0, 5 * NH_MS, 20 * NH_MS, 100 * NH_MS};
    nh_time every = EVERY[power_mode(a)];
    return every && nh_now(p) > a->ready_at ? (double)((nh_now(p) - a->ready_at) % every) / NH_S : 0;
}

/* Clockwise from above with DIR low. */
static unsigned raw_angle(nh_part *p, as5600 *a, bool noisy) {
    static const double SETTLES[] = {2.2e-3, 1.1e-3, 0.55e-3, 0.286e-3}, NOISE[] = {0.015, 0.021, 0.030, 0.043};
    int filter = power_mode(a) ? 0 : a->own[CONF] & 3;
    /* A steady turn is behind by half of what a step takes to settle: an estimate. */
    double turns = magnet_seen(p, &a->magnet, SETTLES[filter] / 2 + sleeps(p, a), LIMIT, SLOPE);
    if (noisy)
        turns += NOISE[filter] / 360 * magnet_noise(&a->magnet);
    return magnet_code(nh_level(p, PIN_DIR) ? turns : -turns, 12);
}

/* The part of the turn between start and stop, spread over all 4096 steps: figures 27 and 28. */
static unsigned scaled(const as5600 *a, unsigned raw) {
    unsigned from = word(a, ZPOS), range = word(a, MANG);
    if (!range)
        range = (word(a, MPOS) - from) & 4095;
    unsigned at = (raw - from) & 4095;
    if (!range)
        return at;
    if (at < range)
        return at * 4096 / range;
    return at - range < (4096 - range) / 2 ? 4095 : 0;
}

static bool magnet_there(nh_part *p) {
    return nh_stimulus(p, STIM_FIELD) >= NOTHING;
}

/* The gain is told in 256 steps at 5 V and in 128 at 3.3 V. That it falls in a straight line
 * between the weakest and the strongest field is an estimate. */
static uint8_t gain(nh_part *p) {
    double most = nh_volts(p, PIN_VDD5V) > 4 ? 255 : 128;
    double share = (STRONGEST - nh_stimulus(p, STIM_FIELD)) / (STRONGEST - WEAKEST);
    return (uint8_t)lrint(most * (share < 0 ? 0 : share > 1 ? 1 : share));
}

static void show_output(nh_part *p, as5600 *a) {
    static const double LOW[] = {0, 0.1}, HIGH[] = {1, 0.9};
    unsigned how = a->own[CONF + 1] >> 4 & 3;
    double supply = nh_volts(p, PIN_VDD5V);
    unsigned code = scaled(a, raw_angle(p, a, false));
    bool there = magnet_there(p);
    if (how < 2) {
        double share = LOW[how] + (HIGH[how] - LOW[how]) * code / 4095;
        nh_tune(p, ELEM_LEVEL_VOLTS, there ? supply * share : 0);
        a->output_at = a->magnet.hertz != 0 ? nh_now(p) + ANALOG_LOOK : NH_NEVER;
        return;
    }
    a->pwm.clock = 1 / (115.0 * (1 << (a->own[CONF + 1] >> 6)) * PWM_ALL);
    if (pulse_turns(p, &a->pwm, PWM_HEAD + code, PWM_ALL))
        nh_tune(p, ELEM_LEVEL_VOLTS, a->pwm.high && there ? supply : 0);
    a->output_at = a->pwm.next;
}

static void draw(nh_part *p, const as5600 *a) {
    static const double AMPS[] = {6.5e-3, 3.4e-3, 1.8e-3, 1.5e-3};
    nh_load(p, PIN_VDD5V, AMPS[power_mode(a)]);
}

static void go_on(nh_part *p, as5600 *a) {
    if (nh_now(p) < a->ready_at) {
        nh_wake_at(p, a->ready_at);
        return;
    }
    show_output(p, a);
    nh_wake_at(p, a->output_at);
}

/* ------------------------------------------------------------------------ I2C */

static bool exists(unsigned reg) {
    return reg <= CONF + 1 || (reg >= STATUS && reg <= ANGLE + 1) || (reg >= AGC && reg <= MAGNITUDE + 1) ||
           reg == BURN;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    as5600 *a = state;
    (void)port;
    a->addressed = read;
    return nh_now(p) >= a->ready_at;
}

static void check_range(nh_part *p, const as5600 *a) {
    unsigned range = word(a, MANG);
    if (!range)
        range = (word(a, MPOS) - word(a, ZPOS)) & 4095;
    if (range && range < 205)
        nh_fault(p, "a range of %.1f degrees between start and stop: it has to be more than 18", range * 360 / 4096.0);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    as5600 *a = state;
    (void)port;
    if (!a->addressed) {
        a->addressed = true;
        a->at = byte;
        return exists(byte);
    }
    unsigned reg = a->at++;
    if (reg == BURN) {
        nh_fault(p, "0x%02x in register 0xff burns or loads the memory for good: this model does not have it", byte);
        return true;
    }
    if (reg < ZPOS || reg > CONF + 1) {
        if (exists(reg))
            nh_fault(p, "register 0x%02x cannot be written", reg);
        return exists(reg);
    }
    a->own[reg] = byte;
    if (reg == CONF && byte & 1 << 5)
        nh_fault(p, "the watchdog that goes to sleep after a minute is not in this model: it stays awake");
    /* Start and stop are two words: the start alone says nothing about the range. */
    if (reg == MPOS + 1 || reg == MANG + 1)
        check_range(p, a);
    draw(p, a);
    go_on(p, a);
    return true;
}

/* Words are held while their second byte is read, and their high byte comes round again. */
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    as5600 *a = state;
    (void)port;
    unsigned reg = a->at++;
    if (reg <= CONF + 1)
        return a->own[reg];
    switch (reg) {
    case STATUS: {
        double field = nh_stimulus(p, STIM_FIELD);
        return (uint8_t)(magnet_there(p) << 5 | (field < WEAKEST) << 4 | (field > STRONGEST) << 3);
    }
    case RAW_ANGLE:
        a->held = (uint16_t)raw_angle(p, a, true);
        return (uint8_t)(a->held >> 8);
    case ANGLE:
        a->held = (uint16_t)scaled(a, raw_angle(p, a, true));
        return (uint8_t)(a->held >> 8);
    case AGC:
        return gain(p);
    case MAGNITUDE:
        nh_fault(p, "the program reads the magnitude, which is not in this model: it reads 0");
        a->held = 0;
        return 0;
    case RAW_ANGLE + 1:
    case ANGLE + 1:
    case MAGNITUDE + 1:
        a->at = (uint8_t)(reg - 1);
        return (uint8_t)a->held;
    default:
        return 0;
    }
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    as5600 *a = state;
    if (!on)
        return;
    *a = (as5600){.ready_at = nh_now(p) + START};
    magnet_start(p, &a->magnet);
    nh_pull(p, PIN_PGO, NH_HIGH);
    draw(p, a);
    nh_wake_at(p, a->ready_at);
}

static void wake(nh_part *p, void *state) {
    as5600 *a = state;
    if (nh_now(p) == a->ready_at) {
        double supply = nh_volts(p, PIN_VDD5V), inside = nh_volts(p, PIN_VDD3V3);
        if (supply < 4.5 && supply - inside > 0.2)
            nh_fault(
                p, "%.1f V at VDD5V are too little for the regulator inside: tie VDD3V3 to VDD5V at 3.3 V, or give 5 V",
                supply);
    }
    go_on(p, a);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_DIR)
        go_on(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    as5600 *a = state;
    magnet_stimulus(p, &a->magnet, index, value);
    go_on(p, a);
}

const nh_model as5600_model = {
    .name = "as5600",
    .state_size = sizeof(as5600),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
