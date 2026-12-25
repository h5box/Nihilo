/* SK6812: latches the first 24 GRB bits after an >= 80 us low reset, reshapes and
 * forwards remaining bits to DOUT, and updates its RGB output on the next reset.
 * Timing from OPSCO SPC/SK6812 Rev. 01, pages 4-6. */
#include "nh_model.h"

/* Datasheet page 5 timing limits in nanoseconds:
 * T0H = 300 +/- 150 ns, T0L = 900 +/- 150 ns,
 * T1H = 600 +/- 150 ns, T1L = 600 +/- 150 ns,
 * TH + TL = 1250 +/- 600 ns, Trst >= 80 us. */
enum {
    ZERO_MIN = 150,
    ZERO_MAX = 450,
    ONE_MIN = 450,
    ONE_MAX = 750,
    LOW_MIN = 450,
    LOW_MAX = 1050,
    PERIOD_MIN = 650,
};
#define RESET (80 * NH_US)

/* Midpoint between T0H (300 ns) and T1H (600 ns). */
#define DECISION (450 * NH_NS)

/* DOUT reshaping (TPLZ <= 500 ns, p. 4) with nominal T0H/T1H outputs. */
#define ECHO_DELAY (300 * NH_NS)
#define ECHO_ZERO (300 * NH_NS)
#define ECHO_ONE (600 * NH_NS)

/* Page 4 quiescent IDD = 1 mA typ; ~16 mA per R/G/B channel estimate (49 mA max). */
#define QUIET_AMPS 1e-3
#define COLOUR_AMPS 16e-3
#define LEAST_VOLTS 4.5

enum { ALL_BITS = 24 };

typedef enum { REST, ECHO, DECIDE, FINISH } step;

enum { ODD_PULSE = 1, LONG_PULSE = 2, SHORT_PAUSE = 4, LONG_PAUSE = 8, SHORT_BIT = 16, CUT_OFF = 32, LOW_SUPPLY = 64 };

typedef struct pixel {
    uint32_t kept;  /* G[23:16], R[15:8], B[7:0] being shifted in */
    uint32_t shown; /* latched GRB colour currently displayed */
    uint8_t bits;   /* bits latched since last reset (0..24) */
    uint8_t step;
    bool one;
    bool receiving;
    uint8_t said;
    nh_time begin;
    nh_time rise, fall;
} pixel;

static nh_time next_step(const pixel *x) {
    switch (x->step) {
    case ECHO:
        return x->begin + ECHO_DELAY;
    case DECIDE:
        return x->begin + DECISION;
    case FINISH:
        return x->begin + ECHO_DELAY + (x->one ? ECHO_ONE : ECHO_ZERO);
    default:
        return NH_NEVER;
    }
}

static nh_time next_reset(nh_part *p, const pixel *x) {
    return x->receiving && !nh_level(p, PIN_DIN) ? x->fall + RESET : NH_NEVER;
}

static void plan(nh_part *p, const pixel *x) {
    nh_time a = next_step(x), b = next_reset(p, x);
    nh_wake_at(p, a < b ? a : b);
}

static bool first(pixel *x, uint8_t what) {
    bool is = !(x->said & what);
    x->said |= what;
    return is;
}

static unsigned nanoseconds(nh_time t) {
    return (unsigned)((t + NH_NS / 2) / NH_NS);
}

static void check_pulse(nh_part *p, pixel *x, unsigned ns) {
    if (ns > ONE_MAX && first(x, LONG_PULSE))
        nh_note(p, "DIN is high for %u ns, a bit is at most %d ns", ns, ONE_MAX);
    if (ns < ZERO_MIN && first(x, ODD_PULSE))
        nh_fault(p, "DIN is high for %u ns: %d to %d is a 0, %d to %d a 1", ns, ZERO_MIN, ZERO_MAX, ONE_MIN, ONE_MAX);
}

