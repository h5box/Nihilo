/* The names by which clang calls the routines of every firmware on an Arm core. Their arguments are
 * in general registers, whatever unit for floating point there is. */
#include <stddef.h>
#include <stdint.h>

#define EABI __attribute__((pcs("aapcs")))

uint32_t __udivsi3(uint32_t n, uint32_t d);
int32_t __divsi3(int32_t n, int32_t d);
uint64_t __udivdi3(uint64_t n, uint64_t d);
int64_t __divdi3(int64_t n, int64_t d);
uint64_t __muldi3(uint64_t a, uint64_t b);
uint64_t __ashldi3(uint64_t v, int n);
uint64_t __lshrdi3(uint64_t v, int n);
int64_t __ashrdi3(int64_t v, int n);
double __adddf3(double a, double b);
double __subdf3(double a, double b);
double __muldf3(double a, double b);
double __divdf3(double a, double b);
double __floatsidf(int32_t v);
double __floatunsidf(uint32_t v);
int32_t __fixdfsi(double v);
uint32_t __fixunsdfsi(double v);
double __extendsfdf2(float v);
float __truncdfsf2(double v);
int __ledf2(double a, double b);
int __gedf2(double a, double b);
void *memcpy(void *restrict to, const void *restrict from, size_t n);
void *memmove(void *to, const void *from, size_t n);
void *memset(void *to, int value, size_t n);

/* A quotient and what is left, in the first registers. */
static uint64_t both(uint32_t quotient, uint32_t rest) {
    return (uint64_t)rest << 32 | quotient;
}
uint32_t __aeabi_uidiv(uint32_t n, uint32_t d) {
    return __udivsi3(n, d);
}
int32_t __aeabi_idiv(int32_t n, int32_t d) {
    return __divsi3(n, d);
}
uint64_t __aeabi_uidivmod(uint32_t n, uint32_t d) {
    uint32_t q = __udivsi3(n, d);
    return both(q, n - q * d);
}
uint64_t __aeabi_idivmod(int32_t n, int32_t d) {
    uint32_t q = (uint32_t)__divsi3(n, d);
    return both(q, (uint32_t)n - q * (uint32_t)d);
}

/* The same with 64 bits, the rest behind the quotient. */
__attribute__((used)) static void divide_u(uint64_t n, uint64_t d, uint64_t *to) {
    to[0] = __udivdi3(n, d);
    to[1] = n - to[0] * d;
}
__attribute__((used)) static void divide_s(int64_t n, int64_t d, uint64_t *to) {
    to[0] = (uint64_t)__divdi3(n, d);
    to[1] = (uint64_t)n - to[0] * (uint64_t)d;
}
#define DIVIDE(by)                                                                                                     \
    __asm__("push {r7, lr}\nsub sp, #24\nmov r7, sp\nadds r7, #8\nstr r7, [sp]\nbl " by                                \
            "\nldr r0, [sp, #8]\nldr r1, [sp, #12]\nldr r2, [sp, #16]\nldr r3, [sp, #20]\nadd sp, #24\npop {r7, pc}")
__attribute__((naked)) void __aeabi_uldivmod(void) {
    DIVIDE("divide_u");
}
__attribute__((naked)) void __aeabi_ldivmod(void) {
    DIVIDE("divide_s");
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

EABI double __aeabi_dadd(double a, double b) {
    return __adddf3(a, b);
}
EABI double __aeabi_dsub(double a, double b) {
    return __subdf3(a, b);
}
EABI double __aeabi_dmul(double a, double b) {
    return __muldf3(a, b);
}
EABI double __aeabi_ddiv(double a, double b) {
    return __divdf3(a, b);
}
EABI double __aeabi_i2d(int32_t v) {
    return __floatsidf(v);
}
EABI double __aeabi_ui2d(uint32_t v) {
    return __floatunsidf(v);
}
EABI int32_t __aeabi_d2iz(double v) {
    return __fixdfsi(v);
}
EABI uint32_t __aeabi_d2uiz(double v) {
    return __fixunsdfsi(v);
}
EABI double __aeabi_f2d(float v) {
    return __extendsfdf2(v);
}
EABI float __aeabi_d2f(double v) {
    return __truncdfsf2(v);
}
EABI int __aeabi_dcmplt(double a, double b) {
    return __ledf2(a, b) < 0;
}
EABI int __aeabi_dcmple(double a, double b) {
    return __ledf2(a, b) <= 0;
}
EABI int __aeabi_dcmpgt(double a, double b) {
    return __gedf2(a, b) > 0;
}
EABI int __aeabi_dcmpge(double a, double b) {
    return __gedf2(a, b) >= 0;
}
EABI int __aeabi_dcmpeq(double a, double b) {
    return __ledf2(a, b) == 0;
}

/* A core with its own unit never asks for these. */
#ifndef __ARM_FP
float __addsf3(float a, float b);
float __subsf3(float a, float b);
float __mulsf3(float a, float b);
float __divsf3(float a, float b);
float __floatsisf(int32_t v);
float __floatunsisf(uint32_t v);
int32_t __fixsfsi(float v);
uint32_t __fixunssfsi(float v);
int __lesf2(float a, float b);
int __gesf2(float a, float b);
float __aeabi_fadd(float a, float b) {
    return __addsf3(a, b);
}
float __aeabi_fsub(float a, float b) {
    return __subsf3(a, b);
}
float __aeabi_fmul(float a, float b) {
    return __mulsf3(a, b);
}
float __aeabi_fdiv(float a, float b) {
    return __divsf3(a, b);
}
float __aeabi_i2f(int32_t v) {
    return __floatsisf(v);
}
float __aeabi_ui2f(uint32_t v) {
    return __floatunsisf(v);
}
int32_t __aeabi_f2iz(float v) {
    return __fixsfsi(v);
}
uint32_t __aeabi_f2uiz(float v) {
    return __fixunssfsi(v);
}
int __aeabi_fcmplt(float a, float b) {
    return __lesf2(a, b) < 0;
}
int __aeabi_fcmple(float a, float b) {
    return __lesf2(a, b) <= 0;
}
int __aeabi_fcmpgt(float a, float b) {
    return __gesf2(a, b) > 0;
}
int __aeabi_fcmpge(float a, float b) {
    return __gesf2(a, b) >= 0;
}
int __aeabi_fcmpeq(float a, float b) {
    return __lesf2(a, b) == 0;
}
#endif

void __aeabi_memcpy(void *to, const void *from, size_t n) {
    memcpy(to, from, n);
}
void __aeabi_memmove(void *to, const void *from, size_t n) {
    memmove(to, from, n);
}
void __aeabi_memset(void *to, size_t n, int value) {
    memset(to, value, n);
}
void __aeabi_memclr(void *to, size_t n) {
    memset(to, 0, n);
}
/* Those for what is aligned, by 4 and by 8. */
#define SAME(name, as) __asm__(".globl " name "\n.thumb_set " name ", " as)
SAME("__aeabi_memcpy4", "__aeabi_memcpy");
SAME("__aeabi_memcpy8", "__aeabi_memcpy");
SAME("__aeabi_memmove4", "__aeabi_memmove");
SAME("__aeabi_memmove8", "__aeabi_memmove");
SAME("__aeabi_memset4", "__aeabi_memset");
SAME("__aeabi_memset8", "__aeabi_memset");
SAME("__aeabi_memclr4", "__aeabi_memclr");
SAME("__aeabi_memclr8", "__aeabi_memclr");
