/* Programs of other kinds than those of programs.c: tables of jumps, functions with many and with
 * variable arguments, coroutines, long jumps, big frames, bytes that are packed anyhow, and code
 * that writes code. Every part writes its result with put(). */
#include "firmware.h"

#include <stdarg.h>

static uint32_t seed = 99;
static uint32_t random32(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    return seed ^= seed << 5;
}

/* --------------------------------------------------------------------- text */

static char text[400];
static uint32_t length;

static void letter(char c) {
    if (length < sizeof text)
        text[length++] = c;
}

static void digits(uint64_t v, uint32_t base, int width, char fill) {
    char some[24];
    int n = 0;
    do {
        some[n++] = "0123456789abcdef"[v % base];
        v /= base;
    } while (v);
    while (width-- > n)
        letter(fill);
    while (n)
        letter(some[--n]);
}

__attribute__((noinline)) static void print(const char *form, ...) {
    va_list list;
    va_start(list, form);
    for (; *form; form++) {
        if (*form != '%') {
            letter(*form);
            continue;
        }
        char fill = *++form == '0' ? *form++ : ' ';
        int width = 0;
        while (*form >= '0' && *form <= '9')
            width = width * 10 + *form++ - '0';
        switch (*form) {
        case 'd': {
            int v = va_arg(list, int);
            if (v < 0)
                letter('-');
            digits(v < 0 ? -(uint32_t)v : (uint32_t)v, 10, width, fill);
            break;
        }
        case 'u':
            digits(va_arg(list, uint32_t), 10, width, fill);
            break;
        case 'x':
            digits(va_arg(list, uint32_t), 16, width, fill);
            break;
        case 'o':
            digits(va_arg(list, uint32_t), 8, width, fill);
            break;
        case 'L':
            digits(va_arg(list, uint64_t), 10, width, fill);
            break;
        case 'f': {
            double v = va_arg(list, double);
            if (v < 0)
                letter('-'), v = -v;
            digits((uint64_t)v, 10, width, fill);
            letter('.');
            digits((uint64_t)((v - (double)(uint64_t)v) * 1000), 10, 3, '0');
            break;
        }
        case 's':
            for (const char *s = va_arg(list, const char *); *s; s++)
                letter(*s);
            break;
        case 'c':
            letter((char)va_arg(list, int));
            break;
        default:
            letter(*form);
        }
    }
    va_end(list);
}

static void texts(void) {
    length = 0;
    print("%d %5d %05d %u %x %08x %o\n", -1, 42, 42, 4000000000u, 0xbeef, 0xbeef, 511);
    print("%L %s %c %f %%\n", 12345678901234ull, "between", '!', -3.25);
    print("%d %L %d %f %d\n", 1, (uint64_t)1 << 40, 2, 1e5 / 7, 3);
    put(text, length);
}

/* ------------------------------------------------------------ many arguments */

typedef struct {
    uint8_t a;
    uint16_t b;
    uint32_t c[3];
} parcel;

__attribute__((noinline)) static parcel turn(parcel p, uint64_t wide, int8_t a, uint8_t b, int16_t c, uint32_t d,
                                             uint32_t e, uint64_t last) {
    parcel q = {(uint8_t)(p.b + a), (uint16_t)(p.a * b), {(uint32_t)(wide >> 17), p.c[0] ^ d, (uint32_t)last - e}};
    q.c[1] += (uint32_t)c;
    return q;
}

static void many(void) {
    parcel p = {1, 2, {3, 4, 5}};
    for (int i = 0; i < 12; i++) {
        uint32_t r = random32();
        p = turn(p, (uint64_t)r << 20 | r, (int8_t)r, (uint8_t)(r >> 8), (int16_t)(r >> 12), r * 3, ~r, r * 7ull);
        put(&p.c, sizeof p.c);
        put(&p.b, 2);
    }
}

/* ------------------------------------------------------- a table of jumps */

