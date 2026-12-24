/* The motion controller of the TMC5160 (datasheet 1.13, chapters 6.3 and 12): a ramp of six pieces to a position, or a
 * way to a velocity. Every piece has one acceleration, so the position is computed in one go up to its end, however
 * many microsteps that are.
 *
 * What the datasheet leaves open is decided here so: braking for the target begins where the two decelerations just
 * suffice; a drive that cannot stop in time or goes the wrong way brakes to VSTOP, waits TZEROWAIT and comes back;
 * VSTART counts only on the way to a position. */
#ifndef TMC_RAMP_H
#define TMC_RAMP_H

#include "nh_model.h"
#include <math.h>

enum {
    RAMPMODE = 0x20,
    XACTUAL = 0x21,
    VACTUAL = 0x22,
    VSTART = 0x23,
    A1 = 0x24,
    V1 = 0x25,
    AMAX = 0x26,
    VMAX = 0x27,
    DMAX = 0x28,
    D1 = 0x2a,
    VSTOP = 0x2b,
    TZEROWAIT = 0x2c,
    XTARGET = 0x2d,
    SW_MODE = 0x34,
    RAMP_STAT = 0x35,
    XLATCH = 0x36,
};
enum { TO_POSITION, FORWARD, BACKWARD, HOLD };
/* Of SW_MODE. */
enum {
    STOP_L = 1 << 0,
    STOP_R = 1 << 1,
    LOW_L = 1 << 2,
    LOW_R = 1 << 3,
    SWAP = 1 << 4,
    SG_STOP = 1 << 10,
    SOFT = 1 << 11
};
/* Of RAMP_STAT: those that stay until somebody clears them. */
enum { LATCH_L = 1 << 2, LATCH_R = 1 << 3, EVENT_SG = 1 << 6, EVENT_REACHED = 1 << 7, SECOND_MOVE = 1 << 12 };

typedef struct ramp {
    uint32_t regs[XTARGET - RAMPMODE + 1]; /* as they were written */
    uint32_t sw_mode, stat, latch;
    double speed_unit, change_unit; /* a second and a square second in the units of the chip */
    double x, v;                    /* microsteps, and those of a second */
    nh_time at, waits;              /* x and v are those of `at`; it stands until `waits` at least */
    nh_time zero_unit;
    bool left, right, braking; /* the switches, as SW_MODE sees them; a soft stop is under way */
} ramp;

/* One piece: `a` for `seconds`, and then x and v are exactly these. */
typedef struct piece {
    double a, seconds, x, v;
    bool stops, arrives, turns;
} piece;

static inline uint32_t ramp_reg(const ramp *r, uint8_t reg) {
    return r->regs[reg - RAMPMODE];
}

static inline double ramp_speed(const ramp *r, uint8_t reg) {
    return ramp_reg(r, reg) * r->speed_unit;
}

static inline double ramp_change(const ramp *r, uint8_t reg) {
    return ramp_reg(r, reg) * r->change_unit;
}

static inline double ramp_target(const ramp *r) {
    return (int32_t)ramp_reg(r, XTARGET);
}

static inline int32_t ramp_position(const ramp *r) {
    return (int32_t)(uint32_t)llround(r->x);
}

static inline int32_t ramp_shown_speed(const ramp *r) {
    return (int32_t)lround(r->v / r->speed_unit);
}

/* May it go in this direction? */
static inline bool ramp_barred(const ramp *r, double direction) {
    return (r->stat & EVENT_SG) || (direction < 0 && r->left && r->sw_mode & STOP_L) ||
           (direction > 0 && r->right && r->sw_mode & STOP_R);
}

/* From speed s to the speed `to` at the rate a, in the direction d. */
static inline piece ramp_piece(const ramp *r, double d, double s, double to, double a) {
    if (a <= 0 || s == to)
        return (piece){.a = 0, .seconds = INFINITY, .x = r->x, .v = d * s};
    double seconds = fabs(to - s) / a;
    return (piece){
        .a = to > s ? d * a : -d * a, .seconds = seconds, .x = r->x + d * (s + to) / 2 * seconds, .v = d * to};
}

/* Slower to a halt, whatever the target: the last bit from VSTOP is a jump. */
static inline piece ramp_halt(const ramp *r, double d, double s) {
    double v1 = ramp_speed(r, V1), end = ramp_speed(r, VSTOP);
    if (s > v1 && s > end)
        return ramp_piece(r, d, s, fmax(v1, end), ramp_change(r, DMAX));
    if (s > end)
        return ramp_piece(r, d, s, end, ramp_change(r, D1));
    return (piece){.x = r->x, .stops = true};
}

