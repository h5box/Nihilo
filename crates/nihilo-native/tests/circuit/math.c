/* Compares nh_math.h with the long double functions of the C library. Prints the
 * largest error of each and fails above its limit. */
#include "nh_math.h"
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t seed = 0x9e3779b97f4a7c15u;
static double uniform(double lo, double hi) {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    return lo + (hi - lo) * (double)(seed >> 11) * 0x1p-53;
}

static bool good = true;
static void report(const char *what, double worst, double limit) {
    printf("%-22s %.2e (limit %.0e)\n", what, worst, limit);
    good = good && worst < limit;
}
static double relative(double got, long double want) {
    return (double)fabsl(((long double)got - want) / want);
}
static double omega_error(double z) {
    /* w + ln w = z, so an error of w shows as that of w + ln w - z times w/(1+w). */
    long double w = nh_omega(z);
    return (double)fabsl((w + logl(w) - (long double)z) / (1 + w));
}

int main(void) {
    double exp_worst = 0, log_worst = 0, near_worst = 0, atan_worst = 0, sin_worst = 0, omega_worst = 0, soft_worst = 0,
           slope_worst = 0;
    for (int i = 0; i < 2000000; i++) {
        double x = uniform(-690, 690), y = exp(uniform(-600, 600)), e = uniform(-0.4, 0.4);
        exp_worst = fmax(exp_worst, relative(nh_exp(x), expl(x)));
        log_worst = fmax(log_worst, (double)fabsl((nh_log(y) - logl(y)) / fmaxl(1, fabsl(logl(y)))));
        near_worst = fmax(near_worst, (double)fabsl(nh_log(1 + e * 1e-3) - logl(1 + e * 1e-3)));
        double t = uniform(-1, 1) * exp(uniform(-20, 20));
        atan_worst = fmax(atan_worst, relative(nh_atan(t), atanl(t)));
        double turns = uniform(-3, 3);
        sin_worst =
            fmax(sin_worst, (double)fabsl(nh_sin_turns(turns) - sinl(2 * 3.14159265358979323846264338L * turns)));
        double z = i & 1 ? uniform(-60, 60) : uniform(-100, 40000);
        omega_worst = fmax(omega_worst, omega_error(z));
        double u = uniform(-45, 45), slope, s = nh_softplus(u, &slope);
        soft_worst = fmax(soft_worst, u > -39 ? relative(s, log1pl(expl(u))) : 0);
        slope_worst = fmax(slope_worst, (double)fabsl(slope - 1 / (1 + expl(-(long double)u))));
    }
    report("exp, relative", exp_worst, 3e-15);
    report("log, relative", log_worst, 1e-15);
    report("log near 1, absolute", near_worst, 1e-18);
    report("atan, relative", atan_worst, 1e-15);
    report("sin, absolute", sin_worst, 1e-14);
    report("omega, relative", omega_worst, 1e-11);
    report("softplus, relative", soft_worst, 1e-11);
    report("its slope, absolute", slope_worst, 1e-14);
    /* The ends of the range. */
    bool ends = nh_exp(-1e6) == 0 && nh_exp(1e6) < 2e304 && nh_log(0) < -690 && nh_omega(-1e9) == 0 &&
                nh_atan(1e300) < 1.6 && nh_exp(0) == 1 && nh_log(1) == 0;
    if (!ends)
        puts("wrong at the ends");
    return good && ends ? 0 : 1;
}
