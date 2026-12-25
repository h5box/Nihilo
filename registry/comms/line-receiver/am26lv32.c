/* TI AM26LV32E, after SLLS849E, table 8-1. The circuit compares the lines; this model switches the outputs
 * on and off, and says when a line at rest promises nothing. */
#include "nh_model.h"

#define LOOK (50 * NH_US)
#define PROMISED 0.2 /* V */
#define OPEN 0.05    /* V: an open pair is held at 0.1 V by the part itself */
#define CHANNELS 4

static const struct {
    int a, b, enable;
} channels[CHANNELS] = {{PIN_1A, PIN_1B, ELEM_ENABLE1_CLOSED},
                        {PIN_2A, PIN_2B, ELEM_ENABLE2_CLOSED},
                        {PIN_3A, PIN_3B, ELEM_ENABLE3_CLOSED},
                        {PIN_4A, PIN_4B, ELEM_ENABLE4_CLOSED}};

typedef struct receiver {
    bool between[CHANNELS], told[CHANNELS];
} receiver;

static void enable(nh_part *p, bool on) {
    for (int i = 0; i < CHANNELS; i++)
        nh_tune(p, channels[i].enable, on);
}

static bool enabled(nh_part *p) {
    return nh_level(p, PIN_G) || !nh_level(p, PIN_GN);
}

static void look(nh_part *p, void *state) {
    receiver *r = state;
    for (int i = 0; i < CHANNELS; i++) {
        double apart = nh_volts(p, channels[i].a) - nh_volts(p, channels[i].b);
        bool between = apart < OPEN && apart > -PROMISED;
        if (between && r->between[i] && !r->told[i]) {
            nh_note(p, "%dA and %dB are only %.3f V apart, and below 0.2 V either way the output is not promised",
                    i + 1, i + 1, apart);
            r->told[i] = true;
        }
        r->between[i] = between;
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    enable(p, on && enabled(p));
    if (!on)
        return;
    nh_load(p, PIN_VCC, 8e-3);
    look(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)pin, (void)high;
    enable(p, enabled(p));
}

const nh_model am26lv32 = {
    .name = "am26lv32",
    .state_size = sizeof(receiver),
    .power = power,
    .wake = look,
    .edge = edge,
};
