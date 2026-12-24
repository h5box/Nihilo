/* math.c - what clang makes of __builtin_sqrtf() and __builtin_fmaf(): one instruction where the chip has
 * floating point, and calls of these functions elsewhere. Both are rounded once, to the nearest.
 *
 * Firmware may define functions of these names itself, then these are not linked. */
#include <stdint.h>

float sqrtf(float), fmaf(float, float, float);

#if defined __ARM_FP && __ARM_FP & 4

float sqrtf(float v) {
    __asm__("vsqrt.f32 %0, %0" : "+t"(v));
    return v;
}

float fmaf(float x, float y, float z) {
    __asm__("vfma.f32 %0, %1, %2" : "+t"(z) : "t"(x), "t"(y));
    return z;
}

#else

float sqrtf(float v) {
    union {
        float f;
        uint32_t u;
    } a = {v};
    if (a.u << 1 == 0 || a.u == 0x7f800000)
        return v;
    if (a.u > 0x7f800000) {
        a.u = 0x7fc00000;
        return a.f;
    }
    int e = (int)(a.u >> 23);
    uint32_t m = a.u & 0x7fffff;
    if (e)
        m |= 0x800000;
    else
        for (e = 1; !(m & 0x800000); e--)
            m <<= 1;
    /* The root of m * 2^(e - 150), with an even exponent, bit by bit: 24 bits and one more */
    e -= 127;
    if (e & 1)
        m <<= 1;
    uint32_t root = 0, rest = 0;
    uint64_t left = (uint64_t)m << 25;
    for (int i = 0; i < 25; i++) {
        rest = rest << 2 | (uint32_t)(left >> 48 & 3);
        left <<= 2;
        root <<= 1;
        if (rest >= 2 * root + 1) {
            rest -= 2 * root + 1;
            root |= 1;
        }
    }
    /* A root lies never exactly between two numbers. */
    a.u = ((uint32_t)((e >> 1) + 127) << 23) + ((root + 1) >> 1) - 0x800000;
    return a.f;
}

/* The product is exact as a double. The sum is made odd if it is not exact, so that rounding it to a float
 * does what one rounding would have done (Boldo and Melquiond, 2008). */
float fmaf(float x, float y, float z) {
    double p = (double)x * (double)y, c = (double)z;
    union {
        double f;
        uint64_t u;
    } sum = {p + c};
    double part = sum.f - p, lost = (p - (sum.f - part)) + (c - part);
    if (sum.f - sum.f == 0 && lost != 0 && !(sum.u & 1))
        sum.u += (lost > 0) == (sum.f > 0) ? 1 : (uint64_t)-1;
    return (float)sum.f;
}

#endif
