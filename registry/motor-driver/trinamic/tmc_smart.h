/* What the TMC2240 (datasheet revision 0, marked preliminary) and its relatives with the same registers have in
 * common: the place in the sine table, the current scale, and the two choppers with their settings.
 *
 * Not in here: CoolStep, the classic chopper with a constant time off, full steps and other changes above THIGH but
 * the end of StealthChop, the passive fast decay (TPFD), the tuning of PWM_GRAD while the motor runs, a measurement in
 * the slow decay (pwm_meas_sd_enable), the flags for an open load, the filter for uneven steps. Who switches one of the
 * first three on is told so. */
#ifndef TMC_SMART_H
#define TMC_SMART_H

#include "tmc_chop.h"

enum {
    GCONF = 0x00,
    GSTAT = 0x01,
    IFCNT = 0x02,
    NODECONF = 0x03,
    IOIN = 0x04,
    IHOLD_IRUN = 0x10,
    TPOWERDOWN = 0x11,
    TSTEP = 0x12,
    TPWMTHRS = 0x13,
    TCOOLTHRS = 0x14,
    THIGH = 0x15,
    DIRECT = 0x2d,
    MSLUT = 0x60,
    MSLUTSEL = 0x68,
    MSLUTSTART = 0x69,
    MSCNT = 0x6a,
    MSCURACT = 0x6b,
    CHOPCONF = 0x6c,
    COOLCONF = 0x6d,
    DRV_STATUS = 0x6f,
    PWMCONF = 0x70,
    PWM_SCALE = 0x71,
    PWM_AUTO = 0x72,
};
/* Bits of GCONF. */
enum {
    FAST_STANDSTILL = 1 << 1,
    EN_PWM_MODE = 1 << 2,
    SHAFT = 1 << 4,
    SMALL_HYSTERESIS = 1 << 14,
    DIRECT_MODE = 1 << 16
};

typedef struct engine {
    nh_time clock; /* the length of 1024 clocks: whole picoseconds are enough for these */
    uint32_t gconf, currents, tpowerdown, tpwmthrs, tcoolthrs, thigh, direct;
    uint32_t lut[8], lutsel, lutstart, chopconf, coolconf, pwmconf;
    int16_t sine[256]; /* the first quarter */
    coil c[2];
    int cosine;        /* the coil that gets the cosine: 0 A, 1 B */
    bool cool_spreads; /* above TCOOLTHRS there is no StealthChop */
    bool on, spreads, moved, told;
    int from, to;            /* places in the 1024 of the sine: the last step goes from one to the other */
    int size;                /* of a step */
    nh_time stepped, period; /* the last step, and the time between it and the one before; 0: unknown */
    nh_time woken;           /* the current rises since then, from `low` */
    int low;
    double automatic, offset; /* of the voltage chopper: PWM_SCALE_AUTO and PWM_OFS_AUTO */
} engine;

/* The current through coil `which` from its output 1 to its output 2, as a share of the one that IRUN = 31 gives at
 * the top of the sine. */
static double measure(nh_part *p, const void *chip, int which);

static inline uint32_t bits(uint32_t value, int low, int count) {
    return value >> low & ((1u << count) - 1);
}

static inline nh_time clocks(const engine *e, double count) {
    return (nh_time)(count * (double)e->clock / 1024);
}

/* The table is written as differences of one bit, whose meaning changes at three places. */
static inline void make_sine(engine *e) {
    int now = (int)bits(e->lutstart, 0, 8);
    for (int i = 0; i < 256; i++) {
        int part = 0;
        for (int k = 0; k < 3; k++)
            part += i >= (int)bits(e->lutsel, 8 + 8 * k, 8);
        e->sine[i] = (int16_t)now;
        now += (int)bits(e->lutsel, 2 * part, 2) - 1 + (int)(e->lut[i / 32] >> i % 32 & 1);
    }
}

/* What the table says for a coil, up to 248 to each side. One gets the sine, the other the
 * cosine, which has a start and a shift of its own. */
static inline int wave(const engine *e, int place, int which) {
    if (e->gconf & DIRECT_MODE)
        return (int32_t)(e->direct >> (which ? 16 : 0) << 23) >> 23;
    if (which == e->cosine && !place)
        return (int)bits(e->lutstart, 16, 8);
    int at = (place + (which != e->cosine ? 0 : 256 + (int8_t)(e->lutstart >> 24))) & 1023;
    int value = e->sine[at & 256 ? 255 - (at & 255) : at & 255];
    return at & 512 ? -value : value;
}

