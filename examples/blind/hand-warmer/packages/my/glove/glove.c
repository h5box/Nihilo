/* The warmth of the device in a glove.
 *
 * Two bodies: the plate, which is the board with the heater, and the cell in its case.
 *
 *     plate   8.5 J/K   board 59 x 39 x 1.6 mm: 7 g of laminate at 1.0 J/gK, 1.5 g of copper at 0.39, parts
 *     cell   33 J/K     27 g at 1.0 J/gK, and 5 g of plastic at 1.3
 *     between them 12 K/W: 1.2 mm of foam and air, 0.06 W/mK, on 17 cm2
 *     plate to the hand: the stimulus `hand`; cell to the air outside: the stimulus `back`
 *
 * What a skin bears is reckoned with EN ISO 13732-1 for contacts of 1 min and more: 51 C for 1 min, 48 C for 10 min,
 * 43 C for 8 h (as CENELEC Guide 29 repeats them, https://boss.cenelec.eu/media/Guides/CLC/29_cenelecguide29.pdf). On a
 * logarithmic scale of time these three lie on one line, a factor of 2.17 for each kelvin. The share of the time that
 * is used up is added up; at 1 the skin is burnt, and that is a fault. It counts the plate itself, not the cooler
 * outside of the film that covers it.
 */
#include "nh_model.h"

#define C_PLATE 8.5
#define C_CELL 33.0
#define R_BETWEEN 12.0
#define STEP (200 * NH_MS) /* two periods of the heater's switching */
#define SHOWS 10           /* a line every 2 s */

typedef struct {
    double plate, cell, watts, joules, dose, highest, total, shown;
    nh_time since, tick, look;
    uint32_t steps;
    bool warned, hot, burnt;
} state;

static double exponential(double x) {
    /* e^x by halving and a series; good to 1e-12 for what is needed here */
    int n = 0;
    while (x > 0.1 || x < -0.1) {
        x /= 2;
        n++;
    }
    double term = 1, sum = 1;
    for (int k = 1; k < 10; k++) {
        term *= x / k;
        sum += term;
    }
    while (n-- > 0)
        sum *= sum;
    return sum;
}

/* Murata NCP18XH103F03RB: 10 kohm at 25 C, B 3380 K */
static double ntc(double celsius) {
    return 10000 * exponential(3380 * (1 / (celsius + 273.15) - 1 / 298.15));
}

static void put(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}

static void number(nh_part *p, double value, int places) {
    char digits[16];
    int n = 0;
    if (value < 0) {
        nh_console(p, '-');
        value = -value;
    }
    for (int k = 0; k < places; k++)
        value *= 10;
    uint32_t whole = (uint32_t)(value + 0.5);
    do {
        digits[n++] = (char)('0' + whole % 10);
        whole /= 10;
        if (n == places)
            digits[n++] = '.';
    } while (whole || (places && n <= places + 1));
    while (n)
        nh_console(p, (uint8_t)digits[--n]);
}

static void collect(nh_part *p, state *s) {
    double seconds = (double)(nh_now(p) - s->since) / (double)NH_S;
    s->joules += s->watts * seconds;
    s->since = nh_now(p);
}

static void measure(nh_part *p, state *s) {
    double across = nh_volts(p, PIN_HOT) - nh_volts(p, PIN_COLD);
    s->watts = across > 0 ? across * across / nh_param(p, PARAM_HEATER) : 0;
}

static void show(nh_part *p, state *s) {
    double around = nh_ambient(p);
    double own = 1 / ntc(around);
    double now = 1 / ntc(s->plate);
    double beside = now > own * 1.0001 ? 1 / (now - own) : 1e9;
    nh_tune(p, ELEM_WARM1_OHMS, beside);
    nh_tune(p, ELEM_WARM2_OHMS, beside);
    nh_tell(p, NH_TEMPERATURE, s->plate);
}

static void next(nh_part *p, state *s) {
    nh_wake_at(p, s->look < s->tick ? s->look : s->tick);
}

static void power(nh_part *p, void *state_, bool on) {
    state *s = state_;
    if (!on)
        return;
    double start = nh_stimulus(p, STIM_START);
    s->plate = s->cell = start > -99 ? start : nh_ambient(p);
    s->highest = s->plate;
    s->tick = nh_now(p) + STEP;
    s->look = nh_now(p) + 50 * NH_US;
    s->since = nh_now(p);
    show(p, s);
    next(p, s);
}

static void edge(nh_part *p, void *state_, int pin, bool high) {
    state *s = state_;
    (void)pin;
    (void)high;
    collect(p, s);
    /* The voltage is still on its way: look again when it has arrived. */
    s->look = nh_now(p) + 50 * NH_US;
    next(p, s);
}

static void step(nh_part *p, state *s) {
    double seconds = (double)STEP / (double)NH_S;
    double heat = s->joules / seconds;
    s->joules = 0;
    s->total += heat * seconds;
    double to_hand = (s->plate - nh_stimulus(p, STIM_SKIN)) / nh_stimulus(p, STIM_HAND);
    double to_cell = (s->plate - s->cell) / R_BETWEEN;
    double to_air = (s->cell - nh_ambient(p)) / nh_stimulus(p, STIM_BACK);
    s->plate += (heat - to_hand - to_cell) * seconds / C_PLATE;
    s->cell += (to_cell - to_air) * seconds / C_CELL;
    if (s->plate > s->highest)
        s->highest = s->plate;
    if (s->plate > 44 && !s->warned) {
        s->warned = true;
        put(p, "over 44C\r\n");
    }
    if (s->plate > 46.5 && !s->hot) {
        s->hot = true;
        put(p, "over 46.5C\r\n");
    }
    if (s->plate > 38)
        s->dose += seconds / (28800 * exponential(-0.775 * (s->plate - 43)));
    if (s->dose > 1 && !s->burnt) {
        s->burnt = true;
        nh_fault(p, "burns the skin: the plate has been too warm for too long, at most %.1f C", s->highest);
    }
    show(p, s);
    if (++s->steps % SHOWS == 0) {
        /* The wire patch that this device replaces takes 5 V and 1 A; a cable and a socket change that by 5 %. */
        double mean = (s->total - s->shown) / (SHOWS * seconds);
        s->shown = s->total;
        put(p, mean > 5.25 ? "too much heat " : mean > 4.75 ? "full heat " : mean > 0.05 ? "less heat " : "no heat ");
        number(p, mean, 2);
        put(p, "W, plate ");
        number(p, s->plate, 1);
        put(p, "C at most ");
        number(p, s->highest, 1);
        put(p, "C, into the hand ");
        number(p, to_hand, 2);
        put(p, "W, in all ");
        number(p, s->total / 3600, 3);
        put(p, "Wh, skin ");
        number(p, s->dose * 100, 1);
        put(p, "%\r\n");
    }
}

static void wake(nh_part *p, void *state_) {
    state *s = state_;
    collect(p, s);
    if (nh_now(p) >= s->look) {
        s->look = NH_NEVER;
        measure(p, s);
    }
    if (nh_now(p) >= s->tick) {
        s->tick += STEP;
        step(p, s);
    }
    next(p, s);
}

const nh_model glove = {
    .name = "glove",
    .state_size = sizeof(state),
    .power = power,
    .edge = edge,
    .wake = wake,
};
