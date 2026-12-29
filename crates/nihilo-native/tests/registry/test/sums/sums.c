/* sums.c - what nh_math.h has as well, but as somebody writes it who does not know that. */
#include "nh_model.h"

#include <math.h>

static void stimulus(nh_part *p, void *memory, int index, double x) {
    (void)memory;
    (void)index;
    const double more = fabs(x) + 1.5, share = x / 128;
    const double all[] = {
        sin(x),      cos(x),       tan(x),      asin(share), acos(share),        atan(x),       atan2(x, 3),
        sinh(share), cosh(share),  tanh(share), asinh(x),    acosh(more),        atanh(share),  exp(share),
        exp2(share), expm1(share), log(more),   log2(more),  log10(more),        log1p(more),   pow(more, share),
        cbrt(x),     hypot(x, 3),  erf(share),  erfc(share), expf((float)share), sinf((float)x)};
    for (size_t i = 0; i < sizeof all / sizeof *all; i++) {
        nh_note(p, "%.17g", all[i]);
    }
}

const nh_model sums = {.name = "sums", .stimulus = stimulus};
