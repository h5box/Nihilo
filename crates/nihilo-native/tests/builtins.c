/* Compares fw/builtins.c and fw/softfloat.c with what the host computes. */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define memcpy own_memcpy
#define memmove own_memmove
#define memset own_memset
#define memcmp own_memcmp
#include "../fw/builtins.c"
#undef memcpy
#undef memmove
#undef memset
#undef memcmp
#include "../fw/softfloat.c"
#define sqrtf own_sqrtf
#define fmaf own_fmaf
#include "../fw/math.c"
#undef sqrtf
#undef fmaf

static uint64_t state = 0x9e3779b97f4a7c15;
static uint64_t dice(void) {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state * 0x2545f4914f6cdd1d;
}

/* Integers of every size, and the corners. */
static uint64_t integer(void) {
    uint64_t v = dice() >> (dice() & 63), kind = dice() & 15;
    return kind == 0 ? 0 : kind == 1 ? ~v : kind == 2 ? (uint64_t)1 << (dice() & 63) : kind == 3 ? -v : v;
}

static double as_double(uint64_t u) {
    double d;
    memcpy(&d, &u, 8);
    return d;
}
static uint64_t bits_of(double d) {
    uint64_t u;
    memcpy(&u, &d, 8);
    return d != d ? 1 : u;
}
static float as_float(uint32_t u) {
    float f;
    memcpy(&f, &u, 4);
    return f;
}
static uint32_t bits_of_float(float f) {
    uint32_t u;
    memcpy(&u, &f, 4);
    return f != f ? 1 : u;
}

/* Any pattern, often with exponents close to another one's or at the ends. */
static uint64_t pattern(uint64_t near) {
    uint64_t m = dice() >> 12, sign = dice() << 63, e = dice() & 0x7ff, kind = dice() & 15;
    if (kind < 6)
        e = ((near >> 52) + (dice() & 127) - 63) & 0x7ff;
    else if (kind == 6)
        e = 0;
    else if (kind == 7)
        e = 0x7ff, m &= dice() & 1 ? 0 : ~(uint64_t)0;
    else if (kind == 8)
        e = 0, m = 0;
    if ((dice() & 7) == 0)
        m = (m >> 40) << 40;
    return sign | e << 52 | m;
}
static uint32_t pattern_float(uint32_t near) {
    uint64_t d = pattern((uint64_t)(near >> 23 & 255) << 52);
    return (uint32_t)(d >> 32 & 0x80000000) | (uint32_t)(d >> 52 & 255) << 23 | (uint32_t)(d >> 29 & 0x7fffff);
}

static void fail(const char *what, uint64_t a, uint64_t b, uint64_t got, uint64_t want) {
    printf("%s(%llx, %llx) = %llx, not %llx\n", what, (unsigned long long)a, (unsigned long long)b,
           (unsigned long long)got, (unsigned long long)want);
    exit(1);
}
#define SAME(what, a, b, got, want)                                                                                    \
    do {                                                                                                               \
        uint64_t g_ = (uint64_t)(got), w_ = (uint64_t)(want);                                                          \
        if (g_ != w_)                                                                                                  \
            fail(what, (uint64_t)(a), (uint64_t)(b), g_, w_);                                                          \
    } while (0)

static int sign_of(int v) {
    return (v > 0) - (v < 0);
}
static int order(double a, double b, int nan) {
    return a != a || b != b ? nan : (a > b) - (a < b);
}

