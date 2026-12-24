/* memory.c - bytes behind an I2C bus. It refuses to write beyond `room` and to
 * be read from there. */
#include "nh_model.h"

typedef struct state {
    uint8_t bytes[256];
    uint16_t at;
    bool expects_address;
} state;

static uint16_t room(nh_part *p) {
    return (uint16_t)nh_param(p, PARAM_ROOM);
}

static bool start(nh_part *p, void *memory, int port, bool read) {
    state *s = memory;
    (void)port;
    s->expects_address = !read;
    return !read || s->at < room(p);
}

static bool write(nh_part *p, void *memory, int port, uint8_t byte) {
    state *s = memory;
    (void)port;
    if (s->expects_address) {
        s->expects_address = false;
        s->at = byte;
        return true;
    }
    if (s->at >= room(p)) {
        return false;
    }
    s->bytes[s->at++] = byte;
    return true;
}

static uint8_t read(nh_part *p, void *memory, int port) {
    state *s = memory;
    (void)port;
    return s->at < room(p) ? s->bytes[s->at++] : 0xff;
}

/* A call to all with 6 brings it back to its first byte. */
static bool general(nh_part *p, void *memory, int port, uint8_t byte) {
    state *s = memory;
    (void)p, (void)port;
    if (byte != 6) {
        return false;
    }
    s->at = 0;
    return true;
}

const nh_model memory = {
    .name = "memory",
    .state_size = sizeof(state),
    .i2c_start = start,
    .i2c_write = write,
    .i2c_read = read,
};

const nh_model slow_memory = {
    .name = "slow_memory",
    .state_size = sizeof(state),
    .i2c_start = start,
    .i2c_write = write,
    .i2c_read = read,
    .i2c_general = general,
};