static inline nh_time stands_after(const engine *e) {
    return clocks(e, e->gconf & FAST_STANDSTILL ? 1 << 18 : 1 << 20);
}

static inline bool stands(nh_part *p, const engine *e) {
    return nh_now(p) - e->stepped >= stands_after(e);
}

/* MicroPlyer walks from step to step in the time of the last one. */
static inline int place(nh_part *p, const engine *e) {
    double share = 1;
    if (e->period && bits(e->chopconf, 28, 1))
        share = fmin((double)(nh_now(p) - e->stepped) / (double)e->period, 1);
    return (e->from + (int)((e->to - e->from) * share) + 4096) & 1023;
}

static inline uint32_t tstep(nh_part *p, const engine *e) {
    nh_time since = nh_now(p) - e->stepped, last = e->period > since ? e->period : since;
    if (!e->period || stands(p, e))
        return 0xfffff;
    return (uint32_t)fmin((double)last * 1024 / (double)e->clock / e->size, 0xfffff);
}

/* CS_ACTUAL: IRUN, a while after the last step one less at a time down to IHOLD, and back when it goes on. */
static inline int scale(nh_part *p, const engine *e) {
    int run = (int)bits(e->currents, 8, 5), hold = (int)bits(e->currents, 0, 5);
    int slow = (int)bits(e->currents, 16, 4), rise = (int)bits(e->currents, 24, 4);
    nh_time since = nh_now(p) - e->stepped, after = stands_after(e) + clocks(e, e->tpowerdown * (double)(1 << 18));
    if (e->gconf & DIRECT_MODE)
        return hold;
    if (since < after) {
        int now = run;
        if (rise && e->low < run)
            now = e->low + (int)((nh_now(p) - e->woken) / clocks(e, rise * 512.0));
        return now < run ? now : run;
    }
    if (!slow)
        return hold;
    int steps = (int)((since - after) / clocks(e, slow * (double)(1 << 18)));
    return run > hold ? (run - steps > hold ? run - steps : hold) : hold;
}

static inline int step_size(const engine *e) {
    uint32_t mres = bits(e->chopconf, 24, 4);
    return mres > 8 ? 1 : 1 << mres;
}

/* Lower resolutions use the places that are the same to both sides of the sine's top. */
static inline void step(nh_part *p, engine *e, bool forward) {
    nh_time now = nh_now(p);
    int size = step_size(e), first = size / 2, from = e->to - first + 4096, held = scale(p, e);
    if (now - e->stepped >= stands_after(e)) {
        e->low = held;
        e->woken = now;
    }
    e->from = place(p, e);
    e->to = ((forward ? from / size + 1 : (from + size - 1) / size - 1) * size + first) & 1023;
    if (forward && e->to < e->from)
        e->from -= 1024;
    if (!forward && e->to > e->from)
        e->from += 1024;
    e->period = e->moved && now - e->stepped < stands_after(e) ? now - e->stepped : 0;
    e->moved = true;
    e->stepped = now;
    e->size = size;
    if (!e->period)
        e->from = e->to;
}

/* A threshold lets go where it says, and takes hold a little faster. */
static inline bool faster(const engine *e, uint32_t t, uint32_t limit, bool already) {
    if (!limit)
        return false;
    uint32_t inner = e->gconf & SMALL_HYSTERESIS ? limit * 31 / 32 : limit * 15 / 16;
    return already ? t < limit : t + 1 < inner;
}

static inline bool wants_spread(nh_part *p, const engine *e) {
    uint32_t t = tstep(p, e);
    if (e->cool_spreads && faster(e, t, e->tcoolthrs, e->spreads))
        return true;
    return !(e->gconf & EN_PWM_MODE) || faster(e, t, e->tpwmthrs, e->spreads) || faster(e, t, e->thigh, e->spreads);
}

static inline double feed(nh_part *p, const engine *e) {
    return e->offset * (scale(p, e) + 1) / 32 + bits(e->pwmconf, 8, 8) * 256.0 / tstep(p, e);
}

static inline nh_time blank_time(const engine *e) {
    static const uint8_t BLANKS[4] = {16, 24, 36, 54};
    return clocks(e, BLANKS[bits(e->chopconf, 15, 2)]);
}

