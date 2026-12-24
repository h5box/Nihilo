/* What the ear beside a loudspeaker of 8 ohm says of currents that are known. */
#include "bench.h"
#include "tone.h"

#include <stdio.h>

#include <string.h>

extern const nh_model speaker;

static void play(bench *b, double hertz, double peak, double constant, int tenths) {
    double from = (double)bench_now(b) / (double)NH_S;
    for (int i = 0; i < 2500 * tenths; i++) {
        bench_amps(b, ELEMENT_COIL, constant + peak * sin(TURN * hertz * (from + i * 40e-6)));
        bench_run(b, bench_now(b) + 40 * NH_US);
    }
}
static bench *new(double watts) {
    bench *b = bench_new(&speaker, 2);
    bench_param(b, PARAM_OHMS, 8);
    bench_param(b, PARAM_WATTS, watts);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_power(b, true);
    return b;
}
static const char *newest(bench *b) {
    static char line[80];
    const char *all = bench_said(b), *end = strrchr(all, '\n');
    const char *start = end;
    while (start && start > all && start[-1] != '\n')
        start--;
    snprintf(line, sizeof line, "%.*s", end ? (int)(end - start) : 0, start ? start : "");
    return line;
}

int main(void) {
    bench *b = new (3);
    play(b, 0, 0, 0, 2);
    CHECK(strcmp(bench_said(b), "silence\n") == 0);
    /* 0.25 A at the peak are 0.25 W in 8 ohm. */
    static const double HERTZ[] = {50, 440, 1000, 3000};
    static const char *SAID[] = {"tone 50 Hz 0.25 W", "tone 440 Hz 0.25 W", "tone 1000 Hz 0.25 W",
                                 "tone 3000 Hz 0.25 W"};
    for (int i = 0; i < 4; i++) {
        play(b, HERTZ[i], 0.25, 0, 3);
        CHECK(strcmp(newest(b), SAID[i]) == 0);
    }
    play(b, 3000, 0.5, 0, 3);
    CHECK(strcmp(newest(b), "tone 3000 Hz 1 W") == 0);
    play(b, 0, 0, 0, 2);
    CHECK(strcmp(newest(b), "silence") == 0 && bench_faults(b) == 0);
    /* Direct current is not heard, and does harm. */
    play(b, 0, 0, 0.1, 5);
    CHECK(strcmp(newest(b), "silence") == 0 && bench_faults(b) == 1);
    bench_free(b);
    b = new (0.5);
    play(b, 1000, 0.5, 0, 4);
    CHECK(bench_faults(b) == 0);
    play(b, 1000, 0.5, 0, 4);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
    return 0;
}
