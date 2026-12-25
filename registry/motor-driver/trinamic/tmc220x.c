/* Trinamic TMC2208 (datasheet revision 1.02) and TMC2209 (revision 1.03). The file of each part has
 * what is its own and includes this one.
 *
 * The clock is the inner one of 12 MHz. What the chip does between two choppings is worked out when
 * the next one is due.
 *
 * Not in here: a clock at CLK, writing to the OTP memory, CoolStep, the tuning of PWM_GRAD while the
 * motor runs, the temperature flags, the flags for an open load, the filter for uneven steps. */
#include "nh_math.h"
#include "tmc_chop.h"
#include "tmc_wire.h"

#define CLOCKS(n) ((nh_time)(n) * NH_S / 12000000)
#define STANDS CLOCKS(1 << 20) /* so long without a step */
#define COMPARATOR 0.02        /* ohms between the sense pin and the comparator */

enum {
    GCONF = 0x00,
    GSTAT = 0x01,
    IFCNT = 0x02,
    SLAVECONF = 0x03,
    OTP_READ = 0x05,
    IOIN = 0x06,
    FACTORY_CONF = 0x07,
    IHOLD_IRUN = 0x10,
    TPOWERDOWN = 0x11,
    TSTEP = 0x12,
    TPWMTHRS = 0x13,
    TCOOLTHRS = 0x14,
    VACTUAL = 0x22,
    SGTHRS = 0x40,
    SG_RESULT = 0x41,
    COOLCONF = 0x42,
    MSCNT = 0x6a,
    MSCURACT = 0x6b,
    CHOPCONF = 0x6c,
    DRV_STATUS = 0x6f,
    PWMCONF = 0x70,
    PWM_SCALE = 0x71,
    PWM_AUTO = 0x72,
};

static const chopper CHOPPERS[2] = {
    {{{ELEM_HA1_CLOSED, ELEM_LA1_CLOSED, PIN_OA1}, {ELEM_HA2_CLOSED, ELEM_LA2_CLOSED, PIN_OA2}},
     PIN_VS,
     PIN_BRA,
     2.5,
     2,
     SHORT_TIME,
     0,
     0},
    {{{ELEM_HB1_CLOSED, ELEM_LB1_CLOSED, PIN_OB1}, {ELEM_HB2_CLOSED, ELEM_LB2_CLOSED, PIN_OB2}},
     PIN_VS,
     PIN_BRB,
     2.5,
     2,
     SHORT_TIME,
     0,
     0},
};

typedef struct chip {
    coil c[2];
    wire w;
    uint32_t gconf, currents, chopconf, pwmconf, tpowerdown, tpwmthrs, tcoolthrs, sgthrs, coolconf, factory;
    int32_t vactual;
    uint8_t gstat, ifcnt, reply;
    bool live, on, spreads, moved, told;
    int from, to;             /* places in the 1024 of the sine: the last step goes from one to the other */
    int size;                 /* of a step */
    nh_time stepped, period;  /* the last step, and the time between it and the one before; 0: unknown */
    double automatic, offset; /* of the voltage chopper: PWM_SCALE_AUTO and PWM_OFS_AUTO */
    flying flying;
    ignored ignored;
} chip;

static uint32_t bits(uint32_t value, int low, int count) {
    return value >> low & ((1u << count) - 1);
}

static nh_time still(nh_part *p, const chip *s) {
    return s->vactual ? 0 : nh_now(p) - s->stepped;
}

/* The place in the sine table now. MicroPlyer walks from step to step in the time of the last one. */
static int place(nh_part *p, const chip *s) {
    if (s->vactual) {
        double turns = (double)s->vactual * 12e6 / 2 / (1 << 23) * s->size * (double)(nh_now(p) - s->stepped) / NH_S;
        return (int)((int64_t)floor((s->gconf & 8 ? -turns : turns) + s->to) & 1023);
    }
    double share = 1;
    if (s->period && bits(s->chopconf, 28, 1))
        share = fmin((double)(nh_now(p) - s->stepped) / (double)s->period, 1);
    return (s->from + (int)((s->to - s->from) * share) + 4096) & 1023;
}

