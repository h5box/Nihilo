/* One message of 40 bits at 2 MHz, clock high at rest: data goes out with the falling edge and is taken with the
 * rising one. With `whole` the runtime carries five words of 8 bits, as it does for the SPI of a controller. */
#include "nh_model.h"
#include <stdio.h>

typedef struct master {
    int half; /* of the clock; -1 at rest */
    uint64_t out, in;
} master;

enum { HALF = 250 * NH_NS, BITS = 40 };

static void send_byte(nh_part *p, const master *m) {
    nh_msg word = nh_spi_word((uint32_t)(m->out >> (32 - m->half / 2)) & 0xff, 8, 2 * HALF, NH_CPHA | NH_CPOL);
    nh_send(p, PORT_BUS, &word);
}

static void wake(nh_part *p, void *state) {
    master *m = state;
    if (m->half < 0)
        return;
    if (m->half == 2 * BITS) {
        nh_drive(p, PIN_CSN, NH_HIGH);
        char text[16];
        int n = snprintf(text, sizeof text, "%02x.%08x ", (unsigned)(m->in >> 32), (unsigned)m->in);
        for (int i = 0; i < n; i++)
            nh_console(p, (uint8_t)text[i]);
        m->half = -1;
        return;
    }
    if (nh_stimulus(p, STIM_WHOLE) > 0.5) {
        send_byte(p, m);
        return;
    }
    if (m->half % 2 == 0) {
        nh_drive(p, PIN_SCK, NH_LOW);
        nh_drive(p, PIN_MOSI, m->out >> (BITS - 1 - m->half / 2) & 1 ? NH_HIGH : NH_LOW);
    } else {
        m->in = m->in << 1 | nh_level(p, PIN_MISO);
        nh_drive(p, PIN_SCK, NH_HIGH);
    }
    m->half++;
    nh_wake_at(p, nh_now(p) + HALF);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *word) {
    master *m = state;
    (void)port;
    m->in = m->in << 8 | (nh_value(word) & 0xff);
    m->half += 16;
    nh_wake_at(p, nh_now(p) + HALF);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    master *m = state;
    if (index != STIM_MESSAGE || m->half >= 0 || value < 1)
        return;
    m->out = (uint64_t)value;
    m->in = 0;
    m->half = 0;
    nh_drive(p, PIN_CSN, NH_LOW);
    nh_wake_at(p, nh_now(p) + HALF);
}

static void power(nh_part *p, void *state, bool on) {
    master *m = state;
    m->half = -1;
    if (!on)
        return;
    nh_drive(p, PIN_CSN, NH_HIGH);
    nh_drive(p, PIN_SCK, NH_HIGH);
    nh_drive(p, PIN_MOSI, NH_LOW);
}

const nh_model spi_master = {
    .name = "spi_master",
    .state_size = sizeof(master),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .heard = heard,
};
