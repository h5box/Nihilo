/* display.c - every byte written goes to the next eight pixels; a transfer
 * begins at the first. */
#include "nh_model.h"

#include <string.h>

typedef struct state {
    uint8_t bits[1024];
    uint32_t at, bytes;
} state;

static bool start(nh_part *p, void *memory, int port, bool read) {
    (void)p, (void)port;
    ((state *)memory)->at = 0;
    return !read;
}

static bool write(nh_part *p, void *memory, int port, uint8_t byte) {
    state *s = memory;
    (void)p, (void)port;
    s->bits[s->at++ % sizeof s->bits] = byte;
    s->bytes++;
    return true;
}

static void stop(nh_part *p, void *memory, int port) {
    (void)port;
    nh_note(p, "%u bytes", (unsigned)((state *)memory)->bytes);
}

static void frame(nh_part *p, const void *memory, nh_frame *out) {
    const state *s = memory;
    (void)p;
    out->width = 128;
    out->height = 64;
    out->rgb = false;
    for (int i = 0; i < 128 * 64; i++) {
        out->pixels[i] = s->bits[i / 8] >> (7 - i % 8) & 1 ? 255 : 0;
    }
}

const nh_model display = {
    .name = "display",
    .state_size = sizeof(state),
    .i2c_start = start,
    .i2c_write = write,
    .i2c_stop = stop,
    .frame = frame,
};
