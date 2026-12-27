/* base.c - what lies between the simulation and a page: of a C library that what the runtime and the models use.
 *
 * A page has no system. Memory comes from the engine of the browser, and what is printed goes to the page. The
 * functions of math.h that the processor has not are those of musl, in musl/. */
#include "print.h"

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((import_module("page"), import_name("cry"))) void page_cry(const char *text, size_t size);
__attribute__((import_module("page"), import_name("end"))) _Noreturn void page_end(int code);

/* -------------------------------------------------------------- memory */

#define PAGE 65536
/* A block is a power of two with this in front of it, on a boundary of 64 bytes. What was freed waits for one of its
 * own size. */
#define SMALLEST 7
typedef struct block {
    struct block *next;
    size_t size;
    uint8_t shift;
} block;
#define FRONT 64

extern uint8_t __heap_base;
static uintptr_t end;
static block *waiting[32];

static void *cut(size_t size, bool zeroed) {
    int shift = SMALLEST;
    while (shift < 31 && ((size_t)1 << shift) - FRONT < size) {
        shift++;
    }
    if (shift == 31) {
        return NULL;
    }
    block *b = waiting[shift];
    if (b) {
        waiting[shift] = b->next;
    } else {
        if (!end) {
            end = ((uintptr_t)&__heap_base + FRONT - 1) & ~(uintptr_t)(FRONT - 1);
        }
        size_t all = (size_t)1 << shift, there = __builtin_wasm_memory_size(0) * (size_t)PAGE;
        if (all > there - end) {
            size_t pages = (all - (there - end) + PAGE - 1) / PAGE;
            if (__builtin_wasm_memory_grow(0, pages) == SIZE_MAX) {
                return NULL;
            }
        }
        b = (block *)end;
        end += all;
    }
    *b = (block){NULL, size, (uint8_t)shift};
    void *at = (uint8_t *)b + FRONT;
    if (zeroed) {
        memset(at, 0, size);
    }
    return at;
}

static block *of(void *at) {
    return (block *)(void *)((uint8_t *)at - FRONT);
}

void *malloc(size_t size) {
    return cut(size, false);
}

void *calloc(size_t count, size_t size) {
    size_t all;
    return __builtin_mul_overflow(count, size, &all) ? NULL : cut(all, true);
}

void *aligned_alloc(size_t alignment, size_t size) {
    return alignment <= FRONT ? cut(size, false) : NULL;
}

void free(void *at) {
    if (at) {
        block *b = of(at);
        b->next = waiting[b->shift];
        waiting[b->shift] = b;
    }
}

void *realloc(void *at, size_t size) {
    if (at && ((size_t)1 << of(at)->shift) - FRONT >= size) {
        of(at)->size = size;
        return at;
    }
    void *new = cut(size, false);
    if (at && new) {
        size_t old = of(at)->size;
        memcpy(new, at, old < size ? old : size);
        free(at);
    }
    return new;
}

/* ------------------------------------------------------- bytes and text */

/* The compiler must not turn these loops into calls of themselves. */
#define PLAIN __attribute__((no_builtin))

