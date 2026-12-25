/* nh_math.h - transcendental functions with the same result everywhere.
 *
 * The C library chooses its implementation by processor, and two runs of one
 * simulation have to agree to the last bit. These are good to about 1e-15 and
 * never return an infinity: exp stops at e^700, log at log(1e-300).
 */
#ifndef NH_MATH_H
#define NH_MATH_H

#include <math.h>
#include <stdint.h>
#include <string.h>

/* 2^(i/32) */
extern const double nh_power_of_two[32];
/* 64 centres of the mantissa between 0.6875 and 1.375: value, 1/value, ln */
extern const struct nh_log_entry {
    double centre, inverse, log;
} nh_log_of[64];

static inline uint64_t nh_bits(double x) {
    uint64_t b;
    memcpy(&b, &x, sizeof b);
    return b;
}
static inline double nh_double(uint64_t b) {
    double x;
    memcpy(&x, &b, sizeof x);
    return x;
}

static inline double nh_exp(double x) {
    if (!(x > -700))
        return x != x ? x : 0;
    if (x > 700)
        x = 700;
    /* x = k ln2/32 + r; adding 1.5 * 2^52 rounds k to an integer that then
     * stands in the low bits. */
    const double shift = 0x1.8p52;
    double k = x * 46.16624130844683 + shift;
    uint64_t n = nh_bits(k);
    k -= shift;
    double r = x - k * 2.166084937925916e-02 - k * 1.3239129268154012e-11;
    double r2 = r * r;
    double p = r + r2 * (0.5 + r * (1.0 / 6)) + r2 * r2 * (1.0 / 24 + r * (1.0 / 120) + r2 * (1.0 / 720));
    double t = nh_power_of_two[n & 31];
    return nh_double(nh_bits(t + t * p) + ((n >> 5) << 52));
}

/* Natural logarithm of a positive number. */
static inline double nh_log(double x) {
    if (!(x > 1e-300))
        return x != x ? x : -690.7755278982137;
    /* x = 2^e z with z in 0.6875 .. 1.375, z = c (1 + r) */
    uint64_t b = nh_bits(x), from = b - 0x3fe6000000000000u;
    int64_t e = (int64_t)from >> 52;
    const struct nh_log_entry *c = &nh_log_of[(from >> 46) & 63];
    double z = nh_double(b - (from & 0xfff0000000000000u));
    double r = (z - c->centre) * c->inverse, r2 = r * r;
    double p = r2 * (-0.5 + r * (1.0 / 3) + r2 * (-0.25 + r * 0.2 + r2 * (-1.0 / 6 + r * (1.0 / 7) - r2 * 0.125)));
    double whole = (double)e;
    return whole * 0.693147180559663 + (c->log + (whole * 2.8235290563031577e-13 + (r + p)));
}

double nh_atan(double x);
/* The angle of a point, -pi to pi; 0 for the origin. */
double nh_atan2(double y, double x);
double nh_asin(double x);
/* Of radians, good to 1e-15 as a number, not of what is left near a root. */
double nh_sin(double x);
double nh_cos(double x);
/* Sine of a whole turn: nh_sin_turns(0.25) = 1. */
double nh_sin_turns(double turns);

/* Whole powers to 64 by products. Of other ones the base has to be above 0, else it is 0. */
double nh_pow(double base, double power);
double nh_log2(double x);
double nh_log10(double x);

/* A length: for sizes from 1e-150 to 1e150. The square root is exact to the last bit on every processor. */
static inline double nh_hypot(double x, double y) {
    return sqrt(x * x + y * y);
}

/* ln(1 + e^u), and its slope 1 / (1 + e^-u). */
static inline double nh_softplus(double u, double *slope) {
    double a = fabs(u);
    if (a > 40) {
        *slope = u > 0;
        return u > 0 ? u : 0;
    }
    double e = nh_exp(-a);
    double inverse = 1 / (1 + e);
    double tail = e < 1e-4 ? e * (1 - e * (0.5 - e * (1.0 / 3))) : nh_log(1 + e);
    *slope = u > 0 ? inverse : e * inverse;
    return u > 0 ? u + tail : tail;
}

/* Wright omega: the w with w + ln w = z. */
static inline double nh_omega(double z) {
    double w;
    if (z < -8) {
        /* w = e^z - w^2 + ..: the series of the Lambert function */
        double e = nh_exp(z);
        return e * (1 - e * (1 - e * (1.5 - e * (8.0 / 3))));
    }
    if (z < 1) {
        double e = nh_exp(z);
        w = e / (1 + e * (1 - 0.36 * e / (1 + e)));
    } else {
        double l = nh_log(z);
        w = z - l + l / z;
    }
    /* Two steps of fourth order (Fritsch, Shafer and Crowley). */
    for (int i = 0; i < 2; i++) {
        double r = z - w - nh_log(w), one = 1 + w, t = one * (one + (2.0 / 3) * r);
        w *= 1 + r / one * (t - 0.5 * r) / (t - r);
        if (fabs(r) < 1e-3)
            break;
    }
    return w;
}

#endif
