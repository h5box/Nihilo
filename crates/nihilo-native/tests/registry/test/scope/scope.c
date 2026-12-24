/* scope.c - how long the input was high, and low before that. */
#include "nh_model.h"

typedef struct {
    nh_time rise, fall;
} seen;

static unsigned ns(nh_time t) {
    return (unsigned)((t + NH_NS / 2) / NH_NS);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    seen *s = state;
    nh_time now = nh_now(p);
    (void)pin;
    if (high) {
        nh_note(p, "low %u", ns(now - s->fall));
        s->rise = now;
    } else {
        nh_note(p, "high %u", ns(now - s->rise));
        s->fall = now;
    }
}

const nh_model scope = {.name = "scope", .state_size = sizeof(seen), .edge = edge};
