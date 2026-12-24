/* arm.c - the routines that clang calls on a Cortex-M, by the names and rules of Arm's "Run-time ABI
 * for the Arm Architecture". The work is done in builtins.c and softfloat.c.
 *
 * float and double go through ordinary registers here, also where the core has registers for them. */
#include <stddef.h>
#include <stdint.h>

#define BASE __attribute__((pcs("aapcs")))

void *memcpy(void *restrict, const void *restrict, size_t);
void *memmove(void *, const void *, size_t);
void *memset(void *, int, size_t);

/* The numbers in the names promise an alignment. */
#define MEMORY(suffix)                                                                                                 \
    void __aeabi_memcpy##suffix(void *restrict to, const void *restrict from, size_t n) {                              \
        memcpy(to, from, n);                                                                                           \
    }                                                                                                                  \
    void __aeabi_memmove##suffix(void *to, const void *from, size_t n) {                                               \
        memmove(to, from, n);                                                                                          \
    }                                                                                                                  \
    void __aeabi_memset##suffix(void *to, size_t n, int value) {                                                       \
        memset(to, value, n);                                                                                          \
    }                                                                                                                  \
    void __aeabi_memclr##suffix(void *to, size_t n) {                                                                  \
        memset(to, 0, n);                                                                                              \
    }
MEMORY()
MEMORY(4)
MEMORY(8)

/* --------------------------------------------------------------- integers */

uint32_t __udivsi3(uint32_t, uint32_t);
int32_t __divsi3(int32_t, int32_t);
uint64_t __muldi3(uint64_t, uint64_t), __ashldi3(uint64_t, int), __lshrdi3(uint64_t, int);
int64_t __ashrdi3(int64_t, int);

uint32_t __aeabi_uidiv(uint32_t n, uint32_t d) {
    return __udivsi3(n, d);
}
int32_t __aeabi_idiv(int32_t n, int32_t d) {
    return __divsi3(n, d);
}
/* The quotient comes back in r0 and the remainder in r1. */
uint64_t __aeabi_uidivmod(uint32_t n, uint32_t d) {
    uint32_t q = __udivsi3(n, d);
    return (uint64_t)(n - q * d) << 32 | q;
}
uint64_t __aeabi_idivmod(int32_t n, int32_t d) {
    uint32_t q = (uint32_t)__divsi3(n, d);
    return (uint64_t)((uint32_t)n - q * (uint32_t)d) << 32 | q;
}
uint64_t __aeabi_lmul(uint64_t a, uint64_t b) {
    return __muldi3(a, b);
}
uint64_t __aeabi_llsl(uint64_t v, int n) {
    return __ashldi3(v, n);
}
uint64_t __aeabi_llsr(uint64_t v, int n) {
    return __lshrdi3(v, n);
}
int64_t __aeabi_lasr(int64_t v, int n) {
    return __ashrdi3(v, n);
}

/* The quotient in r0 and r1, the remainder in r2 and r3, which no function in C can do. */
#define DIVIDE(name, with)                                                                                             \
    __attribute__((naked)) void name(void) {                                                                           \
        __asm__("push {r6, lr}\n"                                                                                      \
                "sub sp, #16\n"                                                                                        \
                "add r6, sp, #8\n"                                                                                     \
                "str r6, [sp]\n"                                                                                       \
                "bl " #with "\n"                                                                                       \
                "ldr r2, [sp, #8]\n"                                                                                   \
                "ldr r3, [sp, #12]\n"                                                                                  \
                "add sp, #16\n"                                                                                        \
                "pop {r6, pc}");                                                                                       \
    }
DIVIDE(__aeabi_uldivmod, __udivmoddi4)
DIVIDE(__aeabi_ldivmod, __divmoddi4)

/* --------------------------------------------------------- floating point */