PLAIN void *memcpy(void *restrict to, const void *restrict from, size_t size) {
    __asm__("local.get %0\nlocal.get %1\nlocal.get %2\nmemory.copy 0, 0" : : "r"(to), "r"(from), "r"(size) : "memory");
    return to;
}
PLAIN void *memmove(void *to, const void *from, size_t size) {
    __asm__("local.get %0\nlocal.get %1\nlocal.get %2\nmemory.copy 0, 0" : : "r"(to), "r"(from), "r"(size) : "memory");
    return to;
}
PLAIN void *memset(void *at, int byte, size_t size) {
    __asm__("local.get %0\nlocal.get %1\nlocal.get %2\nmemory.fill 0" : : "r"(at), "r"(byte), "r"(size) : "memory");
    return at;
}
PLAIN int memcmp(const void *a, const void *b, size_t size) {
    const uint8_t *p = a, *q = b;
    for (; size && *p == *q; size--, p++, q++) {
    }
    return size ? *p - *q : 0;
}
int bcmp(const void *a, const void *b, size_t size) {
    return memcmp(a, b, size);
}
PLAIN void *memchr(const void *at, int byte, size_t size) {
    const uint8_t *p = at;
    for (; size; size--, p++) {
        if (*p == (uint8_t)byte) {
            return (void *)(uintptr_t)p;
        }
    }
    return NULL;
}
PLAIN size_t strlen(const char *text) {
    size_t size = 0;
    while (text[size]) {
        size++;
    }
    return size;
}
PLAIN int strncmp(const char *a, const char *b, size_t size) {
    for (; size && *a && *a == *b; size--, a++, b++) {
    }
    return size ? (uint8_t)*a - (uint8_t)*b : 0;
}
PLAIN int strcmp(const char *a, const char *b) {
    return strncmp(a, b, SIZE_MAX);
}
char *strcpy(char *restrict to, const char *restrict from) {
    return memcpy(to, from, strlen(from) + 1);
}
PLAIN char *strncpy(char *restrict to, const char *restrict from, size_t size) {
    size_t i = 0;
    for (; i < size && from[i]; i++) {
        to[i] = from[i];
    }
    for (; i < size; i++) {
        to[i] = 0;
    }
    return to;
}
char *strncat(char *restrict to, const char *restrict from, size_t size) {
    size_t at = strlen(to), i = 0;
    for (; i < size && from[i]; i++) {
        to[at + i] = from[i];
    }
    to[at + i] = 0;
    return to;
}
char *strcat(char *restrict to, const char *restrict from) {
    return strncat(to, from, SIZE_MAX);
}
PLAIN char *strchr(const char *text, int c) {
    for (; *text != (char)c; text++) {
        if (!*text) {
            return NULL;
        }
    }
    return (char *)(uintptr_t)text;
}
PLAIN char *strrchr(const char *text, int c) {
    const char *last = NULL;
    do {
        if (*text == (char)c) {
            last = text;
        }
    } while (*text++);
    return (char *)(uintptr_t)last;
}
static size_t span(const char *text, const char *of, bool in) {
    size_t size = 0;
    while (text[size] && (strchr(of, text[size]) != NULL) == in) {
        size++;
    }
    return size;
}
size_t strspn(const char *text, const char *of) {
    return span(text, of, true);
}
size_t strcspn(const char *text, const char *of) {
    return span(text, of, false);
}
char *strpbrk(const char *text, const char *of) {
    text += strcspn(text, of);
    return *text ? (char *)(uintptr_t)text : NULL;
}
PLAIN char *strstr(const char *text, const char *part) {
    for (size_t size = strlen(part);; text++) {
        if (!strncmp(text, part, size)) {
            return (char *)(uintptr_t)text;
        }
        if (!*text) {
            return NULL;
        }
    }
}
char *strtok(char *restrict text, const char *restrict between) {
    static char *next;
    char *at = text ? text : next;
    if (!at) {
        return NULL;
    }
    at += strspn(at, between);
    if (!*at) {
        return next = NULL;
    }
    char *stop = at + strcspn(at, between);
    next = *stop ? stop + 1 : NULL;
    *stop = 0;
    return at;
}

/* ------------------------------------------------------------- numbers */

