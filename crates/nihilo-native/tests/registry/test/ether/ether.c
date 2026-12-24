#include "nh_model.h"

typedef struct ether_state {
    uint8_t count;
    uint8_t text[64];
} ether_state;

static void power(nh_part *p, void *state, bool on) {
    (void)p, (void)state, (void)on;
}

static void console(nh_part *p, void *state, uint8_t byte) {
    ether_state *e = state;
    e->text[e->count++] = byte;
    if (byte == '.') {
        nh_radio(p, e->text, e->count);
        e->count = 0;
    }
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    (void)state;
    nh_note(p, "%.*s", (int)length, (const char *)bytes);
    if (length && bytes[0] == '?')
        nh_radio(p, "yes.", 4);
}

const nh_model ether = {
    .name = "ether",
    .state_size = sizeof(ether_state),
    .power = power,
    .console = console,
    .radio = radio,
};
