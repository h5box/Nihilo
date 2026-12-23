/* One floating-point format; see softfloat.c for the parameters. */
#include <stdbool.h>
#include <stdint.h>

#define SIGN ((REP)1 << (BITS - 1))
#define HIDDEN ((REP)1 << MANTISSA)
#define EXPONENTS (2 * BIAS + 1)
#define INFINITE ((REP)EXPONENTS << MANTISSA)
#define NOT_A_NUMBER (INFINITE | HIDDEN >> 1)

typedef union {
    FP f;
    REP u;
} LOCAL(bits);

/* Shifts right; bits that fall out leave a trace in the last one. */
static REP LOCAL(shift)(REP m, int n) {
    if (n >= BITS)
        return m != 0;
    return n ? m >> n | ((REP)(m << (BITS - n)) != 0) : m;
}

/* `m` carries three extra bits and, unless the result is subnormal, has its
 * leading one at HIDDEN << 3. `e` is the biased exponent. */
static REP LOCAL(round)(REP sign, int e, REP m) {
    if (e >= EXPONENTS)
        return sign | INFINITE;
    if (e < 1) {
        m = LOCAL(shift)(m, 1 - e);
        e = 1;
    }
    REP r = m >> 3, rest = m & 7;
    r += rest > 4 || (rest == 4 && (r & 1));
    /* The leading one adds itself to the exponent. */
    return sign | (r + ((REP)(e - 1) << MANTISSA));
}

/* Mantissa with its leading one in place, also for subnormal numbers. */
static REP LOCAL(split)(REP v, int *e) {
    REP m = v & (HIDDEN - 1);
    *e = (int)(v >> MANTISSA);
    if (*e)
        return m | HIDDEN;
    for (*e = 1; !(m & HIDDEN); m <<= 1)
        --*e;
    return m;
}

static REP LOCAL(sum)(REP a, REP b) {
    REP x = a & ~SIGN, y = b & ~SIGN;
    if (x > INFINITE || y > INFINITE || (x == INFINITE && y == INFINITE && a != b))
        return NOT_A_NUMBER;
    if (x < y) {
        REP t = a;
        a = b;
        b = t;
        t = x;
        x = y;
        y = t;
    }
    if (y == 0)
        return x ? a : a & b;
    if (x == INFINITE)
        return a;
    int e, f;
    REP m = LOCAL(split)(x, &e) << 3, n = LOCAL(split)(y, &f) << 3;
    n = LOCAL(shift)(n, e - f);
    if ((a ^ b) & SIGN) {
        m -= n;
        if (m == 0)
            return 0;
        for (; m < HIDDEN << 3; m <<= 1)
            e--;
    } else {
        m += n;
        if (m >= HIDDEN << 4) {
            m = LOCAL(shift)(m, 1);
            e++;
        }
    }
    return LOCAL(round)(a & SIGN, e, m);
}

FP NAME(add)(FP a, FP b) {
    LOCAL(bits) x = {a}, y = {b};
    x.u = LOCAL(sum)(x.u, y.u);
    return x.f;
}

FP NAME(sub)(FP a, FP b) {
    LOCAL(bits) x = {a}, y = {b};
    x.u = LOCAL(sum)(x.u, y.u ^ SIGN);
    return x.f;
}

/* Upper half of a product; the last bit stands for everything below. */
static REP LOCAL(upper)(REP a, REP b) {
#if BITS == 32
    uint64_t p = (uint64_t)a * b;
    return (uint32_t)(p >> 32) | ((uint32_t)p != 0);
#else
    uint32_t al = (uint32_t)a, ah = (uint32_t)(a >> 32), bl = (uint32_t)b, bh = (uint32_t)(b >> 32);
    uint64_t ll = (uint64_t)al * bl, hl = (uint64_t)ah * bl, lh = (uint64_t)al * bh;
    uint64_t mid = (ll >> 32) + (uint32_t)hl + (uint32_t)lh;
    uint64_t low = mid << 32 | (uint32_t)ll;
    return ((uint64_t)ah * bh + (hl >> 32) + (lh >> 32) + (mid >> 32)) | (low != 0);
#endif
}

FP NAME(mul)(FP a, FP b) {
    LOCAL(bits) p = {a}, q = {b};
    REP sign = (p.u ^ q.u) & SIGN, x = p.u & ~SIGN, y = q.u & ~SIGN;
    if (x > INFINITE || y > INFINITE || (x == INFINITE && y == 0) || (y == INFINITE && x == 0))
        p.u = NOT_A_NUMBER;
    else if (x == INFINITE || y == INFINITE)
        p.u = sign | INFINITE;
    else if (x == 0 || y == 0)
        p.u = sign;
    else {
        int e, f;
        REP m = LOCAL(split)(x, &e) << 4, n = LOCAL(split)(y, &f) << (BITS - 1 - MANTISSA);
        m = LOCAL(upper)(m, n);
        e += f - BIAS;
        if (m >= HIDDEN << 4) {
            m = LOCAL(shift)(m, 1);
            e++;
        }
        p.u = LOCAL(round)(sign, e, m);
    }
    return p.f;
}