static unsigned long long digits(const char *text, char **stop, int base, unsigned long long most, bool *below) {
    const char *at = text;
    while (*at == ' ' || (*at >= '\t' && *at <= '\r')) {
        at++;
    }
    *below = *at == '-';
    at += *at == '-' || *at == '+';
    if ((base == 0 || base == 16) && at[0] == '0' && (at[1] | 32) == 'x') {
        at += 2;
        base = 16;
    } else if (base == 0) {
        base = *at == '0' ? 8 : 10;
    }
    unsigned long long value = 0;
    const char *first = at;
    for (;; at++) {
        int c = *at, d = c >= '0' && c <= '9' ? c - '0' : (c | 32) >= 'a' && (c | 32) <= 'z' ? (c | 32) - 'a' + 10 : 99;
        if (d >= base) {
            break;
        }
        value = value > (most - (unsigned)d) / (unsigned)base ? most : value * (unsigned)base + (unsigned)d;
    }
    if (stop) {
        *stop = (char *)(uintptr_t)(at == first ? text : at);
    }
    return value;
}
long long strtoll(const char *restrict text, char **restrict stop, int base) {
    bool below;
    unsigned long long v = digits(text, stop, base, (unsigned long long)INT64_MAX + 1, &below);
    return below ? (long long)-v : v > INT64_MAX ? INT64_MAX : (long long)v;
}
unsigned long long strtoull(const char *restrict text, char **restrict stop, int base) {
    bool below;
    unsigned long long v = digits(text, stop, base, UINT64_MAX, &below);
    return below ? -v : v;
}
long strtol(const char *restrict text, char **restrict stop, int base) {
    long long v = strtoll(text, stop, base);
    return v > INT32_MAX ? INT32_MAX : v < INT32_MIN ? INT32_MIN : (long)v;
}
unsigned long strtoul(const char *restrict text, char **restrict stop, int base) {
    unsigned long long v = strtoull(text, stop, base);
    return v > UINT32_MAX ? UINT32_MAX : (unsigned long)v;
}
int atoi(const char *text) {
    return (int)strtol(text, NULL, 10);
}
long atol(const char *text) {
    return strtol(text, NULL, 10);
}
int abs(int x) {
    return x < 0 ? -x : x;
}
long labs(long x) {
    return x < 0 ? -x : x;
}
long long llabs(long long x) {
    return x < 0 ? -x : x;
}

/* clang turns shifts, products and divisions of 128 bits into these. */
typedef unsigned __int128 wide;
typedef union halves {
    wide all;
    struct {
        uint64_t low, high;
    };
} halves;

wide __ashlti3(wide a, int by) {
    halves x = {a};
    if (by >= 64) {
        x = (halves){.low = 0, .high = x.low << (by - 64)};
    } else if (by) {
        x = (halves){.low = x.low << by, .high = x.high << by | x.low >> (64 - by)};
    }
    return x.all;
}
wide __lshrti3(wide a, int by) {
    halves x = {a};
    if (by >= 64) {
        x = (halves){.low = x.high >> (by - 64), .high = 0};
    } else if (by) {
        x = (halves){.low = x.low >> by | x.high << (64 - by), .high = x.high >> by};
    }
    return x.all;
}
__int128 __ashrti3(__int128 a, int by) {
    halves x = {(wide)a};
    int64_t high = (int64_t)x.high;
    if (by >= 64) {
        x = (halves){.low = (uint64_t)(high >> (by - 64)), .high = (uint64_t)(high >> 63)};
    } else if (by) {
        x = (halves){.low = x.low >> by | x.high << (64 - by), .high = (uint64_t)(high >> by)};
    }
    return (__int128)x.all;
}

wide __multi3(wide a, wide b) {
    uint64_t al = (uint64_t)a, bl = (uint64_t)b, a0 = (uint32_t)al, a1 = al >> 32, b0 = (uint32_t)bl, b1 = bl >> 32;
    uint64_t p = a0 * b0, q = a1 * b0 + (p >> 32), r = a0 * b1 + (uint32_t)q;
    uint64_t high = a1 * b1 + (q >> 32) + (r >> 32) + (uint64_t)(a >> 64) * bl + al * (uint64_t)(b >> 64);
    return (wide)high << 64 | (r << 32 | (uint32_t)p);
}

