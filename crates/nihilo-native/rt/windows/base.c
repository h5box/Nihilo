/* base.c - what lies between a program for Windows and the system.
 *
 * It needs nothing installed but clang and lld. The C library is ucrtbase.dll, which is part of Windows since
 * version 10. What clang expects from a library of its own, and what C11 has and ucrtbase.dll has not, is here. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *handle;

int main(void);

/* The system begins here. */
void mainCRTStartup(void) {
    exit(main());
}

/* The heap of the system is the only one here, whatever stdlib.h calls it. */
__declspec(dllimport) handle GetProcessHeap(void);
__declspec(dllimport) void *HeapAlloc(handle heap, uint32_t flags, size_t size);
__declspec(dllimport) int HeapFree(handle heap, uint32_t flags, void *at);
#define ZEROED 8

/* Blocks begin with where they were cut from and how large they are, on a boundary of 64 bytes each: then
 * free() is one for all of them, as C11 has it. */
typedef struct block {
    void *whole;
    size_t size;
} block;

static void *cut(size_t size, bool zeroed) {
    if (size > SIZE_MAX - 128) {
        return NULL;
    }
    void *whole = HeapAlloc(GetProcessHeap(), zeroed ? ZEROED : 0, size + 128);
    if (!whole) {
        return NULL;
    }
    uint8_t *at = (uint8_t *)(((uintptr_t)whole + sizeof(block) + 63) & ~(uintptr_t)63);
    ((block *)(void *)at)[-1] = (block){whole, size};
    return at;
}

void *malloc(size_t size) {
    return cut(size, false);
}

void *calloc(size_t count, size_t size) {
    size_t all;
    return __builtin_mul_overflow(count, size, &all) ? NULL : cut(all, true);
}

void *aligned_alloc(size_t alignment, size_t size) {
    return alignment <= 64 ? cut(size, false) : NULL;
}

void free(void *at) {
    if (at) {
        HeapFree(GetProcessHeap(), 0, ((block *)at)[-1].whole);
    }
}

void *realloc(void *at, size_t size) {
    void *new = cut(size, false);
    if (at && new) {
        size_t old = ((block *)at)[-1].size;
        memcpy(new, at, old < size ? old : size);
        free(at);
    }
    return new;
}

int _setmode(int file, int mode);

FILE *nh_binary(int which) {
    _setmode(which, 0x8000);
    return __acrt_iob_func((unsigned)which);
}

/* Says that somebody calculates with fractions; the linker asks for the name. */
int _fltused = 0x9875;

/* Before a function takes more than a page of stack it has to touch each page in turn. `rax` is how much it takes
 * and stays as it is. */
__asm__(".globl __chkstk\n"
        "__chkstk:\n"
        "  pushq %rcx\n"
        "  pushq %rax\n"
        "  leaq 24(%rsp), %rcx\n"
        "  cmpq $4096, %rax\n"
        "  jb 2f\n"
        "1:\n"
        "  subq $4096, %rcx\n"
        "  testq %rcx, (%rcx)\n"
        "  subq $4096, %rax\n"
        "  cmpq $4096, %rax\n"
        "  jae 1b\n"
        "2:\n"
        "  subq %rax, %rcx\n"
        "  testq %rcx, (%rcx)\n"
        "  popq %rax\n"
        "  popq %rcx\n"
        "  retq\n");

/* clang turns divisions of 128 bits into these two. */
typedef unsigned __int128 wide;

static wide divide(wide a, wide b, wide *rest) {
    wide quotient = 0, r = 0;
    if (!(a >> 64) && !(b >> 64)) {
        *rest = (uint64_t)a % (uint64_t)b;
        return (uint64_t)a / (uint64_t)b;
    }
    if (!(b >> 64)) {
        /* The upper half first, so that the rest fits one division of the processor, 128 by 64 bits. */
        uint64_t d = (uint64_t)b, high = (uint64_t)(a >> 64) / d, left = (uint64_t)(a >> 64) % d, low;
        __asm__("divq %4" : "=a"(low), "=d"(left) : "a"((uint64_t)a), "d"(left), "r"(d) : "cc");
        *rest = left;
        return (wide)high << 64 | low;
    }
    for (int i = 127; i >= 0; i--) {
        r = r << 1 | (a >> i & 1);
        if (r >= b) {
            r -= b;
            quotient |= (wide)1 << i;
        }
    }
    *rest = r;
    return quotient;
}

/* These have the calling convention of the library that clang expects: the result in a vector register. */
typedef uint64_t two __attribute__((vector_size(16)));

two __udivti3(const wide *a, const wide *b) {
    wide rest, q = divide(*a, *b, &rest);
    return (two){(uint64_t)q, (uint64_t)(q >> 64)};
}

two __umodti3(const wide *a, const wide *b) {
    wide rest;
    divide(*a, *b, &rest);
    return (two){(uint64_t)rest, (uint64_t)(rest >> 64)};
}
