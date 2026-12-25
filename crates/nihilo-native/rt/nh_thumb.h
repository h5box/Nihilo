/* nh_thumb.h - what instructions of Arm's cores compute, where src/ops.rs has no operation for it.
 *
 * Each function has nothing but its arguments to go by. Where an instruction also says that it
 * saturated, the translated code sees that from the result.
 *
 * Floating point is single precision as FPSCR is after a reset: to the nearest, with subnormal
 * numbers, and with NaNs that keep what they were (Armv7-M manual, A2.5). The model of the core
 * refuses other modes. The bits of FPSCR that collect exceptions stay as firmware wrote them. */
#ifndef NH_THUMB_H
#define NH_THUMB_H

#include <math.h>
#include <stdint.h>
#include <string.h>

#define NH_PURE static inline __attribute__((unused)) uint32_t

/* ------------------------------------------------------------------ shifts */

/* By the lowest byte of `by`; the second of each pair is the carry after it. */
NH_PURE nh_lsl(uint32_t v, uint32_t by, uint32_t unused) {
    (void)unused;
    by &= 0xff;
    return by < 32 ? v << by : 0;
}
NH_PURE nh_lsl_carry(uint32_t v, uint32_t by, uint32_t carry) {
    by &= 0xff;
    return !by ? carry : by > 32 ? 0 : v >> (32 - by) & 1;
}
NH_PURE nh_lsr(uint32_t v, uint32_t by, uint32_t unused) {
    (void)unused;
    by &= 0xff;
    return by < 32 ? v >> by : 0;
}
NH_PURE nh_lsr_carry(uint32_t v, uint32_t by, uint32_t carry) {
    by &= 0xff;
    return !by ? carry : by > 32 ? 0 : v >> (by - 1) & 1;
}
NH_PURE nh_asr(uint32_t v, uint32_t by, uint32_t unused) {
    (void)unused;
    by &= 0xff;
    return (uint32_t)((int32_t)v >> (by < 32 ? by : 31));
}
NH_PURE nh_asr_carry(uint32_t v, uint32_t by, uint32_t carry) {
    by &= 0xff;
    return !by ? carry : (uint32_t)((int32_t)v >> (by < 32 ? by - 1 : 31)) & 1;
}
NH_PURE nh_ror(uint32_t v, uint32_t by, uint32_t unused) {
    (void)unused;
    by &= 31;
    return v >> by | v << (-by & 31);
}
NH_PURE nh_ror_carry(uint32_t v, uint32_t by, uint32_t carry) {
    return by & 0xff ? nh_ror(v, by, 0) >> 31 : carry;
}

/* -------------------------------------------------------------------- bits */

NH_PURE nh_clz(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return v ? (uint32_t)__builtin_clz(v) : 32;
}
NH_PURE nh_rev(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return __builtin_bswap32(v);
}
NH_PURE nh_rbit(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    v = (v >> 1 & 0x55555555) | (v & 0x55555555) << 1;
    v = (v >> 2 & 0x33333333) | (v & 0x33333333) << 2;
    v = (v >> 4 & 0x0f0f0f0f) | (v & 0x0f0f0f0f) << 4;
    return __builtin_bswap32(v);
}
NH_PURE nh_rev16(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return (v >> 8 & 0x00ff00ff) | (v & 0x00ff00ff) << 8;
}
NH_PURE nh_revsh(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return (uint32_t)(int32_t)(int16_t)((v >> 8 & 0xff) | (v & 0xff) << 8);
}

/* -------------------------------------------------------------- saturation */

/* Into so many bits, 1 to 32 with a sign and 0 to 31 without. */
static inline int32_t nh_clamp(int64_t v, uint32_t bits) {
    int64_t top = ((int64_t)1 << (bits - 1)) - 1;
    return (int32_t)(v > top ? top : v < -top - 1 ? -top - 1 : v);
}
static inline uint32_t nh_clampu(int64_t v, uint32_t bits) {
    int64_t top = ((int64_t)1 << bits) - 1;
    return (uint32_t)(v > top ? top : v < 0 ? 0 : v);
}
static inline int32_t nh_low(uint32_t v) {
    return (int16_t)(v & 0xffff);
}
static inline int32_t nh_high(uint32_t v) {
    return (int32_t)v >> 16;
}
static inline uint32_t nh_halves(uint32_t low, uint32_t high) {
    return (low & 0xffff) | high << 16;
}
NH_PURE nh_ssat(uint32_t v, uint32_t bits, uint32_t c) {
    (void)c;
    return (uint32_t)nh_clamp((int32_t)v, bits);
}
NH_PURE nh_usat(uint32_t v, uint32_t bits, uint32_t c) {
    (void)c;
    return nh_clampu((int32_t)v, bits);
}
NH_PURE nh_ssat16(uint32_t v, uint32_t bits, uint32_t c) {
    (void)c;
    return nh_halves((uint32_t)nh_clamp(nh_low(v), bits), (uint32_t)nh_clamp(nh_high(v), bits));
}
NH_PURE nh_usat16(uint32_t v, uint32_t bits, uint32_t c) {
    (void)c;
    return nh_halves(nh_clampu(nh_low(v), bits), nh_clampu(nh_high(v), bits));
}
NH_PURE nh_qadd(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return (uint32_t)nh_clamp((int64_t)(int32_t)a + (int32_t)b, 32);
}
NH_PURE nh_qsub(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return (uint32_t)nh_clamp((int64_t)(int32_t)a - (int32_t)b, 32);
}