/* A calculator for text such as 12*(3+4)-x, by states. */
__attribute__((noinline)) static int32_t calculate(const char *s, int32_t x) {
    int32_t values[8] = {0};
    char waiting[8];
    int v = 0, w = 0;
    for (;; s++) {
        int rank = 0;
        switch (*s) {
        case '0' ... '9': {
            int32_t n = 0;
            while (*s >= '0' && *s <= '9')
                n = n * 10 + *s++ - '0';
            s--;
            values[v++] = n;
            continue;
        }
        case 'x':
            values[v++] = x;
            continue;
        case '(':
            waiting[w++] = '(';
            continue;
        case '*':
        case '/':
        case '%':
            rank++; /* fall through */
        case '+':
        case '-':
            rank++; /* fall through */
        case '&':
        case '|':
        case '^':
            rank++; /* fall through */
        case ')':
        case 0:
            break;
        default:
            return -1;
        }
        while (w && waiting[w - 1] != '(') {
            char op = waiting[w - 1];
            int its = op == '*' || op == '/' || op == '%' ? 3 : op == '+' || op == '-' ? 2 : 1;
            if (its < rank)
                break;
            int32_t b = values[--v], a = values[v - 1];
            w--;
            switch (op) {
            case '*':
                a *= b;
                break;
            case '/':
                a = b ? a / b : 0;
                break;
            case '%':
                a = b ? a % b : 0;
                break;
            case '+':
                a += b;
                break;
            case '-':
                a -= b;
                break;
            case '&':
                a &= b;
                break;
            case '|':
                a |= b;
                break;
            case '^':
                a ^= b;
                break;
            }
            values[v - 1] = a;
        }
        if (!*s)
            return values[0];
        if (*s == ')')
            w--;
        else
            waiting[w++] = *s;
    }
}

static void jumps(void) {
    static const char *const sums[] = {"1+2*3", "12*(3+4)-x", "x/7%5|64", "(x^255)&(1+x*(2-x))", "9-8-7", "a"};
    for (unsigned i = 0; i < sizeof sums / sizeof *sums; i++)
        for (int32_t x = -300; x <= 300; x += 150) {
            int32_t v = calculate(sums[i], x);
            put(&v, 4);
        }
}

/* --------------------------------------------------- coroutines, long jumps */

/* ra, sp, s0 and s1 are all that a function of RV32E has to leave as it was. */
typedef struct {
    uint32_t ra, sp, s0, s1;
} place;

__attribute__((naked, noinline, returns_twice)) static uint32_t mark(place *at) {
    __asm__("sw ra, 0(a0)\n sw sp, 4(a0)\n sw s0, 8(a0)\n sw s1, 12(a0)\n li a0, 0\n ret");
}

__attribute__((naked, noinline, noreturn)) static void jump(const place *to, uint32_t value) {
    __asm__("lw ra, 0(a0)\n lw sp, 4(a0)\n lw s0, 8(a0)\n lw s1, 12(a0)\n mv a0, a1\n ret");
}

__attribute__((naked, noinline)) static void swap(place *from, const place *to) {
    __asm__("sw ra, 0(a0)\n sw sp, 4(a0)\n sw s0, 8(a0)\n sw s1, 12(a0)\n"
            "lw ra, 0(a1)\n lw sp, 4(a1)\n lw s0, 8(a1)\n lw s1, 12(a1)\n ret");
}

static place mine, others[2];
static uint32_t stacks[2][160];
static volatile uint32_t passed;

static void coroutine(void) {
    int me = passed & 1;
    for (uint32_t i = 1;; i++) {
        passed = passed * 5 + i + (uint32_t)me;
        swap(&others[me], me ? &mine : &others[1]);
    }
}

static place out;

