/* sign.c - lamps in red, green and blue by turns. It can hang on its side, or show
 * nothing but the first of the colours. */
#include "nh_model.h"

static void frame(nh_part *p, const void *memory, nh_frame *out) {
    int on = (int)nh_stimulus(p, STIM_LAMPS);
    bool turned = nh_stimulus(p, STIM_TURNED) > 0;
    int colors = nh_stimulus(p, STIM_GREY) > 0 ? 1 : 3;
    (void)memory;
    out->width = turned ? 4 : 8;
    out->height = turned ? 8 : 4;
    out->rgb = colors == 3;
    for (int i = 0; i < 32; i++) {
        for (int color = 0; color < colors; color++) {
            out->pixels[i * colors + color] = i < on && i % 3 == color ? 200 : 0;
        }
    }
}

const nh_model sign = {.name = "sign", .frame = frame};