/* ---------------------------------------------------------------- products */

/* SMLAD and SMLSD: two products of halves, and `a`. The second says if the sum is too long. */
static inline int64_t nh_dual_sum(uint32_t n, uint32_t m, uint32_t a, int sign) {
    return (int64_t)nh_low(n) * nh_low(m) + (int64_t)sign * nh_high(n) * nh_high(m) + (int32_t)a;
}
NH_PURE nh_smlad(uint32_t n, uint32_t m, uint32_t a) {
    return (uint32_t)nh_dual_sum(n, m, a, 1);
}
NH_PURE nh_smlad_over(uint32_t n, uint32_t m, uint32_t a) {
    int64_t sum = nh_dual_sum(n, m, a, 1);
    return sum != (int32_t)sum;
}
NH_PURE nh_smlsd(uint32_t n, uint32_t m, uint32_t a) {
    return (uint32_t)nh_dual_sum(n, m, a, -1);
}
NH_PURE nh_smlsd_over(uint32_t n, uint32_t m, uint32_t a) {
    int64_t sum = nh_dual_sum(n, m, a, -1);
    return sum != (int32_t)sum;
}
/* The upper half of `a << 32` with the product, rounded or not */
static inline uint32_t nh_top(uint32_t n, uint32_t m, uint32_t a, int less, uint32_t round) {
    uint64_t product = (uint64_t)((int64_t)(int32_t)n * (int32_t)m);
    return (uint32_t)((((uint64_t)a << 32) + (less ? 0 - product : product) + round) >> 32);
}
NH_PURE nh_smmla(uint32_t n, uint32_t m, uint32_t a) {
    return nh_top(n, m, a, 0, 0);
}
NH_PURE nh_smmlar(uint32_t n, uint32_t m, uint32_t a) {
    return nh_top(n, m, a, 0, 0x80000000u);
}
NH_PURE nh_smmls(uint32_t n, uint32_t m, uint32_t a) {
    return nh_top(n, m, a, 1, 0);
}
NH_PURE nh_smmlsr(uint32_t n, uint32_t m, uint32_t a) {
    return nh_top(n, m, a, 1, 0x80000000u);
}
NH_PURE nh_usada8(uint32_t n, uint32_t m, uint32_t a) {
    for (int i = 0; i < 32; i += 8) {
        int32_t d = (int32_t)(n >> i & 0xff) - (int32_t)(m >> i & 0xff);
        a += (uint32_t)(d < 0 ? -d : d);
    }
    return a;
}

/* ------------------------------------------------------ several at a time */

NH_PURE nh_sxtb16(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_halves((uint32_t)(int32_t)(int8_t)(v & 0xff), (uint32_t)(int32_t)(int8_t)(v >> 16 & 0xff));
}
/* The upper two bytes of the result come from `a` where GE has a bit. */
NH_PURE nh_sel(uint32_t n, uint32_t m, uint32_t ge) {
    uint32_t mask =
        (ge & 1 ? 0xffu : 0) | (ge & 2 ? 0xff00u : 0) | (ge & 4 ? 0xff0000u : 0) | (ge & 8 ? 0xff000000u : 0);
    return (n & mask) | (m & ~mask);
}

/* The exact sums and differences of A7.7, by the lanes of 16 bits: `x` exchanges the halves of m. */
#define NH_LANES16(name, get, first, second, x)                                                                        \
    static inline void nh_##name(uint32_t n, uint32_t m, int32_t r[2]) {                                               \
        int32_t low = get(m), high = get(m >> 16);                                                                     \
        r[0] = get(n) first(x ? high : low);                                                                           \
        r[1] = get(n >> 16) second(x ? low : high);                                                                    \
    }