static inline piece ramp_to_position(const ramp *r) {
    double way = ramp_target(r) - r->x, s = fabs(r->v), d = s > 0 ? copysign(1, r->v) : copysign(1, way);
    double v1 = ramp_speed(r, V1), top = ramp_speed(r, VMAX), end = ramp_speed(r, VSTOP);
    double a1 = ramp_change(r, A1), amax = ramp_change(r, AMAX), d1 = ramp_change(r, D1), dmax = ramp_change(r, DMAX);
    const piece rests = {.seconds = INFINITY, .x = r->x, .v = r->v};
    if (way == 0 && s == 0)
        return rests;
    if (way * d <= 0) {
        piece back = ramp_halt(r, d, s);
        back.turns = back.stops;
        return back;
    }
    way = fabs(way);
    if (s == 0 && top > 0 && ramp_speed(r, VSTART) > 0)
        return (piece){.x = r->x, .v = d * fmin(ramp_speed(r, VSTART), top)};
    /* The way that braking takes from v1, and from here. */
    double below = v1 > end ? (v1 * v1 - end * end) / 2 / d1 : 0, bound = fmax(v1, end);
    double needs = s > bound ? (s * s - bound * bound) / 2 / dmax + below : s > end ? (s * s - end * end) / 2 / d1 : 0;
    if (s > 0 && needs >= way * (1 - 1e-9)) {
        double to = s > bound ? bound : end, rest = s > bound ? way - below : way;
        if (s > end) {
            /* Exactly to the point, as long as the difference is only one of rounding. */
            double a = s > bound ? dmax : d1, wanted = rest > 0 ? (s * s - to * to) / 2 / rest : INFINITY;
            return ramp_piece(r, d, s, to, wanted < a * 1.001 ? wanted : a);
        }
    }
    if (s > 0 && s <= end && (needs >= way || s == top || top <= 0 || way * 2 * fmax(d1, dmax) <= end * end * 1e-9))
        return (piece){.seconds = way / s, .x = ramp_target(r), .arrives = true};
    piece next;
    if (s > top) {
        next = ramp_piece(r, d, s, s > v1 ? fmax(top, v1) : top, s > v1 ? amax : a1);
    } else if (s < top) {
        next = ramp_piece(r, d, s, s < v1 ? fmin(top, v1) : top, s < v1 ? a1 : amax);
        next.stops = next.arrives = false;
    } else {
        next = (piece){.seconds = INFINITY, .x = r->x, .v = r->v};
    }
    if (s == 0 && next.a == 0)
        return rests;
    /* Where braking has to begin before that: the speed w at which the ways to it and from it add up. */
    double a = next.a * d, bottom = s > bound || (s == bound && a > 0) ? bound : end;
    double brake = bottom == end && bound > end ? d1 : dmax, rest = way - (bottom == bound ? below : 0);
    if (s <= end && a <= 0)
        return next;
    if (a == 0) {
        double before = rest - fmax(s * s - bottom * bottom, 0) / 2 / brake;
        if (before < s * next.seconds)
            next = (piece){.seconds = fmax(before, 0) / s, .x = r->x + d * fmax(before, 0), .v = r->v};
        return next;
    }
    double w2 = (rest + s * s / 2 / a + bottom * bottom / 2 / brake) / (1 / (2 * a) + 1 / (2 * brake));
    double w = w2 > 0 ? sqrt(w2) : 0, seconds = (w - s) / a;
    if (w >= bottom && seconds >= 0 && seconds < next.seconds)
        next = (piece){.a = next.a, .seconds = seconds, .x = r->x + d * (s + w) / 2 * seconds, .v = d * w};
    if (next.a != 0 && fabs(next.x - r->x) > way)
        next =
            (piece){.a = next.a, .seconds = (sqrt(s * s + 2 * a * way) - s) / a, .x = ramp_target(r), .arrives = true};
    return next;
}

static inline piece ramp_next(const ramp *r) {
    uint32_t mode = ramp_reg(r, RAMPMODE);
    double s = fabs(r->v), d = copysign(1, r->v);
    double heads = mode == TO_POSITION ? ramp_target(r) - r->x : mode == FORWARD ? 1 : mode == BACKWARD ? -1 : 0;
    const piece rests = {.seconds = INFINITY, .x = r->x, .v = r->v};
    if (s > 0 && ramp_barred(r, r->v))
        return r->sw_mode & SOFT && !(r->stat & EVENT_SG) ? ramp_halt(r, d, s) : (piece){.x = r->x, .stops = true};
    if (mode == HOLD || (s == 0 && (heads == 0 || ramp_barred(r, heads))))
        return rests;
    if (s == 0 && r->at < r->waits)
        return (piece){.seconds = (double)(r->waits - r->at) / (double)NH_S, .x = r->x};
    if (mode == TO_POSITION)
        return ramp_to_position(r);
    double top = ramp_speed(r, VMAX), a = ramp_change(r, AMAX);
    if (s > 0 && d != heads)
        return s > 1e-6 && a > 0 ? ramp_piece(r, d, s, 0, a) : rests;
    return s == top ? rests : ramp_piece(r, s > 0 ? d : heads, s, top, a);
}

