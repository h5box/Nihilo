/* One word of 16 bits at 5 MHz: data goes out with the rising clock and is taken with the falling one. */
#include "nh_model.h"
#include <stdio.h>

typedef struct master {
    int half; /* of the clock; -1 at rest */
    uint16_t out, in;
} master;

enum { HALF = 100 * NH_NS, SETTLE = 500 * NH_NS };

static void wake(nh_part *p, void *state) {
    master *m = state;
    if (m->half < 0)
        return;
    if (m->half == 32) {
        nh_drive(p, PIN_CS, NH_HIGH);
        char text[9];
        int n = snprintf(text, sizeof text, "%04x ", m->in);
        for (int i = 0; i < n; i++)
            nh_console(p, (uint8_t)text[i]);
        m->half = -1;
        return;
    }
    if (m->half % 2 == 0) {
        nh_drive(p, PIN_CLK, NH_HIGH);
        nh_drive(p, PIN_MOSI, m->out >> (15 - m->half / 2) & 1 ? NH_HIGH : NH_LOW);
    } else {
        m->in = (uint16_t)(m->in << 1 | nh_level(p, PIN_MISO));
        nh_drive(p, PIN_CLK, NH_LOW);
    }
    m->half++;
    nh_wake_at(p, nh_now(p) + (m->half == 32 ? SETTLE : HALF));
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    master *m = state;
    (void)index;
    if (m->half >= 0 || value < 0)
        return;
    m->out = (uint16_t)value;
    m->in = 0;
    m->half = 0;
    nh_drive(p, PIN_CS, NH_LOW);
    nh_wake_at(p, nh_now(p) + SETTLE);
}

static void power(nh_part *p, void *state, bool on) {
    master *m = state;
    m->half = -1;
    if (!on)
        return;
    nh_drive(p, PIN_CS, NH_HIGH);
    nh_drive(p, PIN_CLK, NH_LOW);
    nh_drive(p, PIN_MOSI, NH_LOW);
}

const nh_model master_model = {
    .name = "master", .state_size = sizeof(master), .power = power, .wake = wake, .stimulus = stimulus};
