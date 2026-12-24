/* sign.c - lamps in red, green and blue by turns. It can hang on its side, or show
 * nothing but the first of the colours, or as many lamps as say which device of a
 * chain it belongs to, or have a single colour all over. */
#include "nh_model.h"

static void frame(nh_part *p, const void *memory, nh_frame *out) {
    int on = nh_stimulus(p, STIM_NUMBERED) > 0 ? nh_node(p) + 1 : (int)nh_stimulus(p, STIM_LAMPS);
    bool turned = nh_stimulus(p, STIM_TURNED) > 0;
    int colors = nh_stimulus(p, STIM_GREY) > 0 ? 1 : 3;
    uint32_t all = (uint32_t)nh_stimulus(p, STIM_COLOR);
    (void)memory;
    out->width = turned ? 4 : 8;
    out->height = turned ? 8 : 4;
    out->rgb = colors == 3;
    /* The others are black already. */
    for (int i = 0; i < 32; i++) {
        for (int color = 0; color < colors; color++) {
            uint8_t some = i < on && i % 3 == color ? 200 : 0;
            uint8_t light = all ? (uint8_t)(all >> (16 - 8 * color)) : some;
            if (light) {
                out->pixels[i * colors + color] = light;
            }
        }
    }
}

const nh_model sign = {.name = "sign", .frame = frame};