static double wave(int place, int which) {
    return 248 * nh_sin(2 * 3.14159265358979 * (place + 0.5 + (which ? 256 : 0)) / 1024);
}

static uint32_t tstep(nh_part *p, const chip *s) {
    if (s->vactual)
        return (uint32_t)fmin((1 << 24) / fabs((double)s->vactual) / s->size, 0xfffff);
    if (!s->period || still(p, s) >= STANDS)
        return 0xfffff;
    nh_time last = s->period > still(p, s) ? s->period : still(p, s);
    return (uint32_t)fmin((double)last / (double)CLOCKS(1) / s->size, 0xfffff);
}

static bool rests(nh_part *p, const chip *s) {
    return s->gconf & 0x40 || !nh_level(p, PIN_PDN_UART) || s->w.state != IDLE;
}

/* CS_ACTUAL: IRUN, and a while after the last step one less at a time down to IHOLD. */
static int scale(nh_part *p, const chip *s) {
    int run = (int)bits(s->currents, 8, 5), hold = (int)bits(s->currents, 0, 5), slow = (int)bits(s->currents, 16, 4);
    nh_time stands = still(p, s), after = STANDS + s->tpowerdown * CLOCKS(1 << 18);
    if (stands < after || !rests(p, s))
        return run;
    if (!slow)
        return hold;
    int steps = (int)((stands - after) / (slow * CLOCKS(1 << 18)));
    return run > hold ? (run - steps > hold ? run - steps : hold) : hold;
}

/* Volts at the comparator for full current. */
static double full_scale(nh_part *p, const chip *s) {
    double analog = s->gconf & 1 ? fmin(nh_volts(p, PIN_VREF) / 2.5, 1) : 1;
    return (bits(s->chopconf, 17, 1) ? 0.180 : 0.325) * fmax(analog, 1e-3);
}

/* The current through the coil from output 1 to output 2, as a share of the full one. */
static double measure(nh_part *p, const chip *s, int which) {
    const chopper *k = &CHOPPERS[which];
    const coil *c = &s->c[which];
    double amps = coil_amps(p, k, c, nh_param(p, PARAM_LOW_OHMS)), sign = c->is[0] == HIGH ? 1 : -1;
    if (s->gconf & 2) {
        double wanted = 3000 * fmax(nh_volts(p, PIN_VREF), 0) / 450 * (bits(s->chopconf, 17, 1) ? 0.55 : 1);
        return sign * amps / fmax(wanted, 0.01);
    }
    return sign * (nh_volts(p, k->sense) + COMPARATOR * amps) / full_scale(p, s);
}

static bool spreads(nh_part *p, const chip *s) {
    bool always = (s->gconf >> 2 & 1) != SPREADS(p);
    return always || (s->tpwmthrs && tstep(p, s) < s->tpwmthrs);
}

/* uv_cp: the driver is off, DIAG is high, and the bit in GSTAT is there as long as that. */
static bool unpumped(const chip *s) {
    return s->flying.at == FLYING_DONE && !s->flying.good;
}

static void show(nh_part *p, const chip *s, bool on) {
    uint32_t t = tstep(p, s);
    bool stalls = STALLS && s->tcoolthrs >= t && t > s->tpwmthrs && !s->spreads && LOAD(p) <= 2 * s->sgthrs;
    bool failed = s->c[0].shorted || s->c[1].shorted;
    nh_drive(p, PIN_DIAG, unpumped(s) || (on && (failed || stalls)) ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_INDEX, place(p, s) < (s->size > 1 ? s->size : 1) ? NH_HIGH : NH_LOW);
}

static int step_size(nh_part *p, const chip *s) {
    static const uint8_t PINS[4] = MICROSTEPS;
    if (s->gconf & 0x80)
        return bits(s->chopconf, 24, 4) > 8 ? 1 : 256 >> (8 - bits(s->chopconf, 24, 4));
    return 256 / PINS[nh_level(p, PIN_MS2) << 1 | nh_level(p, PIN_MS1)];
}

