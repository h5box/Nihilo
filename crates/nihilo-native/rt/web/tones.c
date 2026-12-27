/* tones.c - small.c as it is, and what some of its pins do: a tone is what a pin that drives a sounder repeats. */
#include "page.h"

#define nh_circuit_drive nh_small_drive
#include "small.c"
#undef nh_circuit_drive

/* The deepest tone that is one. Below it one hears single clicks. */
#define DEEPEST_PERIOD (50 * NH_MS)

typedef struct heard_tone {
    int pin;
    bool high;
    nh_time rose, before, fell;
} heard_tone;
static heard_tone heard[NH_TONES];
static int heard_count;

bool nh_tone_watch(int pin) {
    if (heard_count == NH_TONES) {
        return false;
    }
    heard[heard_count++] = (heard_tone){.pin = pin};
    return true;
}

uint64_t *nh_page_edges;

void nh_circuit_drive(nh_circuit *c, nh_time t, int pin, nh_out out) {
    nh_page_edges[pin] += nh_clocked;
    for (heard_tone *k = heard; k < heard + heard_count; k++) {
        if (k->pin != pin || k->high == (out == NH_HIGH)) {
            continue;
        }
        k->high = !k->high;
        if (k->high) {
            k->before = k->rose;
            k->rose = t;
        } else {
            k->fell = t;
        }
    }
    nh_small_drive(c, t, pin, out);
}

double nh_tone(int pin, nh_time t, double *duty) {
    *duty = 0;
    for (const heard_tone *k = heard; k < heard + heard_count; k++) {
        nh_time period = k->rose - k->before, last = k->rose > k->fell ? k->rose : k->fell;
        if (k->pin != pin || !k->before || period <= 0 || period > DEEPEST_PERIOD) {
            continue;
        }
        /* It is over when the next edge does not come. */
        if (t - last > period + period / 4) {
            return 0;
        }
        nh_time high = k->fell > k->rose ? k->fell - k->rose : k->fell - k->before;
        *duty = (double)high / (double)period;
        return 1e12 / (double)period;
    }
    return 0;
}
