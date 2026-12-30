/* floats.c - mathematics for `float`, worked out as `double` and rounded once more, as good as it needs to be: for a
 * page, and for a program whose models ask the C library for more than one result, see host.rs. */
#include <math.h>

#define ONE(name)                                                                                                      \
    float name##f(float x) {                                                                                           \
        return (float)name(x);                                                                                         \
    }
#define TWO(name)                                                                                                      \
    float name##f(float x, float y) {                                                                                  \
        return (float)name(x, y);                                                                                      \
    }
ONE(acos)
ONE(asin)
ONE(atan)
ONE(cos)
ONE(sin)
ONE(tan)
ONE(cosh)
ONE(sinh)
ONE(tanh)
ONE(acosh)
ONE(asinh)
ONE(atanh)
ONE(exp)
ONE(exp2)
ONE(expm1)
ONE(log)
ONE(log10)
ONE(log1p)
ONE(log2)
ONE(cbrt)
ONE(erf)
ONE(erfc)
TWO(atan2)
TWO(pow)

#ifndef NH_PAGE
/* The header has a function of that name for whoever asks, so the one for the linker is called otherwise here. */
#ifdef _WIN32
#define HYPOT "_hypot"
#else
#define HYPOT "hypot"
#endif
double nh_hypot(double x, double y);
double of_two(double x, double y) __asm__(HYPOT);
float of_two_floats(float x, float y) __asm__(HYPOT "f");
double of_two(double x, double y) {
    return nh_hypot(x, y);
}
float of_two_floats(float x, float y) {
    return (float)nh_hypot(x, y);
}
/* The compiler makes these of a sine and a cosine of the same angle. */
void sincos(double x, double *sine, double *cosine);
void sincosf(float x, float *sine, float *cosine);
void sincos(double x, double *sine, double *cosine) {
    *sine = sin(x);
    *cosine = cos(x);
}
void sincosf(float x, float *sine, float *cosine) {
    *sine = sinf(x);
    *cosine = cosf(x);
}
#endif
