/* math.h - C11 7.12 for double and float, from ucrtbase.dll. See stdlib.h. */
#ifndef NH_WINDOWS_MATH_H
#define NH_WINDOWS_MATH_H

#define HUGE_VAL (__builtin_huge_val())
#define INFINITY (__builtin_inff())
#define NAN (__builtin_nanf(""))
#define M_PI 3.14159265358979323846
#define M_PI_2 1.57079632679489661923
#define M_PI_4 0.78539816339744830962
#define M_E 2.7182818284590452354
#define M_LN2 0.69314718055994530942
#define M_LN10 2.30258509299404568402
#define M_SQRT2 1.41421356237309504880

#define FP_NAN 0
#define FP_INFINITE 1
#define FP_ZERO 2
#define FP_SUBNORMAL 3
#define FP_NORMAL 4
#define fpclassify(x) __builtin_fpclassify(FP_NAN, FP_INFINITE, FP_NORMAL, FP_SUBNORMAL, FP_ZERO, x)
#define isfinite(x) ((int)__builtin_isfinite(x))
#define isinf(x) ((int)__builtin_isinf(x))
#define isnan(x) ((int)__builtin_isnan(x))
#define isnormal(x) ((int)__builtin_isnormal(x))
#define signbit(x) ((int)__builtin_signbit(x))

#define NH_ONE(name)                                                                                                   \
    double name(double x);                                                                                             \
    float name##f(float x)
#define NH_TWO(name)                                                                                                   \
    double name(double x, double y);                                                                                   \
    float name##f(float x, float y)
/* clang needs no function for the first. */
NH_ONE(fabs);
NH_ONE(acos);
NH_ONE(asin);
NH_ONE(atan);
NH_ONE(cos);
NH_ONE(sin);
NH_ONE(tan);
NH_ONE(cosh);
NH_ONE(sinh);
NH_ONE(tanh);
NH_ONE(acosh);
NH_ONE(asinh);
NH_ONE(atanh);
NH_ONE(exp);
NH_ONE(exp2);
NH_ONE(expm1);
NH_ONE(log);
NH_ONE(log10);
NH_ONE(log1p);
NH_ONE(log2);
NH_ONE(cbrt);
NH_ONE(sqrt);
NH_ONE(erf);
NH_ONE(erfc);
NH_ONE(ceil);
NH_ONE(floor);
NH_ONE(trunc);
NH_ONE(round);
NH_ONE(rint);
NH_ONE(nearbyint);
NH_TWO(atan2);
NH_TWO(pow);
NH_TWO(fmod);
NH_TWO(remainder);
NH_TWO(copysign);
NH_TWO(fdim);
NH_TWO(fmax);
NH_TWO(fmin);
NH_TWO(nextafter);
#undef NH_ONE
#undef NH_TWO

double ldexp(double x, int e);
double frexp(double x, int *e);
double modf(double x, double *whole);
double fma(double x, double y, double z);
float fmaf(float x, float y, float z);
long lrint(double x);
long lround(double x);
long long llrint(double x);
long long llround(double x);
long lrintf(float x);
long lroundf(float x);
double _hypot(double x, double y);
float _hypotf(float x, float y);

/* Names the library has no function for. */
static inline __attribute__((unused)) double hypot(double x, double y) {
    return _hypot(x, y);
}
static inline __attribute__((unused)) float hypotf(float x, float y) {
    return _hypotf(x, y);
}
static inline __attribute__((unused)) float ldexpf(float x, int e) {
    return (float)ldexp(x, e);
}

#endif
