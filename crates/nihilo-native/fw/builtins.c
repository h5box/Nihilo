/* builtins.c - routines the compiler calls where the chip has no instruction.
 *
 * Linked into every firmware image; what is not used is dropped. Compile with
 * -fno-builtin, or the compiler turns memcpy() into a call of memcpy().
 */
#include <stddef.h>
#include <stdint.h>

/* ------------------------------------------------------------------ memory */

void *memcpy(void *restrict to, const void *restrict from, size_t n) {
    uint8_t *d = to;
    const uint8_t *s = from;
    if ((((uintptr_t)d | (uintptr_t)s) & 3) == 0)
        for (; n >= 4; n -= 4, d += 4, s += 4)
            *(uint32_t *)(void *)d = *(const uint32_t *)(const void *)s;
    while (n--)
        *d++ = *s++;
    return to;
}

void *memmove(void *to, const void *from, size_t n) {
    uint8_t *d = to;
    const uint8_t *s = from;
    if (d <= s || d >= s + n)
        return memcpy(to, from, n);
    while (n--)
        d[n] = s[n];
    return to;
}

void *memset(void *to, int value, size_t n) {
    uint8_t *d = to;
    while (n--)
        *d++ = (uint8_t)value;
    return to;
}

int memcmp(const void *a, const void *b, size_t n) {
    const uint8_t *p = a, *q = b;
    for (; n; n--, p++, q++)
        if (*p != *q)
            return *p - *q;
    return 0;
}

/* ----------------------------------------------------------------- 32 bits */

uint32_t __mulsi3(uint32_t a, uint32_t b) {
    uint32_t r = 0;
    if (a > b) {
        uint32_t t = a;
        a = b;
        b = t;
    }
    for (; a; a >>= 1, b <<= 1)
        if (a & 1)
            r += b;
    return r;
}

static uint32_t divide(uint32_t n, uint32_t d, uint32_t *rest) {
    uint32_t q = 0, r = 0;
    int bits = 32;
    while (bits > 8 && !(n >> 24)) {
        n <<= 8;
        bits -= 8;
    }
    while (bits--) {
        uint32_t carry = r >> 31;
        r = r << 1 | n >> 31;
        n <<= 1;
        q <<= 1;
        if (carry || r >= d) {
            r -= d;
            q |= 1;
        }
    }
    *rest = r;
    return q;
}

uint32_t __udivsi3(uint32_t n, uint32_t d) {
    uint32_t r;
    return divide(n, d, &r);
}

uint32_t __umodsi3(uint32_t n, uint32_t d) {
    uint32_t r;
    divide(n, d, &r);
    return r;
}

int32_t __divsi3(int32_t n, int32_t d) {
    uint32_t r, q = divide(n < 0 ? -(uint32_t)n : (uint32_t)n, d < 0 ? -(uint32_t)d : (uint32_t)d, &r);
    return (int32_t)((n ^ d) < 0 ? -q : q);
}

int32_t __modsi3(int32_t n, int32_t d) {
    uint32_t r;
    divide(n < 0 ? -(uint32_t)n : (uint32_t)n, d < 0 ? -(uint32_t)d : (uint32_t)d, &r);
    return (int32_t)(n < 0 ? -r : r);
}

/* ----------------------------------------------------------------- 64 bits */

typedef union {
    uint64_t all;
    struct {
        uint32_t lo, hi;
    };
} wide;

uint64_t __ashldi3(uint64_t v, int n) {
    wide w = {v};
    if (n & 32) {
        w.hi = w.lo << (n & 31);
        w.lo = 0;
    } else if (n) {
        w.hi = w.hi << n | w.lo >> (32 - n);
        w.lo <<= n;
    }
    return w.all;
}

uint64_t __lshrdi3(uint64_t v, int n) {
    wide w = {v};
    if (n & 32) {
        w.lo = w.hi >> (n & 31);
        w.hi = 0;
    } else if (n) {
        w.lo = w.lo >> n | w.hi << (32 - n);
        w.hi >>= n;
    }
    return w.all;
}