static nh_time stealth(nh_part *p, chip *s) {
    static const int PERIODS[4] = {1024, 683, 512, 410};
    static const int BLANKS[4] = {16, 24, 32, 40};
    nh_time period = CLOCKS(PERIODS[bits(s->pwmconf, 16, 2)]) / 2, next = NH_NEVER;
    int at = place(p, s), cs = scale(p, s);
    double feed = s->offset * (cs + 1) / 32 + bits(s->pwmconf, 8, 8) * 256.0 / tstep(p, s);
    double sum = fmin(fmax(feed + s->automatic, 0), 255);
    int leads = fabs(wave(at, 0)) > fabs(wave(at, 1)) ? 0 : 1;
    for (int i = 0; i < 2; i++) {
        double measured = -1e9, duty = sum / 255 * wave(at, i) / 248;
        next = earlier(next, coil_stealth(p, &CHOPPERS[i], &s->c[i], duty, measure(p, s, i) * s->c[i].sign, period,
                                          CLOCKS(BLANKS[bits(s->chopconf, 15, 2)]), &measured));
        if (i != leads || measured < -1e6 || !bits(s->pwmconf, 18, 1))
            continue;
        /* Where the regulator stands still, 128 periods or more let it settle: a 32nd of the largest change for
         * the whole error is this model's own number. */
        double wanted = fabs(wave(at, i)) / 248 * (cs + 1) / 32, most = bits(s->pwmconf, 24, 4) / 2.0;
        double change = most / 32 * fmin(fmax((wanted - measured) / wanted, -1), 1);
        bool tunes = still(p, s) >= STANDS && cs == (int)bits(s->currents, 8, 5);
        if (tunes) {
            s->offset = fmin(fmax(s->offset + change + s->automatic / 128, 0), 255);
            s->automatic -= s->automatic / 128;
        } else {
            s->automatic = fmin(fmax(s->automatic + change, -255), 255);
        }
    }
    return next;
}

static nh_time spread_out(nh_part *p, chip *s) {
    static const int BLANKS[4] = {16, 24, 32, 40};
    int end = (int)bits(s->chopconf, 7, 4) - 3, start = end + (int)bits(s->chopconf, 4, 3) + 1;
    spread how = {.off = CLOCKS(24 + 32 * bits(s->chopconf, 0, 4)),
                  .blank = CLOCKS(BLANKS[bits(s->chopconf, 15, 2)]),
                  .sink = CLOCKS(16),
                  .start = start / 512.0,
                  .end = end / 512.0,
                  .step = 1 / 512.0};
    nh_time next = NH_NEVER;
    int at = place(p, s), cs = scale(p, s);
    for (int i = 0; i < 2; i++) {
        double target = wave(at, i) / 248 * (cs + 1) / 32;
        double share = measure(p, s, i) * (target < 0 ? -1 : 1);
        next = earlier(next, coil_spread(p, &CHOPPERS[i], &s->c[i], target, share, &how));
    }
    return next;
}

/* The two bits for a current of nothing: let the coil go, or join its ends. */
static bool freed(nh_part *p, chip *s) {
    uint32_t how = bits(s->pwmconf, 20, 2);
    if (s->spreads || !how || bits(s->currents, 0, 5) || scale(p, s) || still(p, s) < STANDS)
        return false;
    for (int i = 0; i < 2; i++) {
        uint8_t is = how == 1 ? OFF : how == 2 ? LOW : HIGH;
        coil_set(p, &CHOPPERS[i], &s->c[i], is, is);
    }
    return true;
}

static void reset(nh_part *p, chip *s) {
    *s = (chip){.live = true,
                .gconf = 0x101,
                .currents = 1 << 16 | 31 << 8 | 16,
                .chopconf = 0x10000053,
                .pwmconf = 0xc80d0e24,
                .tpowerdown = 20,
                .factory = 16, /* the clock's trim differs from chip to chip */
                .gstat = 1,
                .offset = 36,
                .stepped = nh_now(p)};
    s->w.wait = 8;
    s->w.address = ADDRESS(p);
    s->size = step_size(p, s);
    s->from = s->to = s->size / 2;
    for (int i = 0; i < 2; i++)
        coil_off(p, &CHOPPERS[i], &s->c[i]);
    nh_load(p, PIN_VS, 7e-3);
    nh_load(p, PIN_VCC_IO, 15e-6);
    nh_drive(p, PIN_PDN_UART, NH_Z);
    nh_tune(p, ELEM_FIVE_VOLTS, 5);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    flying_begin(p, &s->flying, ELEM_LIFT_VOLTS);
    nh_tune(p, ELEM_REF_VOLTS, 2.5);
}