static wide divide(wide a, wide b, wide *rest) {
    if (!(a >> 64) && !(b >> 64)) {
        *rest = (uint64_t)a % (uint64_t)b;
        return (uint64_t)a / (uint64_t)b;
    }
    wide quotient = 0, r = 0;
    int first = a >> 64 ? 127 - __builtin_clzll((uint64_t)(a >> 64)) : 63;
    for (int i = first; i >= 0; i--) {
        r = r << 1 | (a >> i & 1);
        if (r >= b) {
            r -= b;
            quotient |= (wide)1 << i;
        }
    }
    *rest = r;
    return quotient;
}
wide __udivti3(wide a, wide b) {
    wide rest;
    return divide(a, b, &rest);
}
wide __umodti3(wide a, wide b) {
    wide rest;
    divide(a, b, &rest);
    return rest;
}
__int128 __divti3(__int128 a, __int128 b) {
    wide rest, q = divide(a < 0 ? -(wide)a : (wide)a, b < 0 ? -(wide)b : (wide)b, &rest);
    return (a < 0) != (b < 0) ? -(__int128)q : (__int128)q;
}
__int128 __modti3(__int128 a, __int128 b) {
    wide rest;
    divide(a < 0 ? -(wide)a : (wide)a, b < 0 ? -(wide)b : (wide)b, &rest);
    return a < 0 ? -(__int128)rest : (__int128)rest;
}
double __floatuntidf(wide a) {
    return (double)(uint64_t)(a >> 64) * 0x1p64 + (double)(uint64_t)a;
}
double __floattidf(__int128 a) {
    return a < 0 ? -__floatuntidf(-(wide)a) : __floatuntidf((wide)a);
}

/* What is no number gives way to one that is, which the instructions of the processor see otherwise. */
double fmax(double a, double b) {
    return isnan(a) ? b : isnan(b) ? a : __builtin_wasm_max_f64(a, b);
}
double fmin(double a, double b) {
    return isnan(a) ? b : isnan(b) ? a : __builtin_wasm_min_f64(a, b);
}
double _hypot(double x, double y) {
    extern double nh_hypot(double, double);
    return nh_hypot(x, y);
}
long long llrint(double x) {
    return (long long)rint(x);
}
long lrint(double x) {
    return (long)rint(x);
}
long long llround(double x) {
    return (long long)round(x);
}
long lround(double x) {
    return (long)round(x);
}

/* Those for `float`: worked out as `double` and rounded once more, as good as they need to be. */
#define ONE(name)                                                                                                      \
    float name##f(float x) {                                                                                           \
        return (float)name(x);                                                                                         \
    }
#define TWO(name)                                                                                                      \
    float name##f(float x, float y) {                                                                                  \
        return (float)name(x, y);                                                                                      \
    }
ONE(acos)
ONE(asin)
ONE(atan)
ONE(cos)
ONE(sin)
ONE(tan)
ONE(cosh)
ONE(sinh)
ONE(tanh)
ONE(acosh)
ONE(asinh)
ONE(atanh)
ONE(exp)
ONE(exp2)
ONE(expm1)
ONE(log)
ONE(log10)
ONE(log1p)
ONE(log2)
ONE(cbrt)
ONE(erf)
ONE(erfc)
ONE(round)
TWO(atan2)
TWO(pow)
TWO(fmod)
TWO(remainder)
TWO(fdim)
TWO(fmax)
TWO(fmin)
TWO(_hypot)
long lrintf(float x) {
    return lrint(x);
}
long lroundf(float x) {
    return lround(x);
}

/* ------------------------------------------------------------- sorting */

