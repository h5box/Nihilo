/* TI AM26LV32E, after SLLS849E, table 8-1.
 *
 * An edge of either line through the middle of its swing makes it compare, and so does the clock every
 * LOOK. A signal that stays on one side of 1.6 V is therefore seen up to LOOK late. */
#include "nh_model.h"

#define DELAY (16 * NH_NS)
#define LOOK (5 * NH_US)
#define HALF_HYSTERESIS 0.0175 /* V, typical */
#define PROMISED 0.2           /* V */
#define CHANNELS 4

static const struct {
    int a, b, y;
} channels[CHANNELS] = {
    {PIN_1A, PIN_1B, PIN_1Y}, {PIN_2A, PIN_2B, PIN_2Y}, {PIN_3A, PIN_3B, PIN_3Y}, {PIN_4A, PIN_4B, PIN_4Y}};

typedef struct receiver {
    struct {
        bool high, wants, between, told;
        nh_time change;
    } of[CHANNELS];
    bool enabled;
    nh_time look;
} receiver;

static void compare(nh_part *p, receiver *r, bool resting) {
    for (int i = 0; i < CHANNELS; i++) {
        double apart = nh_volts(p, channels[i].a) - nh_volts(p, channels[i].b);
        bool wants = apart > (r->of[i].wants ? -HALF_HYSTERESIS : HALF_HYSTERESIS);
        /* An open pair is held at 0.1 V by the part itself. */
        bool between = apart < 0.05 && apart > -PROMISED;
        if (resting && between && r->of[i].between && !r->of[i].told) {
            nh_note(p, "%dA and %dB are only %.3f V apart, and below 0.2 V either way the output is not promised",
                    i + 1, i + 1, apart);
            r->of[i].told = true;
        }
        if (resting)
            r->of[i].between = between;
        if (wants != r->of[i].wants) {
            r->of[i].wants = wants;
            r->of[i].change = wants == r->of[i].high ? NH_NEVER : nh_now(p) + DELAY;
        }
    }
}

static void show(nh_part *p, receiver *r, bool all) {
    for (int i = 0; i < CHANNELS; i++) {
        bool due = r->of[i].change <= nh_now(p);
        if (due) {
            r->of[i].change = NH_NEVER;
            r->of[i].high = r->of[i].wants;
        }
        if (due || all)
            nh_drive(p, channels[i].y, !r->enabled ? NH_Z : r->of[i].high ? NH_HIGH : NH_LOW);
    }
    nh_time next = r->look;
    for (int i = 0; i < CHANNELS; i++)
        next = r->of[i].change < next ? r->of[i].change : next;
    nh_wake_at(p, next);
}

static bool enabled(nh_part *p) {
    return nh_level(p, PIN_G) || !nh_level(p, PIN_GN);
}

static void power(nh_part *p, void *state, bool on) {
    receiver *r = state;
    if (!on)
        return;
    r->enabled = enabled(p);
    compare(p, r, false);
    for (int i = 0; i < CHANNELS; i++)
        r->of[i].change = 0;
    r->look = nh_now(p) + LOOK;
    nh_load(p, PIN_VCC, 8e-3);
    show(p, r, true);
}

static void wake(nh_part *p, void *state) {
    receiver *r = state;
    if (nh_now(p) >= r->look) {
        compare(p, r, true);
        r->look = nh_now(p) + LOOK;
    }
    show(p, r, false);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    receiver *r = state;
    (void)high;
    bool gate = pin == PIN_G || pin == PIN_GN;
    if (gate)
        r->enabled = enabled(p);
    else
        compare(p, r, false);
    show(p, r, gate);
}

const nh_model am26lv32 = {
    .name = "am26lv32",
    .state_size = sizeof(receiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