/* Without VCC_IO the chip is in reset, and its transistors are open. */
static bool alive(nh_part *p, chip *s) {
    double volts = nh_volts(p, PIN_VCC_IO);
    if (volts > 2.55 && !s->live) {
        reset(p, s);
    } else if (volts < 2.25 && s->live) {
        for (int i = 0; i < 2; i++)
            coil_off(p, &CHOPPERS[i], &s->c[i]);
        flying_end(p, &s->flying, ELEM_LIFT_VOLTS);
        s->live = false;
    }
    if (!s->live)
        nh_wake_at(p, nh_now(p) + 100 * NH_US);
    return s->live;
}

static void go_on(nh_part *p, chip *s) {
    if (!alive(p, s))
        return;
    nh_time next = wire_step(p, &s->w, PIN_PDN_UART, PORT_WIRE, s);
    if (s->flying.at != FLYING_DONE) {
        next = earlier(next, flying_look(p, &s->flying, ELEM_LIFT_VOLTS, PIN_CPO, "CPI and CPO"));
        if (s->flying.good)
            nh_tune(p, ELEM_PUMP_VOLTS, 4.78);
    }
    bool on = s->flying.good && !nh_level(p, PIN_ENN) && bits(s->chopconf, 0, 4) && !ASLEEP(p);
    bool how = spreads(p, s);
    if (!on || how != s->spreads) {
        if (s->on)
            for (int i = 0; i < 2; i++)
                coil_off(p, &CHOPPERS[i], &s->c[i]);
        s->spreads = how;
    }
    if (on != s->on)
        nh_load(p, PIN_VS, on ? 7.5e-3 : 7e-3);
    s->on = on;
    if (on && freed(p, s))
        next = earlier(next, nh_now(p) + NH_MS);
    else if (on)
        next = earlier(next, how ? spread_out(p, s) : stealth(p, s));
    if (s->c[0].shorted || s->c[1].shorted)
        s->gstat |= 2;
    show(p, s, on);
    nh_wake_at(p, earlier(next, ignored_steps(p, &s->ignored, WHY)));
}

static void step(nh_part *p, chip *s) {
    nh_time now = nh_now(p);
    int size = step_size(p, s), first = size / 2, from = s->to - first + 4096;
    bool forward = nh_level(p, PIN_DIR) == (s->gconf >> 3 & 1);
    s->from = place(p, s);
    s->to = ((forward ? from / size + 1 : (from + size - 1) / size - 1) * size + first) & 1023;
    if (forward && s->to < s->from)
        s->from -= 1024;
    if (!forward && s->to > s->from)
        s->from += 1024;
    s->period = s->moved && now - s->stepped < STANDS ? now - s->stepped : 0;
    s->moved = true;
    s->stepped = now;
    s->size = size;
    if (!s->period)
        s->from = s->to;
}