#define NH_S16(v) ((int32_t)(int16_t)((v) & 0xffff))
#define NH_U16(v) ((int32_t)((v) & 0xffff))
NH_LANES16(exact_sadd16, NH_S16, +, +, 0)
NH_LANES16(exact_ssub16, NH_S16, -, -, 0)
NH_LANES16(exact_sasx, NH_S16, -, +, 1)
NH_LANES16(exact_ssax, NH_S16, +, -, 1)
NH_LANES16(exact_uadd16, NH_U16, +, +, 0)
NH_LANES16(exact_usub16, NH_U16, -, -, 0)
NH_LANES16(exact_uasx, NH_U16, -, +, 1)
NH_LANES16(exact_usax, NH_U16, +, -, 1)

/* What becomes of an exact result: S and U keep the low bits, Q and UQ saturate, SH and UH halve. */
#define NH_PARALLEL16(what)                                                                                            \
    NH_PURE nh_s##what(uint32_t n, uint32_t m, uint32_t c) {                                                           \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_s##what(n, m, r);                                                                                     \
        return nh_halves((uint32_t)r[0], (uint32_t)r[1]);                                                              \
    }                                                                                                                  \
    NH_PURE nh_q##what(uint32_t n, uint32_t m, uint32_t c) {                                                           \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_s##what(n, m, r);                                                                                     \
        return nh_halves((uint32_t)nh_clamp(r[0], 16), (uint32_t)nh_clamp(r[1], 16));                                  \
    }                                                                                                                  \
    NH_PURE nh_sh##what(uint32_t n, uint32_t m, uint32_t c) {                                                          \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_s##what(n, m, r);                                                                                     \
        return nh_halves((uint32_t)(r[0] >> 1), (uint32_t)(r[1] >> 1));                                                \
    }                                                                                                                  \
    NH_PURE nh_u##what(uint32_t n, uint32_t m, uint32_t c) {                                                           \
        return nh_s##what(n, m, c);                                                                                    \
    }                                                                                                                  \
    NH_PURE nh_uq##what(uint32_t n, uint32_t m, uint32_t c) {                                                          \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_u##what(n, m, r);                                                                                     \
        return nh_halves(nh_clampu(r[0], 16), nh_clampu(r[1], 16));                                                    \
    }                                                                                                                  \
    NH_PURE nh_uh##what(uint32_t n, uint32_t m, uint32_t c) {                                                          \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_u##what(n, m, r);                                                                                     \
        return nh_halves((uint32_t)(r[0] >> 1), (uint32_t)(r[1] >> 1));                                                \
    }                                                                                                                  \
    NH_PURE nh_s##what##_ge(uint32_t n, uint32_t m, uint32_t c) {                                                      \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_s##what(n, m, r);                                                                                     \
        return (r[0] >= 0 ? 3u : 0) | (r[1] >= 0 ? 12u : 0);                                                           \
    }
NH_PARALLEL16(add16)
NH_PARALLEL16(sub16)
NH_PARALLEL16(asx)
NH_PARALLEL16(sax)

/* GE of the unsigned ones: a sum has a carry, a difference has no borrow. */
#define NH_GE16(what, low, high)                                                                                       \
    NH_PURE nh_u##what##_ge(uint32_t n, uint32_t m, uint32_t c) {                                                      \
        (void)c;                                                                                                       \
        int32_t r[2];                                                                                                  \
        nh_exact_u##what(n, m, r);                                                                                     \
        return (r[0] >= low ? 3u : 0) | (r[1] >= high ? 12u : 0);                                                      \
    }
NH_GE16(add16, 0x10000, 0x10000)
NH_GE16(sub16, 0, 0)
NH_GE16(asx, 0, 0x10000)
NH_GE16(sax, 0x10000, 0)

#define NH_BYTES(name, type, op, result)                                                                               \
    NH_PURE nh_##name(uint32_t n, uint32_t m, uint32_t c) {                                                            \
        (void)c;                                                                                                       \
        uint32_t all = 0;                                                                                              \
        for (int i = 0; i < 4; i++) {                                                                                  \
            int32_t r = (int32_t)(type)(n >> 8 * i & 0xff) op(int32_t)(type)(m >> 8 * i & 0xff);                       \
            all |= (result);                                                                                           \
        }                                                                                                              \
        return all;                                                                                                    \
    }