/* What is equal stays in its order, as with the C library of Linux: the same run on both. */
void qsort(void *at, size_t count, size_t size, int (*order)(const void *, const void *)) {
    if (count < 2) {
        return;
    }
    size_t half = count / 2;
    uint8_t *all = at, *right = all + half * size, *left = malloc(half * size);
    if (!left) {
        abort();
    }
    qsort(all, half, size, order);
    qsort(right, count - half, size, order);
    memcpy(left, all, half * size);
    const uint8_t *a = left, *a_end = left + half * size, *b = right, *b_end = all + count * size;
    for (uint8_t *to = all; a < a_end; to += size) {
        const uint8_t **from = b < b_end && order(b, a) < 0 ? &b : &a;
        memmove(to, *from, size);
        *from += size;
    }
    free(left);
}
void *bsearch(const void *key, const void *at, size_t count, size_t size, int (*order)(const void *, const void *)) {
    const uint8_t *from = at;
    while (count) {
        const uint8_t *middle = from + count / 2 * size;
        int is = order(key, middle);
        if (!is) {
            return (void *)(uintptr_t)middle;
        }
        if (is > 0) {
            from = middle + size;
            count--;
        }
        count /= 2;
    }
    return NULL;
}

/* ------------------------------------------------------------ printing */

void nh_out(nh_print *p, const char *text, size_t size) {
    if (p->size < p->room) {
        size_t left = p->room - p->size;
        memcpy(p->to + p->size, text, size < left ? size : left);
    }
    p->size += size;
}

static void fill(nh_print *p, char with, int count) {
    for (; count > 0; count--) {
        nh_out(p, &with, 1);
    }
}

static void print(nh_print *p, const char *format, va_list list) {
    static const char flags[] = "-+ 0#";
    while (*format) {
        size_t plain = 0;
        while (format[plain] && format[plain] != '%') {
            plain++;
        }
        nh_out(p, format, plain);
        format += plain;
        if (!*format) {
            return;
        }
        format++;
        unsigned set = 0;
        for (; *format && strchr(flags, *format); format++) {
            set |= 1u << (*format - ' ');
        }
        const unsigned left = 1u << ('-' - ' '), zero = 1u << ('0' - ' ');
        int width = 0, precision = -1;
        if (*format == '*') {
            width = va_arg(list, int);
            format++;
            if (width < 0) {
                set |= left;
                width = -width;
            }
        } else {
            for (; *format >= '0' && *format <= '9'; format++) {
                width = width * 10 + *format - '0';
            }
        }
        if (*format == '.') {
            format++;
            precision = 0;
            if (*format == '*') {
                precision = va_arg(list, int);
                format++;
            } else {
                for (; *format >= '0' && *format <= '9'; format++) {
                    precision = precision * 10 + *format - '0';
                }
            }
            precision = precision < 0 ? -1 : precision;
        }
        if (set & left) {
            set &= ~zero;
        }
        int size = 0; /* 1: long, 2: long long */
        for (; *format && strchr("lhzjt", *format); format++) {
            size += *format == 'l' ? 1 : *format == 'h' ? -1 : *format == 'j' ? 2 : 0;
        }
        char kind = *format++, text[72], *at = text + sizeof text, front[3];
        int length = 0;
        size_t before = 0;
        switch (kind) {
        case '%':
            nh_out(p, "%", 1);
            continue;
        case 'c':
            text[0] = (char)va_arg(list, int);
            at = text;
            length = 1;
            break;
        case 's':
            at = va_arg(list, char *);
            at = at ? at : (char[]){"(null)"};
            for (; length != precision && at[length]; length++) {
            }
            break;
        case 'a':
        case 'A':
        case 'e':
        case 'E':
        case 'f':
        case 'F':
        case 'g':
        case 'G':
            nh_fmt_fp(p, va_arg(list, double), width, precision, (int)set, kind, 0);
            continue;
        case 'p':
            set |= 1u << ('#' - ' ');
            __attribute__((fallthrough));
        case 'd':
        case 'i':
        case 'u':
        case 'x':
        case 'X':
        case 'o': {
            unsigned long long v;
            if (kind == 'd' || kind == 'i') {
                long long s = size >= 2 ? va_arg(list, long long) : va_arg(list, int);
                s = size == -1 ? (short)s : size == -2 ? (signed char)s : s;
                v = s < 0 ? -(unsigned long long)s : (unsigned long long)s;
                if (s < 0 || set & (1u << ('+' - ' ') | 1u)) {
                    front[before++] = s < 0 ? '-' : set & 1u << ('+' - ' ') ? '+' : ' ';
                }
            } else {
                v = size >= 2 ? va_arg(list, unsigned long long) : va_arg(list, unsigned);
                v = size == -1 ? (unsigned short)v : size == -2 ? (unsigned char)v : v;
            }
            bool hex = kind == 'x' || kind == 'X' || kind == 'p';
            unsigned base = hex ? 16 : kind == 'o' ? 8 : 10;
            if (hex && v && set & 1u << ('#' - ' ')) {
                front[before++] = '0';
                front[before++] = kind == 'X' ? 'X' : 'x';
            }
            for (; v; v /= base) {
                *--at = (kind == 'X' ? "0123456789ABCDEF" : "0123456789abcdef")[v % base];
                length++;
            }
            if (kind == 'o' && set & 1u << ('#' - ' ') && precision <= length) {
                precision = length + 1;
            }
            int least = precision >= 0 ? precision : set & zero ? width - (int)before : 1;
            least = least < 1 && precision < 0 ? 1 : least;
            int zeros = least > length ? least - length : 0, room = width - (int)before - zeros - length;
            fill(p, ' ', set & left ? 0 : room);
            nh_out(p, front, before);
            fill(p, '0', zeros);
            nh_out(p, at, (size_t)length);
            fill(p, ' ', set & left ? room : 0);
            continue;
        }
        default:
            /* Nobody writes that. It is shown as it stands. */
            nh_out(p, &kind, kind ? 1 : 0);
            format -= !kind;
            continue;
        }
        fill(p, ' ', set & left ? 0 : width - length);
        nh_out(p, at, (size_t)length);
        fill(p, ' ', set & left ? width - length : 0);
    }
}