static uint32_t wire_read(nh_part *p, void *state, uint8_t reg) {
    chip *s = state;
    int at = place(p, s);
    double feed = s->offset * (scale(p, s) + 1) / 32 + bits(s->pwmconf, 8, 8) * 256.0 / tstep(p, s);
    switch (reg) {
    case GCONF:
        return s->gconf;
    case GSTAT:
        return s->gstat | (unpumped(s) ? 4 : 0);
    case IFCNT:
        return s->ifcnt;
    case OTP_READ:
        return s->factory & 31;
    case IOIN:
        return VERSION << 24 | (uint32_t)nh_level(p, PIN_DIR) << 9 | (uint32_t)SPREADS(p) << 8 |
               (uint32_t)nh_level(p, PIN_STEP) << 7 | (uint32_t)nh_level(p, PIN_PDN_UART) << 6 |
               (uint32_t)nh_level(p, PIN_MS2) << 3 | (uint32_t)nh_level(p, PIN_MS1) << 2 | nh_level(p, PIN_ENN);
    case FACTORY_CONF:
        return s->factory;
    case TSTEP:
        return tstep(p, s);
    case SG_RESULT:
        return LOAD(p);
    case MSCNT:
        return (uint32_t)at;
    case MSCURACT:
        return ((uint32_t)lround(wave(at, 1)) & 0x1ff) << 16 | ((uint32_t)lround(wave(at, 0)) & 0x1ff);
    case CHOPCONF:
        return s->chopconf;
    case DRV_STATUS:
        return (uint32_t)(still(p, s) >= STANDS) << 31 | (uint32_t)!s->spreads << 30 | (uint32_t)scale(p, s) << 16 |
               (uint32_t)s->c[1].shorted << 3 | (uint32_t)s->c[0].shorted << 2;
    case PWMCONF:
        return s->pwmconf;
    case PWM_SCALE:
        return ((uint32_t)lround(s->automatic) & 0x1ff) << 16 |
               (uint32_t)lround(fmin(fmax(feed + s->automatic, 0), 255));
    case PWM_AUTO:
        return bits(s->pwmconf, 8, 8) << 16 | (uint32_t)lround(s->offset);
    default:
        nh_note(p, "register 0x%02x cannot be read", reg);
        return 0;
    }
}

static void wire_write(nh_part *p, void *state, uint8_t reg, uint32_t value) {
    chip *s = state;
    s->ifcnt++;
    switch (reg) {
    case GCONF:
        s->gconf = value & 0x3ff;
        nh_tune(p, ELEM_REF_VOLTS, value & 2 ? 0 : 2.5);
        nh_tune(p, ELEM_REF_OHMS, value & 2 ? 450 : 330e3);
        break;
    case GSTAT:
        s->gstat &= ~(uint8_t)value;
        break;
    case SLAVECONF:
        s->w.wait = 8 * (int)(bits(value, 8, 4) | 1);
        break;
    case FACTORY_CONF:
        s->factory = value & 0x31f;
        break;
    case IHOLD_IRUN:
        s->currents = value & 0xf1f1f;
        break;
    case TPOWERDOWN:
        s->tpowerdown = value & 0xff;
        break;
    case TPWMTHRS:
        s->tpwmthrs = value & 0xfffff;
        break;
    case TCOOLTHRS:
        s->tcoolthrs = value & 0xfffff;
        break;
    case VACTUAL: {
        s->from = s->to = place(p, s);
        s->stepped = nh_now(p);
        s->period = 0;
        s->size = step_size(p, s);
        s->vactual = (int32_t)(value << 8) >> 8;
        break;
    }
    case SGTHRS:
        s->sgthrs = value & 0xff;
        break;
    case COOLCONF:
        s->coolconf = value & 0xffff;
        if (value & 15 && !s->told)
            nh_note(p, "CoolStep is not modelled: the current stays at IRUN");
        s->told |= (value & 15) != 0;
        break;
    case CHOPCONF:
        s->chopconf = value;
        break;
    case PWMCONF:
        s->pwmconf = value;
        s->offset = bits(value, 0, 8);
        s->automatic = 0;
        break;
    default:
        nh_fault(p, "register 0x%02x cannot be written, or this model does not know it", reg);
        break;
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *s = state;
    s->live = false;
    static const int DOWN[] = {PULLED_DOWN};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    if (on)
        go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *s = state;
    if (!s->live)
        return;
    if (pin == PIN_PDN_UART) {
        s->w.address = ADDRESS(p);
        wire_edge(p, &s->w, high);
    } else if (pin == PIN_STEP && !s->vactual && (high || s->chopconf >> 29 & 1)) {
        ignored_step(p, &s->ignored,
                     ASLEEP(p)                            ? SLEEPS
                     : nh_level(p, PIN_ENN)               ? DISABLED
                     : !bits(s->chopconf, 0, 4)           ? NO_TOFF
                     : s->c[0].shorted || s->c[1].shorted ? SHORTED
                                                          : WORKS);
        step(p, s);
    }
    go_on(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    go_on(p, state);
}

const nh_model tmc220x_model = {
    .name = "tmc220x",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