FP NAME(div)(FP a, FP b) {
    LOCAL(bits) p = {a}, q = {b};
    REP sign = (p.u ^ q.u) & SIGN, x = p.u & ~SIGN, y = q.u & ~SIGN;
    if (x > INFINITE || y > INFINITE || (x == INFINITE && y == INFINITE) || (x == 0 && y == 0))
        p.u = NOT_A_NUMBER;
    else if (x == INFINITE || y == 0)
        p.u = sign | INFINITE;
    else if (x == 0 || y == INFINITE)
        p.u = sign;
    else {
        int e, f;
        REP m = LOCAL(split)(x, &e), n = LOCAL(split)(y, &f), r = 0;
        e += BIAS - f;
        if (m < n) {
            m <<= 1;
            e--;
        }
        for (int i = 0; i < MANTISSA + 4; i++, m <<= 1) {
            r <<= 1;
            if (m >= n) {
                m -= n;
                r |= 1;
            }
        }
        p.u = LOCAL(round)(sign, e, r | (m != 0));
    }
    return p.f;
}

/* -1, 0, 1; `nan` when the two cannot be compared. */
static int LOCAL(compare)(FP a, FP b, int nan) {
    LOCAL(bits) p = {a}, q = {b};
    REP x = p.u & ~SIGN, y = q.u & ~SIGN;
    if (x > INFINITE || y > INFINITE)
        return nan;
    if ((x | y) == 0 || p.u == q.u)
        return 0;
    if ((p.u ^ q.u) & SIGN)
        return p.u & SIGN ? -1 : 1;
    return (x < y) == !(p.u & SIGN) ? -1 : 1;
}

int NAME2(eq)(FP a, FP b) {
    return LOCAL(compare)(a, b, 1);
}
int NAME2(ne)(FP a, FP b) {
    return LOCAL(compare)(a, b, 1);
}
int NAME2(lt)(FP a, FP b) {
    return LOCAL(compare)(a, b, 1);
}
int NAME2(le)(FP a, FP b) {
    return LOCAL(compare)(a, b, 1);
}
int NAME2(gt)(FP a, FP b) {
    return LOCAL(compare)(a, b, -1);
}
int NAME2(ge)(FP a, FP b) {
    return LOCAL(compare)(a, b, -1);
}
int NAME2(unord)(FP a, FP b) {
    return LOCAL(compare)(a, b, 2) == 2;
}

/* ------------------------------------------------------ to and from integers */

static FP LOCAL(from)(uint64_t v, bool negative) {
    LOCAL(bits) r = {.u = 0};
    if (v) {
        int e = BIAS + 63;
        for (; !(v >> 63); v <<= 1)
            e--;
#if BITS == 32
        REP m = (REP)(v >> (60 - MANTISSA)) | ((v << (MANTISSA + 4)) != 0);
#else
        REP m = v >> (60 - MANTISSA) | ((v << (MANTISSA + 4)) != 0);
#endif
        r.u = LOCAL(round)(negative ? SIGN : 0, e, m);
    }
    return r.f;
}

FP FROM(si)(int32_t v) {
    return LOCAL(from)(v < 0 ? -(uint32_t)v : (uint32_t)v, v < 0);
}
FP FROM(unsi)(uint32_t v) {
    return LOCAL(from)(v, false);
}
FP FROM(di)(int64_t v) {
    return LOCAL(from)(v < 0 ? -(uint64_t)v : (uint64_t)v, v < 0);
}
FP FROM(undi)(uint64_t v) {
    return LOCAL(from)(v, false);
}

/* Towards zero, held at the ends of the range; NaN becomes 0. */
static uint64_t LOCAL(to)(FP f, uint64_t most, uint64_t least) {
    LOCAL(bits) p = {f};
    REP x = p.u & ~SIGN;
    int e = (int)(x >> MANTISSA) - BIAS;
    if (x > INFINITE || e < 0)
        return 0;
    uint64_t limit = p.u & SIGN ? least : most;
    uint64_t v = (x & (HIDDEN - 1)) | HIDDEN;
    if (e > 63)
        v = limit;
    else
        v = e > MANTISSA ? v << (e - MANTISSA) : v >> (MANTISSA - e);
    if (v > limit)
        v = limit;
    return p.u & SIGN ? -v : v;
}

int32_t PASTE_TO(, si)(FP f) {
    return (int32_t)LOCAL(to)(f, INT32_MAX, (uint64_t)1 << 31);
}
uint32_t PASTE_TO(uns, si)(FP f) {
    return (uint32_t)LOCAL(to)(f, UINT32_MAX, 0);
}
int64_t PASTE_TO(, di)(FP f) {
    return (int64_t)LOCAL(to)(f, INT64_MAX, (uint64_t)1 << 63);
}
uint64_t PASTE_TO(uns, di)(FP f) {
    return LOCAL(to)(f, UINT64_MAX, 0);
}

#undef REP
#undef FP
#undef BITS
#undef MANTISSA
#undef BIAS
#undef NAME
#undef NAME2
#undef FROM
#undef PASTE_TO
#undef LOCAL
#undef SIGN
#undef HIDDEN
#undef EXPONENTS
#undef INFINITE
#undef NOT_A_NUMBER