#define NH_BYTE(v) (((uint32_t)(v) & 0xff) << 8 * i)
#define NH_PARALLEL8(what, op, carry)                                                                                  \
    NH_BYTES(s##what, int8_t, op, NH_BYTE(r))                                                                          \
    NH_BYTES(q##what, int8_t, op, NH_BYTE(nh_clamp(r, 8)))                                                             \
    NH_BYTES(sh##what, int8_t, op, NH_BYTE(r >> 1))                                                                    \
    NH_BYTES(u##what, uint8_t, op, NH_BYTE(r))                                                                         \
    NH_BYTES(uq##what, uint8_t, op, NH_BYTE(nh_clampu(r, 8)))                                                          \
    NH_BYTES(uh##what, uint8_t, op, NH_BYTE(r >> 1))                                                                   \
    NH_BYTES(s##what##_ge, int8_t, op, (uint32_t)(r >= 0) << i)                                                        \
    NH_BYTES(u##what##_ge, uint8_t, op, (uint32_t)(r >= carry) << i)
NH_PARALLEL8(add8, +, 0x100)
NH_PARALLEL8(sub8, -, 0)

/* ---------------------------------------------------------- floating point */

static inline float nh_float(uint32_t bits) {
    float f;
    memcpy(&f, &bits, 4);
    return f;
}
static inline uint32_t nh_bits(float f) {
    uint32_t bits;
    memcpy(&bits, &f, 4);
    return bits;
}
#define NH_QUIET 0x00400000u
#define NH_DEFAULT_NAN 0x7fc00000u
static inline int nh_is_nan(uint32_t v) {
    return (v & 0x7fffffff) > 0x7f800000;
}
static inline int nh_is_signalling(uint32_t v) {
    return nh_is_nan(v) && !(v & NH_QUIET);
}
/* FPProcessNaNs: of a result that is none, which NaN it is */
static __attribute__((noinline, unused)) uint32_t nh_which_nan(uint32_t a, uint32_t b) {
    if (nh_is_signalling(a))
        return a | NH_QUIET;
    if (nh_is_signalling(b))
        return b | NH_QUIET;
    return nh_is_nan(a) ? a : nh_is_nan(b) ? b : NH_DEFAULT_NAN;
}
static inline uint32_t nh_result(float r, uint32_t a, uint32_t b) {
    return __builtin_expect(r != r, 0) ? nh_which_nan(a, b) : nh_bits(r);
}
NH_PURE nh_fadd(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return nh_result(nh_float(a) + nh_float(b), a, b);
}
NH_PURE nh_fsub(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return nh_result(nh_float(a) - nh_float(b), a, b);
}
NH_PURE nh_fmul(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return nh_result(nh_float(a) * nh_float(b), a, b);
}
NH_PURE nh_fdiv(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return nh_result(nh_float(a) / nh_float(b), a, b);
}
NH_PURE nh_fsqrt(uint32_t a, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    float f = nh_float(a);
    return f < 0 ? NH_DEFAULT_NAN : nh_result(sqrtf(f), a, a);
}
/* FPMulAdd: d + n * m, rounded once */
NH_PURE nh_ffma(uint32_t d, uint32_t n, uint32_t m) {
    float r = fmaf(nh_float(n), nh_float(m), nh_float(d));
    if (__builtin_expect(r == r, 1))
        return nh_bits(r);
    uint32_t all[3] = {d, n, m};
    for (int i = 0; i < 3; i++)
        if (nh_is_signalling(all[i]))
            return all[i] | NH_QUIET;
    int nothing = ((n << 1) == 0xff000000 && !(m << 1)) || ((m << 1) == 0xff000000 && !(n << 1));
    for (int i = nothing ? 3 : 0; i < 3; i++)
        if (nh_is_nan(all[i]))
            return all[i];
    return NH_DEFAULT_NAN;
}
/* FPMaxNum and FPMinNum: a quiet NaN loses against a number, and +0 is larger than -0. */
static inline uint32_t nh_extreme(uint32_t a, uint32_t b, int smaller) {
    if (nh_is_nan(a) || nh_is_nan(b)) {
        if (!nh_is_nan(a) && !nh_is_signalling(b))
            return a;
        if (!nh_is_nan(b) && !nh_is_signalling(a))
            return b;
        return nh_which_nan(a, b);
    }
    float x = nh_float(a), y = nh_float(b);
    if (x == y) /* the same, or zeros whose signs differ */
        return smaller ? a | b : a & b;
    return (x < y) == smaller ? a : b;
}
NH_PURE nh_fmaxnm(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return nh_extreme(a, b, 0);
}
NH_PURE nh_fminnm(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    return nh_extreme(a, b, 1);
}
/* To whole numbers, which stay floating point */
#define NH_TO_WHOLE(name, round)                                                                                       \
    NH_PURE nh_##name(uint32_t v, uint32_t b, uint32_t c) {                                                            \
        (void)b, (void)c;                                                                                              \
        return nh_result(round(nh_float(v)), v, v);                                                                    \
    }
NH_TO_WHOLE(frinta, roundf)
NH_TO_WHOLE(frintn, nearbyintf)
NH_TO_WHOLE(frintp, ceilf)
NH_TO_WHOLE(frintm, floorf)
NH_TO_WHOLE(frintz, truncf)
/* N Z C V of a comparison in bits 31 to 28 */
NH_PURE nh_fcmp(uint32_t a, uint32_t b, uint32_t c) {
    (void)c;
    float x = nh_float(a), y = nh_float(b);
    return x == y ? 0x60000000 : x < y ? 0x80000000 : x > y ? 0x20000000 : 0x30000000;
}
NH_PURE nh_from_signed(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_bits((float)(int32_t)v);
}
NH_PURE nh_from_unsigned(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_bits((float)v);
}
/* A number of `bits` bits, some of them behind the point; twice as many bits hold it exactly. */
NH_PURE nh_from_fixed(uint32_t v, uint32_t bits, uint32_t fraction) {
    double exact = (double)((int32_t)(v << (32 - bits)) >> (32 - bits));
    return nh_bits((float)ldexp(exact, -(int)fraction));
}
NH_PURE nh_from_fixed_unsigned(uint32_t v, uint32_t bits, uint32_t fraction) {
    return nh_bits((float)ldexp((double)(v << (32 - bits) >> (32 - bits)), -(int)fraction));
}
static inline uint32_t nh_to_signed_bits(double v, uint32_t bits) {
    double top = ldexp(1, (int)bits - 1);
    return v != v     ? 0
           : v >= top ? (uint32_t)(int32_t)(top - 1)
           : v < -top ? (uint32_t)(int32_t)-top
                      : (uint32_t)(int32_t)v;
}
static inline uint32_t nh_to_unsigned_bits(double v, uint32_t bits) {
    double top = ldexp(1, (int)bits);
    return !(v > 0) ? 0 : v >= top ? (uint32_t)(top - 1) : (uint32_t)v;
}
/* Towards 0 */
NH_PURE nh_to_signed(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_to_signed_bits(nh_float(v), 32);
}
NH_PURE nh_to_unsigned(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_to_unsigned_bits(nh_float(v), 32);
}
/* To the nearest, and the even one of two */
NH_PURE nh_round_signed(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_to_signed_bits(nearbyintf(nh_float(v)), 32);
}
NH_PURE nh_round_unsigned(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    return nh_to_unsigned_bits(nearbyintf(nh_float(v)), 32);
}
NH_PURE nh_to_fixed(uint32_t v, uint32_t bits, uint32_t fraction) {
    return nh_to_signed_bits(ldexp(nh_float(v), (int)fraction), bits);
}
NH_PURE nh_to_fixed_unsigned(uint32_t v, uint32_t bits, uint32_t fraction) {
    return nh_to_unsigned_bits(ldexp(nh_float(v), (int)fraction), bits);
}
NH_PURE nh_from_half(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    uint32_t sign = (v & 0x8000) << 16, exponent = v >> 10 & 31, fraction = v & 0x3ff;
    if (exponent == 31)
        return sign | 0x7f800000 | fraction << 13 | (fraction ? NH_QUIET : 0);
    if (!exponent)
        return sign | nh_bits(ldexpf((float)fraction, -24));
    return sign | (exponent + 112) << 23 | fraction << 13;
}
NH_PURE nh_to_half(uint32_t v, uint32_t b, uint32_t c) {
    (void)b, (void)c;
    uint32_t sign = v >> 16 & 0x8000, rest = v & 0x7fffffff;
    if (rest > 0x7f800000)
        return sign | 0x7e00 | (rest >> 13 & 0x3ff);
    if (rest >= 0x477ff000) /* 65520, which rounds to infinity */
        return sign | 0x7c00;
    if (rest < 0x38800000) /* below the smallest normal one, in steps of 2^-24 */
        return sign | (uint32_t)nearbyintf(ldexpf(nh_float(rest), 24));
    uint32_t half = (rest - 0x38000000) >> 13, left = rest & 0x1fff;
    return sign | (half + (left > 0x1000 || (left == 0x1000 && (half & 1))));
}

#endif
