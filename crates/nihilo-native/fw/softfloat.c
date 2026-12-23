/* softfloat.c - float and double for chips without floating point.
 *
 * IEEE 754, round to nearest even, subnormals included. NaNs come out as the
 * default NaN. The routines are written once, in softfloat.h, for both sizes.
 */
#define REP uint32_t
#define FP float
#define BITS 32
#define MANTISSA 23
#define BIAS 127
#define NAME(op) __##op##sf3
#define NAME2(op) __##op##sf2
#define FROM(type) __float##type##sf
#define PASTE_TO(type, to) __fix##type##sf##to
#define LOCAL(name) name##_sf
#include "softfloat.h"

#define REP uint64_t
#define FP double
#define BITS 64
#define MANTISSA 52
#define BIAS 1023
#define NAME(op) __##op##df3
#define NAME2(op) __##op##df2
#define FROM(type) __float##type##df
#define PASTE_TO(type, to) __fix##type##df##to
#define LOCAL(name) name##_df
#include "softfloat.h"

double __extendsfdf2(float f) {
    union {
        float f;
        uint32_t u;
    } a = {f};
    union {
        uint64_t u;
        double f;
    } r;
    uint64_t sign = (uint64_t)(a.u >> 31) << 63;
    uint32_t v = a.u & 0x7fffffff;
    int e = (int)(v >> 23);
    if (v > 0x7f800000)
        r.u = 0x7ff8000000000000;
    else if (e == 255)
        r.u = sign | 0x7ff0000000000000;
    else if (v == 0)
        r.u = sign;
    else {
        uint32_t m = v & 0x7fffff;
        if (e == 0)
            for (e = 1; !(m & 0x800000); m <<= 1)
                e--;
        r.u = sign | (uint64_t)(e + 1023 - 127) << 52 | (uint64_t)(m & 0x7fffff) << 29;
    }
    return r.f;
}

float __truncdfsf2(double d) {
    union {
        double f;
        uint64_t u;
    } a = {d};
    union {
        uint32_t u;
        float f;
    } r;
    uint32_t sign = (uint32_t)(a.u >> 63) << 31;
    uint64_t v = a.u & 0x7fffffffffffffff;
    int e = (int)(v >> 52) - 1023 + 127;
    if (v > 0x7ff0000000000000)
        r.u = 0x7fc00000;
    else if (v == 0 || e < -30)
        r.u = sign; /* less than half the smallest subnormal */
    else {
        uint64_t m = (v & 0xfffffffffffff) | 0x10000000000000;
        r.u = round_sf(sign, e, (uint32_t)(m >> 26) | ((m & 0x3ffffff) != 0));
    }
    return r.f;
}