int main(int argc, char **argv) {
    long rounds = argc > 1 ? atol(argv[1]) : 1000000;
    for (long i = 0; i < rounds; i++) {
        uint64_t a = integer(), b = integer();
        uint32_t x = (uint32_t)a, y = (uint32_t)b;
        int64_t sa = (int64_t)a, sb = (int64_t)b;
        int32_t sx = (int32_t)x, sy = (int32_t)y;
        int n = (int)(b & 63);
        SAME("mulsi", x, y, __mulsi3(x, y), x * y);
        SAME("muldi", a, b, __muldi3(a, b), a * b);
        SAME("ashldi", a, n, __ashldi3(a, n), a << n);
        SAME("lshrdi", a, n, __lshrdi3(a, n), a >> n);
        SAME("ashrdi", a, n, __ashrdi3(sa, n), sa >> n);
        if (y) {
            SAME("udivsi", x, y, __udivsi3(x, y), x / y);
            SAME("umodsi", x, y, __umodsi3(x, y), x % y);
            if (!(sx == INT32_MIN && sy == -1)) {
                SAME("divsi", x, y, __divsi3(sx, sy), sx / sy);
                SAME("modsi", x, y, __modsi3(sx, sy), sx % sy);
            }
        }
        if (b) {
            SAME("udivdi", a, b, __udivdi3(a, b), a / b);
            SAME("umoddi", a, b, __umoddi3(a, b), a % b);
            if (!(sa == INT64_MIN && sb == -1)) {
                SAME("divdi", a, b, __divdi3(sa, sb), sa / sb);
                SAME("moddi", a, b, __moddi3(sa, sb), sa % sb);
            }
        }
        if (x) {
            SAME("clzsi", x, 0, __clzsi2(x), __builtin_clz(x));
            SAME("ctzsi", x, 0, __ctzsi2(x), __builtin_ctz(x));
        }
        if (a) {
            SAME("clzdi", a, 0, __clzdi2(a), __builtin_clzll(a));
            SAME("ctzdi", a, 0, __ctzdi2(a), __builtin_ctzll(a));
        }
        SAME("popcountsi", x, 0, __popcountsi2(x), __builtin_popcount(x));

        uint64_t u = pattern(1023), v = pattern(u);
        double d = as_double(u), e = as_double(v);
        SAME("adddf", u, v, bits_of(__adddf3(d, e)), bits_of(d + e));
        SAME("subdf", u, v, bits_of(__subdf3(d, e)), bits_of(d - e));
        SAME("muldf", u, v, bits_of(__muldf3(d, e)), bits_of(d * e));
        SAME("divdf", u, v, bits_of(__divdf3(d, e)), bits_of(d / e));
        SAME("ltdf", u, v, sign_of(__ltdf2(d, e)), order(d, e, 1));
        SAME("gedf", u, v, sign_of(__gedf2(d, e)), order(d, e, -1));
        SAME("unorddf", u, v, __unorddf2(d, e) != 0, d != d || e != e);
        SAME("truncdfsf", u, 0, bits_of_float(__truncdfsf2(d)), bits_of_float((float)d));

        uint32_t p = pattern_float(127u << 23), q = pattern_float(p);
        float f = as_float(p), g = as_float(q);
        SAME("addsf", p, q, bits_of_float(__addsf3(f, g)), bits_of_float(f + g));
        SAME("subsf", p, q, bits_of_float(__subsf3(f, g)), bits_of_float(f - g));
        SAME("mulsf", p, q, bits_of_float(__mulsf3(f, g)), bits_of_float(f * g));
        SAME("divsf", p, q, bits_of_float(__divsf3(f, g)), bits_of_float(f / g));
        SAME("ltsf", p, q, sign_of(__ltsf2(f, g)), order(f, g, 1));
        SAME("gesf", p, q, sign_of(__gesf2(f, g)), order(f, g, -1));
        SAME("unordsf", p, q, __unordsf2(f, g) != 0, f != f || g != g);
        SAME("sqrtf", p, 0, bits_of_float(own_sqrtf(f)), bits_of_float(sqrtf(f)));
        float h = as_float(pattern_float(p + q - (127u << 23)));
        SAME("fmaf", p, q, bits_of_float(own_fmaf(f, g, h)), bits_of_float(fmaf(f, g, h)));
        /* Close to a halfway case, or almost nothing left */
        h = (float)(-(double)f * (double)g);
        SAME("fmaf", p, q, bits_of_float(own_fmaf(f, g, h)), bits_of_float(fmaf(f, g, h)));
        SAME("extendsfdf", p, 0, bits_of(__extendsfdf2(f)), bits_of((double)f));

        SAME("floatsisf", x, 0, bits_of_float(__floatsisf(sx)), bits_of_float((float)sx));
        SAME("floatunsisf", x, 0, bits_of_float(__floatunsisf(x)), bits_of_float((float)x));
        SAME("floatdisf", a, 0, bits_of_float(__floatdisf(sa)), bits_of_float((float)sa));
        SAME("floatundisf", a, 0, bits_of_float(__floatundisf(a)), bits_of_float((float)a));
        SAME("floatsidf", x, 0, bits_of(__floatsidf(sx)), bits_of((double)sx));
        SAME("floatunsidf", x, 0, bits_of(__floatunsidf(x)), bits_of((double)x));
        SAME("floatdidf", a, 0, bits_of(__floatdidf(sa)), bits_of((double)sa));
        SAME("floatundidf", a, 0, bits_of(__floatundidf(a)), bits_of((double)a));

        /* Conversions the C standard defines, and the ends of the range. */
        double t = trunc(d);
        SAME("fixdfsi", u, 0, __fixdfsi(d),
             d != d          ? 0
             : t < INT32_MIN ? INT32_MIN
             : t > INT32_MAX ? INT32_MAX
                             : (int32_t)t);
        SAME("fixunsdfsi", u, 0, __fixunsdfsi(d), d != d || t < 0 ? 0 : t > UINT32_MAX ? UINT32_MAX : (uint32_t)t);
        SAME("fixdfdi", u, 0, __fixdfdi(d),
             d != d        ? 0
             : t < -0x1p63 ? INT64_MIN
             : t >= 0x1p63 ? INT64_MAX
                           : (int64_t)t);
        SAME("fixunsdfdi", u, 0, __fixunsdfdi(d), d != d || t < 0 ? 0 : t >= 0x1p64 ? UINT64_MAX : (uint64_t)t);
        double w = trunc((double)f);
        SAME("fixsfsi", p, 0, __fixsfsi(f),
             f != f          ? 0
             : w < INT32_MIN ? INT32_MIN
             : w > INT32_MAX ? INT32_MAX
                             : (int32_t)w);
        SAME("fixunssfsi", p, 0, __fixunssfsi(f), f != f || w < 0 ? 0 : w > UINT32_MAX ? UINT32_MAX : (uint32_t)w);
    }

    uint8_t one[64], two[64];
    for (long i = 0; i < rounds / 10; i++) {
        for (int k = 0; k < 64; k++)
            one[k] = two[k] = (uint8_t)dice();
        size_t to = dice() & 31, from = dice() & 31, n = dice() & 31;
        own_memmove(one + to, one + from, n);
        memmove(two + to, two + from, n);
        SAME("memmove", to, from, memcmp(one, two, 64), 0);
        own_memset(one + to, (int)from, n);
        memset(two + to, (int)from, n);
        SAME("memset", to, n, own_memcmp(one, two, 64), 0);
        two[to] ^= 1;
        SAME("memcmp", to, n, sign_of(own_memcmp(one, two, 64)), sign_of(memcmp(one, two, 64)));
    }
    puts("ok");
    return 0;
}
