/* sign.c - lamps in red, green and blue by turns. */
#include "nh_model.h"

static void frame(nh_part *p, const void *memory, nh_frame *out) {
    int on = (int)nh_stimulus(p, STIM_LAMPS);
    (void)memory;
    out->width = 8;
    out->height = 4;
    out->rgb = true;
    for (int i = 0; i < 32; i++) {
        for (int color = 0; color < 3; color++) {
            out->pixels[i * 3 + color] = i < on && i % 3 == color ? 200 : 0;
        }
    }
}

const nh_model sign = {.name = "sign", .frame = frame};