int vsnprintf(char *restrict to, size_t size, const char *restrict format, va_list list) {
    nh_print p = {to, size ? size - 1 : 0, 0};
    print(&p, format, list);
    if (size) {
        to[p.size < size ? p.size : size - 1] = 0;
    }
    return (int)p.size;
}
int snprintf(char *restrict to, size_t size, const char *restrict format, ...) {
    va_list list;
    va_start(list, format);
    int n = vsnprintf(to, size, format, list);
    va_end(list);
    return n;
}
int vfprintf(FILE *restrict file, const char *restrict format, va_list list) {
    (void)file;
    char text[1024];
    int n = vsnprintf(text, sizeof text, format, list);
    page_cry(text, (size_t)n < sizeof text ? (size_t)n : sizeof text - 1);
    return n;
}
int fprintf(FILE *restrict file, const char *restrict format, ...) {
    va_list list;
    va_start(list, format);
    int n = vfprintf(file, format, list);
    va_end(list);
    return n;
}
int vprintf(const char *restrict format, va_list list) {
    return vfprintf(stdout, format, list);
}
int printf(const char *restrict format, ...) {
    va_list list;
    va_start(list, format);
    int n = vfprintf(stdout, format, list);
    va_end(list);
    return n;
}
int fputs(const char *restrict text, FILE *restrict file) {
    (void)file;
    page_cry(text, strlen(text));
    return 0;
}
int fputc(int c, FILE *file) {
    (void)file;
    page_cry(&(char){(char)c}, 1);
    return c;
}
int puts(const char *text) {
    return printf("%s\n", text);
}
int putchar(int c) {
    return fputc(c, stdout);
}
size_t fwrite(const void *restrict from, size_t size, size_t count, FILE *restrict file) {
    (void)file;
    page_cry(from, size * count);
    return count;
}
int fflush(FILE *file) {
    (void)file;
    return 0;
}

_Noreturn void exit(int code) {
    page_end(code);
}
_Noreturn void abort(void) {
    page_end(134);
}