static void check_pause(nh_part *p, pixel *x, unsigned low, unsigned period) {
    if (low < LOW_MIN && first(x, SHORT_PAUSE))
        nh_fault(p, "DIN is low for %u ns between two bits, minimum is %d ns", low, LOW_MIN);
    if (low >= LOW_MIN && period < PERIOD_MIN && first(x, SHORT_BIT))
        nh_fault(p, "a bit period is %u ns, minimum is %d ns", period, PERIOD_MIN);
    if (low > LOW_MAX && first(x, LONG_PAUSE))
        nh_note(p, "DIN is low for %.1f us within a frame: longer than T0L max (%.2f us), shorter than reset (%d us)",
                low * 1e-3, LOW_MAX * 1e-3, (int)(RESET / NH_US));
}

static void show(nh_part *p, pixel *x) {
    unsigned sum = (x->shown >> 16 & 255) + (x->shown >> 8 & 255) + (x->shown & 255);
    nh_load(p, PIN_VDD, QUIET_AMPS + COLOUR_AMPS * sum / 255.0);
}

static void check_supply(nh_part *p, pixel *x) {
    double volts = nh_volts(p, PIN_VDD);
    if (volts < LEAST_VOLTS && first(x, LOW_SUPPLY))
        nh_note(p, "VDD is %.2f V, below the 4.5 V operating minimum", volts);
}

static void reset(nh_part *p, pixel *x) {
    if (x->bits == ALL_BITS)
        x->shown = x->kept;
    else if (first(x, CUT_OFF))
        nh_note(p, "only %d of %d bits arrived before reset: colour unchanged", x->bits, ALL_BITS);
    x->bits = 0;
    x->receiving = false;
    show(p, x);
    check_supply(p, x);
}

static void decide(nh_part *p, pixel *x) {
    x->one = nh_level(p, PIN_DIN);
    if (x->bits == ALL_BITS) {
        x->step = FINISH;
        return;
    }
    x->kept = x->kept << 1 | x->one;
    x->bits++;
    x->step = REST;
}

static void take_step(nh_part *p, pixel *x) {
    if (x->step == ECHO) {
        nh_drive(p, PIN_DOUT, NH_HIGH);
        x->step = DECIDE;
    } else if (x->step == DECIDE) {
        decide(p, x);
    } else {
        nh_drive(p, PIN_DOUT, NH_LOW);
        x->step = REST;
    }
}

static void rise(nh_part *p, pixel *x) {
    nh_time now = nh_now(p);
    if (x->receiving)
        check_pause(p, x, nanoseconds(now - x->fall), nanoseconds(now - x->rise));
    x->rise = now;
    x->receiving = true;
    if (x->step != REST)
        return;
    x->begin = now;
    x->step = x->bits == ALL_BITS ? ECHO : DECIDE;
}

static void fall(nh_part *p, pixel *x) {
    x->fall = nh_now(p);
    if (x->receiving)
        check_pulse(p, x, nanoseconds(x->fall - x->rise));
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_drive(p, PIN_DOUT, NH_LOW);
    show(p, state);
}

static void wake(nh_part *p, void *state) {
    pixel *x = state;
    if (next_step(x) <= nh_now(p))
        take_step(p, x);
    if (next_reset(p, x) <= nh_now(p))
        reset(p, x);
    plan(p, x);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin != PIN_DIN)
        return;
    if (high)
        rise(p, state);
    else
        fall(p, state);
    plan(p, state);
}

static void frame(nh_part *p, const void *state, nh_frame *out) {
    const pixel *x = state;
    (void)p;
    out->width = out->height = 1;
    out->rgb = true;
    out->pixels[0] = (uint8_t)(x->shown >> 8 & 255);
    out->pixels[1] = (uint8_t)(x->shown >> 16 & 255);
    out->pixels[2] = (uint8_t)(x->shown & 255);
}

const nh_model sk6812 = {
    .name = "sk6812",
    .state_size = sizeof(pixel),
    .power = power,
    .wake = wake,
    .edge = edge,
    .frame = frame,
};
