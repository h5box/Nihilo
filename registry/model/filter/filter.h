/* The digital filter of a sigma-delta converter: a load that is put on is all there after so many results. */
#ifndef FILTER_H
#define FILTER_H

/* What a filter of comb after comb, one for each result it remembers, makes of a step at the end of a period: the
 * share of each result is an Eulerian number by a factorial. Which filter a chip has its data sheet seldom says, only
 * how many results it needs, so the shares are an estimate, and that nothing is missing after that many is not. The
 * input is looked at once in a period: hum is not averaged away as in the chip. */
#define FILTER_MOST 6

typedef struct filter {
    double past[FILTER_MOST];
    int filled;
} filter;

/* What was before is forgotten: the converter waits until its filter is full again. */
static inline void filter_clear(filter *f) {
    f->filled = 0;
}

/* The result of `length` periods, 1 to FILTER_MOST, of which `x` is the last. */
static inline double filter_step(filter *f, int length, double x) {
    static const double SHARE[FILTER_MOST][FILTER_MOST] = {
        {1.0},
        {1.0 / 2, 1.0 / 2},
        {1.0 / 6, 4.0 / 6, 1.0 / 6},
        {1.0 / 24, 11.0 / 24, 11.0 / 24, 1.0 / 24},
        {1.0 / 120, 26.0 / 120, 66.0 / 120, 26.0 / 120, 1.0 / 120},
        {1.0 / 720, 57.0 / 720, 302.0 / 720, 302.0 / 720, 57.0 / 720, 1.0 / 720},
    };
    double sum = 0;
    for (int i = length - 1; i > 0; i--)
        f->past[i] = f->filled ? f->past[i - 1] : x;
    f->past[0] = x;
    f->filled = 1;
    /* From what changed, so that a level that rests comes out as it went in. */
    for (int i = 1; i < length; i++)
        sum += SHARE[length - 1][i] * (f->past[i] - x);
    return x + sum;
}

#endif