/* Brings position and speed to this moment. */
static inline void ramp_advance(ramp *r, nh_time now) {
    double left = (double)(now - r->at) / (double)NH_S;
    double target = ramp_target(r);
    for (int i = 0; i < 100; i++) {
        double began = r->x, v = r->v;
        piece next = ramp_next(r);
        if (next.seconds > left) {
            r->x += r->v * left + next.a * left * left / 2;
            r->v += next.a * left;
            r->at = now;
            return;
        }
        if (ramp_reg(r, RAMPMODE) == TO_POSITION && fabs(next.x - target) < 1e-6 &&
            fabs(next.v) <= ramp_speed(r, VSTOP) * (1 + 1e-9)) {
            next.arrives = true;
            next.x = target;
        }
        left -= next.seconds;
        r->at = left > 0 ? now - (nh_time)(left * (double)NH_S) : now;
        r->x = next.x;
        r->v = next.stops || next.arrives ? 0 : next.v;
        if (r->v == 0 && v != 0)
            r->waits = r->at + ramp_reg(r, TZEROWAIT) * r->zero_unit;
        if (next.arrives || (r->x == target && began != target))
            r->stat |= EVENT_REACHED;
        if (next.turns)
            r->stat |= SECOND_MOVE;
    }
    r->at = now;
}

/* When the present piece ends. */
static inline nh_time ramp_wakes(const ramp *r) {
    double seconds = ramp_next(r).seconds;
    return seconds > 1e4 ? NH_NEVER : r->at + (nh_time)ceil(seconds * (double)NH_S);
}

/* Both switches as they are now; ramp_advance() comes first. */
static inline bool ramp_switches(ramp *r, bool refl, bool refr) {
    bool l = (r->sw_mode & SWAP ? refr : refl) != !!(r->sw_mode & LOW_L);
    bool h = (r->sw_mode & SWAP ? refl : refr) != !!(r->sw_mode & LOW_R);
    bool one = l != r->left && r->sw_mode >> (l ? 5 : 6) & 1, two = h != r->right && r->sw_mode >> (h ? 7 : 8) & 1;
    r->left = l;
    r->right = h;
    if (one || two)
        r->latch = (uint32_t)ramp_position(r);
    r->stat |= (one ? LATCH_L : 0) | (two ? LATCH_R : 0);
    return one || two;
}

static inline uint32_t ramp_stat(const ramp *r) {
    uint32_t mode = ramp_reg(r, RAMPMODE);
    double way = ramp_target(r) - r->x;
    bool back = mode == BACKWARD || (mode == TO_POSITION && way < 0) || r->v < 0;
    bool on = mode == FORWARD || (mode == TO_POSITION && way > 0) || r->v > 0;
    return r->stat | (uint32_t)r->left | (uint32_t)r->right << 1 |
           (uint32_t)(r->left && r->sw_mode & STOP_L && back && mode != HOLD) << 4 |
           (uint32_t)(r->right && r->sw_mode & STOP_R && on && mode != HOLD) << 5 |
           (uint32_t)(fabs((double)ramp_shown_speed(r)) == ramp_reg(r, VMAX)) << 8 | (uint32_t)(way == 0) << 9 |
           (uint32_t)(r->v == 0) << 10 | (uint32_t)(r->v == 0 && r->at < r->waits) << 11;
}

static inline void ramp_reset(ramp *r, nh_time now, double hertz) {
    *r = (ramp){.speed_unit = hertz / (1 << 24),
                .change_unit = hertz * hertz / 2199023255552.0,
                .at = now,
                .zero_unit = (nh_time)(512 * (double)NH_S / hertz),
                .stat = EVENT_REACHED};
    r->regs[VSTOP - RAMPMODE] = 1;
}

/* Registers up to XTARGET; the others belong to the chip. Position and speed are up to date. */
static inline void ramp_write(nh_part *p, ramp *r, uint8_t reg, uint32_t value) {
    static const uint8_t WIDTHS[] = {2, 32, 0, 18, 16, 20, 16, 23, 16, 0, 16, 18, 16, 32};
    int width = WIDTHS[reg - RAMPMODE];
    if (!width) {
        nh_fault(p, "register 0x%02x cannot be written", reg);
        return;
    }
    if (width < 32 && value >> width)
        nh_fault(p, "register 0x%02x takes %d bits, not 0x%x", reg, width, value);
    r->regs[reg - RAMPMODE] = width < 32 ? value & ((1u << width) - 1) : value;
    if (reg == XACTUAL) {
        r->x = (int32_t)value;
        if (ramp_target(r) == r->x)
            r->stat |= EVENT_REACHED;
    }
    if (ramp_reg(r, RAMPMODE) == TO_POSITION && (reg == XTARGET || reg == RAMPMODE || reg == XACTUAL) &&
        (!ramp_reg(r, D1) || !ramp_reg(r, VSTOP)) && ramp_target(r) != r->x)
        nh_fault(p, "on the way to a position neither D1 nor VSTOP may be 0");
}

#endif