static inline nh_time stealth(nh_part *p, engine *e, const chopper k[2], const void *chip) {
    static const uint16_t PERIODS[4] = {1024, 683, 512, 410};
    nh_time period = clocks(e, PERIODS[bits(e->pwmconf, 16, 2)] / 2.0), next = NH_NEVER;
    int at = place(p, e), cs = scale(p, e);
    bool scales = bits(e->pwmconf, 18, 1);
    double sum = scales ? fmin(fmax(feed(p, e) + e->automatic, 0), 255) : fmin(feed(p, e), 255);
    int leads = fabs((double)wave(e, at, 0)) > fabs((double)wave(e, at, 1)) ? 0 : 1;
    for (int i = 0; i < 2; i++) {
        double measured = -1e9, duty = sum / 255 * wave(e, at, i) / 248;
        next = earlier(next, coil_stealth(p, &k[i], &e->c[i], duty, measure(p, chip, i) * e->c[i].sign, period,
                                          blank_time(e), &measured));
        if (i != leads || measured < -1e6 || !scales || (bits(e->pwmconf, 23, 1) && stands(p, e)))
            continue;
        /* Where the regulator stands still, 128 periods or more let it settle: a 32nd of the largest change for
         * the whole error is this model's own number. */
        double wanted = fabs((double)wave(e, at, i)) / 248 * (cs + 1) / 32, most = bits(e->pwmconf, 24, 4) / 2.0;
        double change = most / 32 * fmin(fmax((wanted - measured) / wanted, -1), 1);
        if (stands(p, e) && cs == (int)bits(e->currents, 8, 5)) {
            e->offset = fmin(fmax(e->offset + change + e->automatic / 128 * 32 / (cs + 1), 0), 255);
            e->automatic -= e->automatic / 128;
        } else {
            e->automatic = fmin(fmax(e->automatic + change, -255), 255);
        }
    }
    return next;
}

static inline nh_time spread_out(nh_part *p, engine *e, const chopper k[2], const void *chip) {
    int end = (int)bits(e->chopconf, 7, 4) - 3, start = end + (int)bits(e->chopconf, 4, 3) + 1;
    spread how = {.off = clocks(e, 24 + 32 * bits(e->chopconf, 0, 4)),
                  .blank = blank_time(e),
                  .sink = clocks(e, 16),
                  .start = start / 512.0,
                  .end = end / 512.0,
                  .step = 1 / 512.0};
    nh_time next = NH_NEVER;
    int at = place(p, e), cs = scale(p, e);
    for (int i = 0; i < 2; i++) {
        double target = wave(e, at, i) / 248.0 * (cs + 1) / 32;
        double share = measure(p, chip, i) * (target < 0 ? -1 : 1);
        next = earlier(next, coil_spread(p, &k[i], &e->c[i], target, share, &how));
    }
    return next;
}

/* The two bits for a current of nothing: let the coil go, or join its ends. */
static inline bool freed(nh_part *p, engine *e, const chopper k[2]) {
    uint32_t how = bits(e->pwmconf, 20, 2);
    if (e->spreads || !how || bits(e->currents, 0, 5) || scale(p, e) || !stands(p, e))
        return false;
    for (int i = 0; i < 2; i++) {
        uint8_t is = how == 1 ? OFF : how == 2 ? LOW : HIGH;
        coil_set(p, &k[i], &e->c[i], is, is);
    }
    return true;
}

static inline void release(nh_part *p, engine *e, const chopper k[2]) {
    for (int i = 0; i < 2; i++)
        coil_off(p, &k[i], &e->c[i]);
}

/* StallGuard2. The datasheets have only its principle, a straight line that is at 0 where the motor stalls. Where it
 * begins, and how far a step of SGT moves it, are estimates. */
static inline uint32_t stall_guard(const engine *e, double load) {
    int sgt = (int32_t)(e->coolconf << 9) >> 25;
    return (uint32_t)fmin(fmax(500 * (1 - load) + 10 * sgt, 0), 1023);
}

/* Does what the coils need now and tells when to be asked again. */
static inline nh_time chop(nh_part *p, engine *e, const chopper k[2], const void *chip, bool enabled) {
    bool on = enabled && bits(e->chopconf, 0, 4), how = wants_spread(p, e);
    if ((!on || how != e->spreads) && e->on)
        release(p, e, k);
    if (how != e->spreads && !how) {
        /* PWM_LIM: what is left of the regulation when it comes back. */
        double most = bits(e->pwmconf, 28, 4) * 16 + 15;
        e->automatic = fmin(fmax(e->automatic, -most), most);
    }
    e->spreads = how;
    e->on = on;
    if (!on)
        return NH_NEVER;
    if (freed(p, e, k))
        return nh_now(p) + NH_MS;
    return how ? spread_out(p, e, k, chip) : stealth(p, e, k, chip);
}

