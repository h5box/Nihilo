/* Infineon BTN8982TA, revision 1.0. All values are the typical ones.
 *
 * Not in here: the latch when the chip is too hot (the check of the ratings tells of that), the
 * slopes of the output, and that the limit of the current moves with how fast it rises. */
#include "h_bridge.h"

#define HIGH_OHMS nh_param(p, PARAM_HIGH_OHMS)
#define LOW_OHMS nh_param(p, PARAM_LOW_OHMS)
#define LIMIT 77.0
#define TURNED (115 * NH_US) /* tCLS */
#define RATIO 19.5e3
#define OFFSET 170e-6
#define MOST 5e-3

static double share(nh_part *p) {
    double out = nh_volts(p, PIN_OUT);
    double up = (nh_volts(p, PIN_VS) - out) / HIGH_OHMS, down = (out - nh_volts(p, PIN_GND)) / LOW_OHMS;
    /* The switch that is open has the whole supply across it. */
    return fmin(fmax(up, 0), fmax(down, 0)) / LIMIT;
}

static const kind KIND = {
    .legs = {{ELEM_HIGH_CLOSED, ELEM_LOW_CLOSED, PIN_OUT, PIN_VS, PIN_GND}, {.out = NONE}},
    .blank = 2 * NH_US, /* an estimate: "internal filter circuitry" */
    .off = TURNED,
    .flips = true,
    .look = 10 * NH_US,
    .share = share,
};

/* Times and no `kind`: that has the address of a function, and a state goes on in another program. */
typedef struct btn {
    nh_time delay, later, dead, longer;
    bridge b;
    bool powered, awake;
    nh_time error_ends;
    int looks;
    double mean;
    ignored ignored;
} btn;

static const char *const WHY[] = {0, "INH is low"};

/* Between and beyond the three resistances of section 5.2.3. */
static nh_time by_resistor(double ohms, double none, double some, double most) {
    double us =
        ohms < 5100 ? none + (some - none) * ohms / 5100 : some + (most - some) * (ohms - 5100) / (51000 - 5100);
    return (nh_time)(us * (double)NH_US);
}

/* What the pin does is not said: here it stands on 0.5 V behind 10 kiloohms, and that is how its
 * resistor is measured. */
static void set_up(nh_part *p, btn *s) {
    double volts = nh_volts(p, PIN_SR), ohms = volts < 0.499 ? 10e3 * fmax(volts, 0) / (0.5 - volts) : 5e6;
    if (ohms > 56e3) {
        nh_fault(p, "SR has more than 51 kiloohms to ground: the datasheet says nothing of how slow it is then");
        ohms = 51e3;
    }
    nh_time high_off = by_resistor(ohms, 2.4, 3.4, 9), low_off = by_resistor(ohms, 1.5, 2.4, 7);
    nh_time high_on = by_resistor(ohms, 3.4, 5.2, 15), low_on = by_resistor(ohms, 4.2, 6, 16);
    s->delay = low_off;
    s->later = high_off - low_off;
    s->dead = low_on - high_off;
    s->longer = high_on - low_off - s->dead;
}

static void go_on(nh_part *p, btn *s) {
    nh_time now = nh_now(p);
    if (!s->powered)
        return;
    nh_time told = ignored_ask(p, &s->ignored, nh_level(p, PIN_IN), !nh_level(p, PIN_INH), WHY);
    if (!nh_level(p, PIN_INH)) {
        bridge_off(p, &KIND, &s->b);
        s->awake = false;
        nh_load(p, PIN_VS, 7e-6);
        nh_tune(p, ELEM_SENSE_AMPS, 0);
        nh_wake_at(p, told);
        return;
    }
    if (!s->awake) {
        s->awake = true;
        s->error_ends = 0;
        nh_load(p, PIN_VS, 2.2e-3);
    }
    set_up(p, s); /* every time: when power comes the pin has not settled yet */
    kind k = KIND;
    k.delay = s->delay;
    k.later = s->later;
    k.dead = s->dead;
    k.longer = s->longer;
    bridge_ask(p, &k, &s->b, nh_level(p, PIN_IN) ? HIGH : LOW, OFF);
    bool turned = s->b.chopping, high = s->b.is[0] == HIGH;
    nh_time next = bridge_step(p, &k, &s->b);
    if (s->b.chopping && !turned)
        s->error_ends = now + 2 * TURNED;
    /* The solver knows a voltage of 12 V to within 6 mV, and that is an ampere here: the mean of
     * eight looks. A switch that closes just now still has the whole supply across it. */
    if (!high || s->b.is[0] != HIGH) {
        s->looks = 0;
        s->mean = 0;
    } else {
        double seen = fmax((nh_volts(p, PIN_VS) - nh_volts(p, PIN_OUT)) / HIGH_OHMS, 0);
        s->looks += s->looks < 8;
        s->mean += (seen - s->mean) / s->looks;
    }
    double amps = OFFSET + s->mean / RATIO;
    if (now < s->error_ends) {
        amps = MOST;
        next = earlier(next, s->error_ends);
    }
    nh_tune(p, ELEM_SENSE_AMPS, fmin(amps, MOST));
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    btn *s = state;
    *s = (btn){.powered = on};
    bridge_off(p, &KIND, &s->b);
    nh_tune(p, ELEM_SENSE_AMPS, 0);
    nh_pull(p, PIN_IN, NH_LOW);
    nh_pull(p, PIN_INH, NH_LOW);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model btn8982_model = {
    .name = "btn8982", .state_size = sizeof(btn), .power = power, .wake = wake, .edge = edge};
