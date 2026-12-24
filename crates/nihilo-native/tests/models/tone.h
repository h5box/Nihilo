/* tone.h - what an analyser says of an output: the strength of a tone and its distortion. */
#ifndef TONE_H
#define TONE_H

#include <math.h>

#define TURN 6.283185307179586

typedef struct tone {
    double sine, cosine, squares, sum;
    int n;
} tone;

/* One of the values of a whole number of periods, at `turns` periods from the first. */
static inline void tone_add(tone *t, double turns, double value) {
    t->sine += value * sin(TURN * turns);
    t->cosine += value * cos(TURN * turns);
    t->squares += value * value;
    t->sum += value;
    t->n++;
}
static inline double tone_peak(const tone *t) {
    return 2 * hypot(t->sine, t->cosine) / t->n;
}
/* THD+N: everything but the tone itself, against the tone. */
static inline double tone_distortion(const tone *t) {
    double mean = t->sum / t->n, own = tone_peak(t) * tone_peak(t) / 2;
    double rest = t->squares / t->n - mean * mean - own;
    return sqrt((rest > 0 ? rest : 0) / own);
}
/* W into a resistor, all that is not direct current. */
static inline double tone_watts(const tone *t, double ohms) {
    double mean = t->sum / t->n;
    return (t->squares / t->n - mean * mean) / ohms;
}

#endif
