#include "nh_model.h"

typedef struct store {
    uint8_t place;
    bool placed;
    uint8_t memory[256];
} store;

static void power(nh_part *p, void *state, bool on) {
    (void)p;
    store *r = state;
    for (int i = 0; on && i < 256; i++) {
        r->memory[i] = (uint8_t)~i;
    }
}
static bool start(nh_part *p, void *state, int port, bool read) {
    (void)p, (void)port;
    store *r = state;
    r->placed &= read;
    return true;
}
static bool write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)p, (void)port;
    store *r = state;
    if (!r->placed) {
        r->placed = true;
        r->place = byte;
        return true;
    }
    if (r->place >= 0x80) {
        return false;
    }
    r->memory[r->place++] = byte;
    return true;
}
static uint8_t read(nh_part *p, void *state, int port) {
    (void)p, (void)port;
    store *r = state;
    return r->memory[r->place++];
}
static void stop(nh_part *p, void *state, int port) {
    (void)p, (void)port;
    ((store *)state)->placed = false;
}
const nh_model registers = {
    .name = "registers",
    .state_size = sizeof(store),
    .power = power,
    .i2c_start = start,
    .i2c_write = write,
    .i2c_read = read,
    .i2c_stop = stop,
};
