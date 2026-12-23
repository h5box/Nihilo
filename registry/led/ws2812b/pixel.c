/* WS2812B-V6: keeps the first 24 bits after a reset, passes on what follows, and
 * shows what it has kept once DIN has been low for long enough. */
#include "nh_model.h"

/* What the datasheet allows, in nanoseconds. */
enum {
    ZERO_MIN = 220,
    ZERO_MAX = 380,
    ONE_MIN = 580,
    ONE_MAX = 1000,
    LOW_MIN = 580,
    LOW_MAX = 1000,
    PERIOD_MIN = 1250,
};
#define RESET (280 * NH_US)

/* Where between a 0 and a 1 the chip decides is not published. This is the
 * middle. */
#define DECISION (480 * NH_NS)

/* DOUT: the longest delay allowed, then pulses in the middle of the limits. */
#define ECHO_DELAY (300 * NH_NS)
#define ECHO_ZERO (350 * NH_NS)
#define ECHO_ONE (650 * NH_NS)

/* Typical at 5 V. */
#define QUIET_AMPS 1e-6
#define COLOUR_AMPS 12e-3

/* Light in millicandela of green, red and blue at 3.0, 3.1, 3.2 and 3.3 V, read off a
 * curve. It hardly grows beyond that. */
enum { GREEN, RED, BLUE, COLOURS };
static const uint16_t LIGHT[][COLOURS] = {{585, 300, 163}, {617, 308, 185}, {682, 315, 205}, {712, 315, 220}};
#define LEAST_VOLTS 3.3

enum { ALL_BITS = 24 };

/* What the chip does next with the bit that began at `begin`. */
typedef enum { REST, ECHO, DECIDE, FINISH } step;

/* Things worth saying once. */
enum { ODD_PULSE = 1, LONG_PULSE = 2, SHORT_PAUSE = 4, LONG_PAUSE = 8, SHORT_BIT = 16, CUT_OFF = 32, LOW_SUPPLY = 64 };

typedef struct pixel {
    uint32_t kept;  /* green, red, blue, as received */
    uint32_t shown; /* the same, on the light */
    uint8_t bits;   /* received since the last reset, up to 24 */
    uint8_t step;
    bool one;           /* the bit being passed on */
    bool receiving;     /* since the last reset something has come */
    uint8_t said;       /* bits of the list above */
    nh_time begin;      /* of the bit in work */
    nh_time rise, fall; /* last edges of DIN */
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
    bool zero = ns >= ZERO_MIN && ns <= ZERO_MAX, one = ns >= ONE_MIN && ns <= ONE_MAX;
    if (ns > ONE_MAX && first(x, LONG_PULSE))
        nh_note(p, "DIN is high for %u ns, a bit at most for %d", ns, ONE_MAX);
    if (ns < ONE_MAX && !zero && !one && first(x, ODD_PULSE))
        nh_fault(p, "DIN is high for %u ns: %d to %d is a 0, %d to %d a 1", ns, ZERO_MIN, ZERO_MAX, ONE_MIN, ONE_MAX);
}

static void check_pause(nh_part *p, pixel *x, unsigned low, unsigned period) {
    if (low < LOW_MIN && first(x, SHORT_PAUSE))
        nh_fault(p, "DIN is low for %u ns between two bits, it has to be for %d", low, LOW_MIN);
    if (low >= LOW_MIN && period < PERIOD_MIN && first(x, SHORT_BIT))
        nh_fault(p, "a bit takes %u ns, and at least %d are needed", period, PERIOD_MIN);
    if (low > LOW_MAX && first(x, LONG_PAUSE))
        nh_note(
            p,
            "DIN is low for %.1f us within a frame: longer than between bits (%.0f us), too short for a reset (%d us)",
            low * 1e-3, LOW_MAX * 1e-3, (int)(RESET / NH_US));
}

static void show(nh_part *p, pixel *x) {
    unsigned sum = (x->shown >> 16 & 255) + (x->shown >> 8 & 255) + (x->shown & 255);
    nh_load(p, PIN_VDD, QUIET_AMPS + COLOUR_AMPS * sum / 255);
}

static void check_supply(nh_part *p, pixel *x) {
    double volts = nh_volts(p, PIN_VDD);
    if (volts < LEAST_VOLTS && first(x, LOW_SUPPLY))
        nh_note(p, "at %.2f V the colours are weaker, blue most of all: it needs at least %.1f V", volts, LEAST_VOLTS);
}

static void reset(nh_part *p, pixel *x) {
    if (x->bits == ALL_BITS)
        x->shown = x->kept;
    else if (first(x, CUT_OFF))
        nh_note(p, "only %d of %d bits came before the reset: the colour stays", x->bits, ALL_BITS);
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

/* A pulse that comes while the last bit is still in work is lost. */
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

/* What the supply leaves of a colour. */
static uint8_t weaken(double value, double volts, int colour) {
    if (volts >= LEAST_VOLTS)
        return (uint8_t)value;
    double step = volts > 3 ? (volts - 3) * 10 : 0;
    int row = (int)step;
    double light = LIGHT[row][colour] + (step - row) * (LIGHT[row + 1][colour] - LIGHT[row][colour]);
    return (uint8_t)(value * light / LIGHT[3][colour] + 0.5);
}

static void frame(nh_part *p, const void *state, nh_frame *out) {
    const pixel *x = state;
    double volts = nh_volts(p, PIN_VDD);
    out->width = out->height = 1;
    out->rgb = true;
    out->pixels[0] = weaken(x->shown >> 8 & 255, volts, RED);
    out->pixels[1] = weaken(x->shown >> 16 & 255, volts, GREEN);
    out->pixels[2] = weaken(x->shown & 255, volts, BLUE);
}

const nh_model ws2812b = {
    .name = "ws2812b",
    .state_size = sizeof(pixel),
    .power = power,
    .wake = wake,
    .edge = edge,
    .frame = frame,
};