__attribute__((noinline)) static uint32_t dive(volatile uint32_t *deep, uint32_t n) {
    volatile uint32_t here[4] = {n, n * n, *deep, 1};
    if (n == 9)
        jump(&out, here[1] + here[2]);
    return dive(here, n + 1) + here[3];
}

static void leaps(void) {
#ifdef __riscv_32e
    for (int i = 0; i < 2; i++) {
        others[i].ra = (uint32_t)coroutine;
        others[i].sp = (uint32_t)(stacks[i] + 160);
    }
    for (int i = 0; i < 10; i++) {
        passed &= ~1u;
        swap(&mine, &others[0]); /* which goes on with the second, and that one comes back here */
        uint32_t v = passed;
        put(&v, 4);
    }
#endif
    volatile uint32_t zero = 0;
    uint32_t came = mark(&out);
    if (!came)
        dive(&zero, 0);
    put(&came, 4);
}

/* ------------------------------------------------------------- packed bytes */

typedef struct __attribute__((packed)) {
    uint8_t kind : 3, flag : 1, more : 4;
    uint32_t number;
    int16_t small;
    int32_t odd : 13;
    uint32_t rest : 19;
} record;

static void packed(void) {
    static record records[9];
    static uint8_t copy[sizeof records + 5];
    int32_t sum = 0;
    for (int i = 0; i < 9; i++) {
        uint32_t r = random32();
        records[i] = (record){.kind = r & 7,
                              .flag = r >> 3 & 1,
                              .more = r >> 4 & 15,
                              .number = r,
                              .small = (int16_t)r,
                              .odd = (int32_t)(r << 4) >> 19,
                              .rest = r >> 9 & 0x7ffff};
        records[i].number += records[i / 2].rest;
        sum += records[i].odd * records[i].small - records[i].more;
    }
    for (unsigned at = 0; at < 5; at++)
        memcpy(copy + at, (const uint8_t *)records + 4 - at, sizeof records - 4);
    put(records, sizeof records);
    put(copy, sizeof copy);
    put(&sum, 4);
}

/* ------------------------------------------------------ a frame of 3 KiB */

__attribute__((noinline)) static uint32_t large(uint32_t from) {
    uint32_t sieve[768];
    for (uint32_t i = 0; i < 768; i++)
        sieve[i] = from + i;
    for (uint32_t i = 2; i < 40; i++)
        for (uint32_t j = i * i; j < 768; j += i)
            sieve[j] = 0;
    uint32_t sum = 0;
    for (uint32_t i = 0; i < 768; i++)
        sum = sum * 31 + sieve[i];
    return sum;
}

#ifdef MADE /* cycles are counted from a listing, which knows nothing of this */
/* ------------------------------------------------------------ made at run time */

/* Code that is put together in RAM, changed and run again. */
static uint32_t workshop[8];

static uint32_t made(uint32_t a) {
    uint32_t v = a;
    for (uint32_t i = 0; i < 60; i++) {
        workshop[0] = (i & 0x7ff) << 20 | 10 << 15 | 10 << 7 | 0x13;       /* addi a0, a0, i */
        workshop[1] = (i & 7) << 20 | 10 << 15 | 1 << 12 | 11 << 7 | 0x13; /* slli a1, a0, i & 7 */
        workshop[2] = 11 << 20 | 10 << 15 | 4 << 12 | 10 << 7 | 0x33;      /* xor a0, a0, a1 */
        workshop[3] = 0x00008067;                                          /* ret */
        __asm__ volatile("" : : : "memory");
        __asm__ volatile(".4byte 0x0000100f"); /* fence.i */
        v = ((uint32_t(*)(uint32_t))workshop)(v);
    }
    return v;
}
#else
#define made(a) (a)
#endif

int main(void) {
    texts();
    many();
    jumps();
    leaps();
    packed();
    for (uint32_t i = 0; i < 2; i++) {
        uint32_t v = large(random32());
        put(&v, 4);
        v = made(v);
        put(&v, 4);
    }
    return 42;
}