static inline void engine_reset(nh_part *p, engine *e, double hertz) {
    *e = (engine){
        .clock = (nh_time)(1024 * (double)NH_S / hertz),
        .gconf = 8,
        .tpowerdown = 10,
        .lut = {0xaaaab554, 0x4a9554aa, 0x24492929, 0x10104222, 0xfbffffff, 0xb5bb777d, 0x49295556, 0x00404222},
        .lutsel = 0xffff8056,
        .lutstart = 0x00f70000,
        .size = 1,
        .low = 31,
        .stepped = nh_now(p)};
    make_sine(e);
}

/* False: it is none of the registers that these chips share. */
static inline bool engine_read(nh_part *p, const engine *e, uint8_t reg, uint32_t *value) {
    int at = place(p, e);
    if (reg >= MSLUT && reg < MSLUT + 8) {
        *value = e->lut[reg - MSLUT];
        return true;
    }
    switch (reg) {
    case GCONF:
        *value = e->gconf;
        return true;
    case IHOLD_IRUN:
        *value = e->currents;
        return true;
    case TPOWERDOWN:
        *value = e->tpowerdown;
        return true;
    case TSTEP:
        *value = tstep(p, e);
        return true;
    case TPWMTHRS:
        *value = e->tpwmthrs;
        return true;
    case TCOOLTHRS:
        *value = e->tcoolthrs;
        return true;
    case THIGH:
        *value = e->thigh;
        return true;
    case DIRECT:
        *value = e->direct;
        return true;
    case MSLUTSEL:
        *value = e->lutsel;
        return true;
    case MSLUTSTART:
        *value = e->lutstart;
        return true;
    case MSCNT:
        *value = (uint32_t)at;
        return true;
    case MSCURACT:
        *value = ((uint32_t)wave(e, at, e->cosine) & 0x1ff) << 16 | ((uint32_t)wave(e, at, !e->cosine) & 0x1ff);
        return true;
    case CHOPCONF:
        *value = e->chopconf;
        return true;
    case COOLCONF:
        *value = e->coolconf;
        return true;
    case DRV_STATUS:
        *value = (uint32_t)stands(p, e) << 31 | (uint32_t)scale(p, e) << 16 | (uint32_t)!e->spreads << 14;
        for (int i = 0; i < 2; i++)
            *value |= (uint32_t)e->c[i].shorted << (e->c[i].to_supply ? 12 + i : 27 + i);
        return true;
    case PWMCONF:
        *value = e->pwmconf;
        return true;
    case PWM_AUTO:
        *value = bits(e->pwmconf, 8, 8) << 16 | (uint32_t)lround(e->offset);
        return true;
    default:
        return false;
    }
}

static inline bool engine_write(nh_part *p, engine *e, uint8_t reg, uint32_t value) {
    if (reg >= MSLUT && reg <= MSLUTSTART) {
        uint32_t *const place_of = reg < MSLUTSEL ? &e->lut[reg - MSLUT] : reg == MSLUTSEL ? &e->lutsel : &e->lutstart;
        *place_of = value;
        make_sine(e);
        return true;
    }
    switch (reg) {
    case GCONF:
        e->gconf = value;
        return true;
    case IHOLD_IRUN:
        e->currents = value & 0xf0f1f1f;
        return true;
    case TPOWERDOWN:
        e->tpowerdown = value & 0xff;
        return true;
    case TPWMTHRS:
        e->tpwmthrs = value & 0xfffff;
        return true;
    case TCOOLTHRS:
        e->tcoolthrs = value & 0xfffff;
        return true;
    case THIGH:
        e->thigh = value & 0xfffff;
        return true;
    case DIRECT:
        e->direct = value & 0x1ff01ff;
        return true;
    case CHOPCONF:
        e->chopconf = value;
        if (value & (1 << 14 | 1 << 18 | 1 << 19) && !e->told)
            nh_fault(p, "CHOPCONF asks for a constant time off or for full steps, which this model does not have");
        e->told |= (value & (1 << 14 | 1 << 18 | 1 << 19)) != 0;
        return true;
    case COOLCONF:
        e->coolconf = value;
        if (value & 15 && !e->told)
            nh_note(p, "CoolStep is not modelled: the current stays at IRUN");
        e->told |= (value & 15) != 0;
        return true;
    case PWMCONF:
        e->pwmconf = value;
        e->offset = bits(value, 0, 8);
        e->automatic = 0;
        return true;
    default:
        return false;
    }
}

#endif
