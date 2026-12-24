#include "nh_model.h"
#include <stdio.h>

#define HALF (500 * NH_NS)

typedef struct asker {
    bool was, busy;
    uint8_t half;
    uint16_t word, got;
} asker;

static void begin(nh_part *p, asker *a) {
    unsigned address = (unsigned)nh_stimulus(p, STIM_ADDRESS), data = (unsigned)nh_stimulus(p, STIM_DATA);
    bool write = nh_stimulus(p, STIM_WRITE) > 0.5;
    unsigned word = (write ? 0u : 1u << 15) | address << 9 | (write ? data : 0u);
    if (__builtin_parity(word) != (nh_stimulus(p, STIM_ODD) > 0.5))
        word |= 1u << 8;
    *a = (asker){.was = true, .busy = true, .word = (uint16_t)word};
    nh_drive(p, PIN_CS, NH_LOW);
    if (nh_stimulus(p, STIM_WORDS) > 0.5) {
        nh_msg m = nh_spi_word(word, 16, 2 * HALF, NH_CPHA);
        nh_send(p, PORT_BUS, &m);
    }
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    asker *a = state;
    (void)port;
    a->got = (uint16_t)nh_value(m);
    a->half = 32;
    nh_wake_at(p, nh_now(p) + HALF);
}

static void wake(nh_part *p, void *state) {
    asker *a = state;
    if (!a->busy) {
        bool go = nh_stimulus(p, STIM_GO) > 0.5;
        if (go && !a->was)
            begin(p, a);
        a->was = go;
        nh_wake_at(p,
                   a->busy && nh_stimulus(p, STIM_WORDS) > 0.5 ? NH_NEVER : nh_now(p) + (a->busy ? HALF : 10 * NH_US));
        return;
    }
    if (a->half == 32) {
        char text[40];
        int n = snprintf(text, sizeof text, "%02x:%02x/%02x ", a->word >> 9 & 63, a->got & 0xff, a->got >> 8);
        for (int i = 0; i < n; i++)
            nh_console(p, (uint8_t)text[i]);
        nh_drive(p, PIN_CS, NH_HIGH);
        a->busy = false;
    } else if (a->half % 2 == 0) {
        nh_drive(p, PIN_MOSI, a->word >> (15 - a->half / 2) & 1 ? NH_HIGH : NH_LOW);
        nh_drive(p, PIN_SCK, NH_HIGH);
    } else {
        a->got = (uint16_t)(a->got << 1 | nh_level(p, PIN_MISO));
        nh_drive(p, PIN_SCK, NH_LOW);
    }
    a->half++;
    nh_wake_at(p, nh_now(p) + HALF);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_drive(p, PIN_CS, NH_HIGH);
    nh_drive(p, PIN_SCK, NH_LOW);
    nh_drive(p, PIN_MOSI, NH_LOW);
    wake(p, state);
}

const nh_model asker_model = {
    .name = "asker", .state_size = sizeof(asker), .power = power, .wake = wake, .heard = heard};
