/* One word of 16 bits at 5 MHz: data goes out with the rising clock and is taken with the falling one.
 * With `whole` the runtime carries it, as it does for the SPI of a controller. */
#include "nh_model.h"
#include <stdio.h>

typedef struct master {
    int half; /* of the clock; -1 at rest */
    uint16_t out, in;
} master;

enum { HALF = 100 * NH_NS, SETTLE = 200 * NH_NS };

static void wake(nh_part *p, void *state) {
    master *m = state;
    if (m->half < 0)
        return;
    if (m->half == 32) {
        nh_drive(p, PIN_NSCS, NH_HIGH);
        char text[8];
        int n = snprintf(text, sizeof text, "%03x ", m->in & 0x7ffu);
        for (int i = 0; i < n; i++)
            nh_console(p, (uint8_t)text[i]);
        m->half = -1;
        return;
    }
    if (m->half == 0 && nh_stimulus(p, STIM_WHOLE) > 0.5) {
        nh_msg message = nh_spi_word(m->out, 16, 2 * HALF, NH_CPHA);
        nh_send(p, PORT_BUS, &message);
        return;
    }
    if (m->half % 2 == 0) {
        nh_drive(p, PIN_SCLK, NH_HIGH);
        nh_drive(p, PIN_SDI, m->out >> (15 - m->half / 2) & 1 ? NH_HIGH : NH_LOW);
    } else {
        m->in = (uint16_t)(m->in << 1 | nh_level(p, PIN_SDO));
        nh_drive(p, PIN_SCLK, NH_LOW);
    }
    m->half++;
    nh_wake_at(p, nh_now(p) + HALF);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    master *m = state;
    if (index != STIM_WORD || m->half >= 0 || value < 1)
        return;
    m->out = (uint16_t)value;
    m->in = 0;
    m->half = 0;
    nh_drive(p, PIN_NSCS, NH_LOW);
    nh_wake_at(p, nh_now(p) + SETTLE);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *message) {
    master *m = state;
    (void)port;
    m->in = (uint16_t)nh_value(message);
    m->half = 32;
    nh_wake_at(p, nh_now(p) + SETTLE);
}

static void power(nh_part *p, void *state, bool on) {
    master *m = state;
    m->half = -1;
    if (!on)
        return;
    nh_drive(p, PIN_NSCS, NH_HIGH);
    nh_drive(p, PIN_SCLK, NH_LOW);
    nh_drive(p, PIN_SDI, NH_LOW);
}

const nh_model master_model = {
    .name = "master", .state_size = sizeof(master), .power = power, .wake = wake, .stimulus = stimulus, .heard = heard};
