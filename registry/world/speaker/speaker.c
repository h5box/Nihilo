/* What a person beside a loudspeaker would say, and what its coil does not forgive.
 *
 * It looks at the current 27 000 times in a second, so tones above some 5 kHz and pulses that only the
 * coil smooths are not heard right. Of a mixture it tells how often it goes up through
 * zero. Every tenth of a second it says what it hears, if that is something else than before. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>
#include <stdio.h>

/* No round part of the 1/48 ms between two samples of music: with 40 us it met the same steps of such a tone again and
 * again, and told up to 4 % more or less power, by when it began. */
#define EACH (37 * NH_US)
enum { WINDOW = 2703 }; /* a tenth of a second */
#define HEARD 1e-3      /* W; an estimate, some 50 dB in a metre */
#define CONSTANT_AMPS 0.03
#define TOO_LONG 5 /* windows */

typedef struct ear {
    double sum, squares;
    double hertz, watts; /* what was said last */
    int n, first, last, times;
    int still, hot; /* windows with direct current, with too much power */
    bool up, said;
} ear;

static void say(nh_part *p, ear *e, double hertz, double watts) {
    char text[64];
    if (hertz > 0) {
        /* Steps of 2 to 5 %. */
        double ten = nh_pow(10, floor(nh_log10(hertz * 1.03))), lead = hertz * 1.03 / ten;
        double step = ten * (lead < 2 ? 0.05 : lead < 5 ? 0.1 : 0.2);
        snprintf(text, sizeof text, "tone %.0f Hz %.2g W\n", step * floor(hertz / step + 0.5), watts);
    } else {
        snprintf(text, sizeof text, "silence\n");
    }
    for (const char *c = text; *c; c++)
        nh_console(p, (uint8_t)*c);
    e->hertz = hertz;
    e->watts = watts;
    e->said = true;
}

static void judge(nh_part *p, ear *e) {
    double ohms = nh_param(p, PARAM_OHMS), mean = e->sum / WINDOW;
    double watts = (e->squares / WINDOW - mean * mean) * ohms;
    double hertz = e->times > 1 ? (e->times - 1) / ((e->last - e->first) * (double)EACH / (double)NH_S) : 0;
    if (watts < HEARD)
        hertz = watts = 0;
    e->still = fabs(mean) > CONSTANT_AMPS ? e->still + 1 : 0;
    if (e->still == 3)
        nh_fault(p,
                 "direct current of %.2f A through the loudspeaker: it pushes the cone to one side and heats the coil",
                 fabs(mean));
    e->hot = watts > nh_param(p, PARAM_WATTS) ? e->hot + 1 : 0;
    if (e->hot == TOO_LONG)
        nh_fault(p, "%.2g W for a loudspeaker of %.2g W", watts, nh_param(p, PARAM_WATTS));
    if (!e->said || (hertz > 0) != (e->hertz > 0) || fabs(hertz - e->hertz) > 0.03 * e->hertz ||
        fabs(watts - e->watts) > 0.3 * e->watts)
        say(p, e, hertz, watts);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + EACH);
}

static void wake(nh_part *p, void *state) {
    ear *e = state;
    double amps = nh_amps(p, ELEMENT_COIL);
    double least = sqrt(HEARD / nh_param(p, PARAM_OHMS)) / 2;
    e->sum += amps;
    e->squares += amps * amps;
    if (e->up ? amps < -least : amps > least) {
        e->up = !e->up;
        if (e->up) {
            e->first = e->times ? e->first : e->n;
            e->last = e->n;
            e->times++;
        }
    }
    if (++e->n == WINDOW) {
        judge(p, e);
        e->sum = e->squares = 0;
        e->n = e->times = 0;
    }
    nh_wake_at(p, nh_now(p) + EACH);
}

const nh_model speaker = {
    .name = "speaker",
    .state_size = sizeof(ear),
    .power = power,
    .wake = wake,
};