int64_t __ashrdi3(int64_t v, int n) {
    wide w = {(uint64_t)v};
    int32_t hi = (int32_t)w.hi;
    if (n & 32) {
        w.lo = (uint32_t)(hi >> (n & 31));
        w.hi = (uint32_t)(hi >> 31);
    } else if (n) {
        w.lo = w.lo >> n | w.hi << (32 - n);
        w.hi = (uint32_t)(hi >> n);
    }
    return (int64_t)w.all;
}

uint64_t __muldi3(uint64_t a, uint64_t b) {
    wide x = {a}, y = {b}, r;
    uint32_t xl = x.lo & 0xffff, xh = x.lo >> 16, yl = y.lo & 0xffff, yh = y.lo >> 16;
    uint32_t low = xl * yl, mid = xh * yl + (low >> 16), mid2 = xl * yh + (mid & 0xffff);
    r.lo = mid2 << 16 | (low & 0xffff);
    r.hi = xh * yh + (mid >> 16) + (mid2 >> 16) + x.lo * y.hi + x.hi * y.lo;
    return r.all;
}

static uint64_t divide64(uint64_t n, uint64_t d, uint64_t *rest) {
    wide w = {n};
    if (!w.hi && !(uint32_t)(d >> 32)) {
        uint32_t r, q = divide(w.lo, (uint32_t)d, &r);
        *rest = r;
        return q;
    }
    uint64_t q = 0, r = 0;
    for (int bits = 64; bits--; n <<= 1) {
        uint32_t carry = (uint32_t)(r >> 63);
        r = r << 1 | n >> 63;
        q <<= 1;
        if (carry || r >= d) {
            r -= d;
            q |= 1;
        }
    }
    *rest = r;
    return q;
}

uint64_t __udivdi3(uint64_t n, uint64_t d) {
    uint64_t r;
    return divide64(n, d, &r);
}

uint64_t __umoddi3(uint64_t n, uint64_t d) {
    uint64_t r;
    divide64(n, d, &r);
    return r;
}

int64_t __divdi3(int64_t n, int64_t d) {
    uint64_t r, q = divide64(n < 0 ? -(uint64_t)n : (uint64_t)n, d < 0 ? -(uint64_t)d : (uint64_t)d, &r);
    return (int64_t)((n ^ d) < 0 ? -q : q);
}

int64_t __moddi3(int64_t n, int64_t d) {
    uint64_t r;
    divide64(n < 0 ? -(uint64_t)n : (uint64_t)n, d < 0 ? -(uint64_t)d : (uint64_t)d, &r);
    return (int64_t)(n < 0 ? -r : r);
}

/* Both at once, for __aeabi_uldivmod() and __aeabi_ldivmod() */
uint64_t __udivmoddi4(uint64_t n, uint64_t d, uint64_t *rest) {
    return divide64(n, d, rest);
}

int64_t __divmoddi4(int64_t n, int64_t d, int64_t *rest) {
    int64_t q = __divdi3(n, d);
    *rest = (int64_t)((uint64_t)n - (uint64_t)q * (uint64_t)d);
    return q;
}

/* ----------------------------------------------------------- counting bits */

int __clzsi2(uint32_t v) {
    int n = 0;
    for (int half = 16; half; half >>= 1)
        if (!(v >> (32 - half))) {
            n += half;
            v <<= half;
        }
    return n;
}

int __ctzsi2(uint32_t v) {
    return 31 - __clzsi2(v & -v);
}

int __clzdi2(uint64_t v) {
    wide w = {v};
    return w.hi ? __clzsi2(w.hi) : 32 + __clzsi2(w.lo);
}

int __ctzdi2(uint64_t v) {
    wide w = {v};
    return w.lo ? __ctzsi2(w.lo) : 32 + __ctzsi2(w.hi);
}

int __popcountsi2(uint32_t v) {
    int n = 0;
    for (; v; v &= v - 1)
        n++;
    return n;
}