#define ARITHMETIC(type, letter, mode)                                                                                 \
    type __add##mode##3(type, type), __sub##mode##3(type, type), __mul##mode##3(type, type),                           \
        __div##mode##3(type, type);                                                                                    \
    int __eq##mode##2(type, type), __lt##mode##2(type, type), __le##mode##2(type, type), __ge##mode##2(type, type);    \
    int __gt##mode##2(type, type), __unord##mode##2(type, type);                                                       \
    BASE type __aeabi_##letter##add(type a, type b) {                                                                  \
        return __add##mode##3(a, b);                                                                                   \
    }                                                                                                                  \
    BASE type __aeabi_##letter##sub(type a, type b) {                                                                  \
        return __sub##mode##3(a, b);                                                                                   \
    }                                                                                                                  \
    BASE type __aeabi_##letter##rsub(type a, type b) {                                                                 \
        return __sub##mode##3(b, a);                                                                                   \
    }                                                                                                                  \
    BASE type __aeabi_##letter##mul(type a, type b) {                                                                  \
        return __mul##mode##3(a, b);                                                                                   \
    }                                                                                                                  \
    BASE type __aeabi_##letter##div(type a, type b) {                                                                  \
        return __div##mode##3(a, b);                                                                                   \
    }                                                                                                                  \
    BASE int __aeabi_##letter##cmpeq(type a, type b) {                                                                 \
        return __eq##mode##2(a, b) == 0;                                                                               \
    }                                                                                                                  \
    BASE int __aeabi_##letter##cmplt(type a, type b) {                                                                 \
        return __lt##mode##2(a, b) < 0;                                                                                \
    }                                                                                                                  \
    BASE int __aeabi_##letter##cmple(type a, type b) {                                                                 \
        return __le##mode##2(a, b) <= 0;                                                                               \
    }                                                                                                                  \
    BASE int __aeabi_##letter##cmpge(type a, type b) {                                                                 \
        return __ge##mode##2(a, b) >= 0;                                                                               \
    }                                                                                                                  \
    BASE int __aeabi_##letter##cmpgt(type a, type b) {                                                                 \
        return __gt##mode##2(a, b) > 0;                                                                                \
    }                                                                                                                  \
    BASE int __aeabi_##letter##cmpun(type a, type b) {                                                                 \
        return __unord##mode##2(a, b) != 0;                                                                            \
    }
ARITHMETIC(float, f, sf)
ARITHMETIC(double, d, df)

#define CONVERSION(name, to, from, by)                                                                                 \
    to by(from);                                                                                                       \
    BASE to name(from v) {                                                                                             \
        return by(v);                                                                                                  \
    }
CONVERSION(__aeabi_i2f, float, int32_t, __floatsisf)
CONVERSION(__aeabi_ui2f, float, uint32_t, __floatunsisf)
CONVERSION(__aeabi_l2f, float, int64_t, __floatdisf)
CONVERSION(__aeabi_ul2f, float, uint64_t, __floatundisf)
CONVERSION(__aeabi_i2d, double, int32_t, __floatsidf)
CONVERSION(__aeabi_ui2d, double, uint32_t, __floatunsidf)
CONVERSION(__aeabi_l2d, double, int64_t, __floatdidf)
CONVERSION(__aeabi_ul2d, double, uint64_t, __floatundidf)
CONVERSION(__aeabi_f2iz, int32_t, float, __fixsfsi)
CONVERSION(__aeabi_f2uiz, uint32_t, float, __fixunssfsi)
CONVERSION(__aeabi_f2lz, int64_t, float, __fixsfdi)
CONVERSION(__aeabi_f2ulz, uint64_t, float, __fixunssfdi)
CONVERSION(__aeabi_d2iz, int32_t, double, __fixdfsi)
CONVERSION(__aeabi_d2uiz, uint32_t, double, __fixunsdfsi)
CONVERSION(__aeabi_d2lz, int64_t, double, __fixdfdi)
CONVERSION(__aeabi_d2ulz, uint64_t, double, __fixunsdfdi)
CONVERSION(__aeabi_f2d, double, float, __extendsfdf2)
CONVERSION(__aeabi_d2f, float, double, __truncdfsf2)
