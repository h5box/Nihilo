/* ST L298, data sheet of January 2000. Four half bridges of bipolar transistors, each with its own input; an
 * enable for two of them. There are no diodes inside and nothing that limits a current.
 *
 * Not in here: the slopes of the currents (0.1 to 1 us), the turn-off when the chip is too hot (the check of the
 * ratings tells of that). */
#include "model/ignored/ignored.h"
#include "nh_model.h"

enum { HIGH_SIDE, LOW_SIDE };

/* A winding without diodes shows within this after a transistor has opened, and is looked for that often. */
#define WATCH (4 * NH_US)
#define LOOK (200 * NH_NS)
#define BEYOND 2.0 /* volts beyond ground or VS: a fast diode at 2 A leaves about 1 */

typedef struct l298 {
    bool powered, told, wanted[8], is[8];
    nh_time due[8], watched;
    ignored ignored[2];
} l298;

static const char *const WHY[2][2] = {{0, "Enable_A is low"}, {0, "Enable_B is low"}};

static const int OUTPUT[4] = {PIN_OUT_1, PIN_OUT_2, PIN_OUT_3, PIN_OUT_4};
static const int INPUT[4] = {PIN_INPUT_1, PIN_INPUT_2, PIN_INPUT_3, PIN_INPUT_4};
static const int ENABLE[2] = {PIN_ENABLE_A, PIN_ENABLE_B};
static const int SWITCH[8] = {ELEM_H1_CLOSED, ELEM_L1_CLOSED, ELEM_H2_CLOSED, ELEM_L2_CLOSED,
                              ELEM_H3_CLOSED, ELEM_L3_CLOSED, ELEM_H4_CLOSED, ELEM_L4_CLOSED};

/* Page 4, for the upper and the lower transistor: on and off after an input, on and off after an enable. */
static const nh_time DELAY[2][4] = {{2000 * NH_NS, 1500 * NH_NS, 300 * NH_NS, 3000 * NH_NS},
                                    {1600 * NH_NS, 700 * NH_NS, 250 * NH_NS, 2200 * NH_NS}};

/* Page 3, half of each number for one bridge. */
static void draws(nh_part *p) {
    double motor = 0, logic = 0;
    for (int i = 0; i < 2; i++) {
        bool on = nh_level(p, ENABLE[i]);
        int high = nh_level(p, INPUT[2 * i]) + nh_level(p, INPUT[2 * i + 1]);
        motor += on ? 6.5e-3 + high * 9.25e-3 : 2e-3;
        logic += on ? 12e-3 - high * 4.25e-3 : 3e-3;
    }
    nh_load(p, PIN_VS, motor);
    nh_load(p, PIN_VSS, logic);
}

static void look_for_diodes(nh_part *p, l298 *s) {
    for (int i = 0; i < 4 && !s->told; i++) {
        double volts = nh_volts(p, OUTPUT[i]);
        s->told = volts < -BEYOND || volts > nh_volts(p, PIN_VS) + BEYOND;
        if (s->told)
            nh_fault(p,
                     "a winding pushes Out_%d to %.0f V: the L298 has no diodes, each output needs a fast one to VS "
                     "and one to ground",
                     i + 1, volts);
    }
}

static void go_on(nh_part *p, l298 *s) {
    nh_time next = NH_NEVER;
    for (int i = 0; i < 8; i++) {
        if (s->wanted[i] != s->is[i] && nh_now(p) >= s->due[i]) {
            s->is[i] = s->wanted[i];
            nh_tune(p, SWITCH[i], s->is[i]);
            if (!s->is[i])
                s->watched = nh_now(p) + WATCH;
        }
        if (s->wanted[i] != s->is[i] && s->due[i] < next)
            next = s->due[i];
    }
    if (nh_now(p) < s->watched) {
        look_for_diodes(p, s);
        if (next > nh_now(p) + LOOK)
            next = nh_now(p) + LOOK;
    }
    for (int i = 0; i < 2; i++) {
        bool asks = nh_level(p, INPUT[2 * i]) != nh_level(p, INPUT[2 * i + 1]);
        nh_time told = ignored_ask(p, &s->ignored[i], asks, !nh_level(p, ENABLE[i]), WHY[i]);
        next = told < next ? told : next;
    }
    nh_wake_at(p, next);
}

static void ask(nh_part *p, l298 *s, bool by_enable) {
    if (!s->powered)
        return;
    for (int i = 0; i < 8; i++) {
        int side = i & 1;
        bool on = nh_level(p, ENABLE[i / 4]) && nh_level(p, INPUT[i / 2]) == (side == HIGH_SIDE);
        if (on == s->wanted[i])
            continue;
        s->wanted[i] = on;
        s->due[i] = nh_now(p) + DELAY[side][2 * by_enable + !on];
    }
    draws(p);
    go_on(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    l298 *s = state;
    *s = (l298){.powered = on};
    for (int i = 0; i < 8; i++)
        nh_tune(p, SWITCH[i], 0);
    if (!on) {
        nh_load(p, PIN_VS, 0);
        return;
    }
    for (int i = 0; i < 4; i++)
        nh_pull(p, INPUT[i], NH_LOW);
    for (int i = 0; i < 2; i++)
        nh_pull(p, ENABLE[i], NH_LOW);
    ask(p, s, true);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    ask(p, state, pin == PIN_ENABLE_A || pin == PIN_ENABLE_B);
}

const nh_model l298_model = {.name = "l298", .state_size = sizeof(l298), .power = power, .wake = wake, .edge = edge};
