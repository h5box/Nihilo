/* foreign.c - a program for GCC and newlib, with nothing of ours in it: start-up code, vectors and
 * sections of its own, formatted floating point, a heap, and functions that it copies to RAM by itself. */
#include <math.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern uint32_t _sidata[], _sdata[], _edata[], _sbss[], _ebss[], _end[], _estack[];

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}
int _write(int to, const char *from, int length) {
    static uint32_t file;
    (void)to;
    if (!file)
        file = debugger(1, (const uint32_t[]){(uint32_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)from, (uint32_t)length});
    return length;
}
void *_sbrk(ptrdiff_t by) {
    static char *end = (char *)_end;
    char *was = end;
    end += by;
    return was;
}

static volatile uint32_t ticks;
static void tick(void) {
    ticks++;
}
static void fails(void) {
    printf("a fault\n");
    debugger(0x18, 0);
}

int main(void);
__attribute__((noreturn)) static void begin(void) {
    memcpy(_sdata, _sidata, (size_t)((char *)_edata - (char *)_sdata));
    memset(_sbss, 0, (size_t)((char *)_ebss - (char *)_sbss));
#ifdef __ARM_FP
    *(volatile uint32_t *)0xe000ed88 |= 0xf << 20;
    __asm__ volatile("dsb\n isb");
#endif
    main();
    fflush(stdout);
    debugger(0x18, (const void *)0x20026);
    for (;;)
        ;
}
__attribute__((section(".vectors"), used)) static const void *const vectors[16] = {
    _estack,
    begin,
    [3] = fails,
    [15] = tick,
};

static int by_size(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return x < y ? -1 : x > y;
}

/* Position independent, so that it runs wherever it is copied to. */
__attribute__((noinline, aligned(4))) static uint32_t crc(const uint8_t *from, uint32_t length) {
    uint32_t v = 0xffffffff;
    while (length--) {
        v ^= *from++;
        for (int i = 0; i < 8; i++)
            v = v & 1 ? v >> 1 ^ 0xedb88320 : v >> 1;
    }
    return ~v;
}
__attribute__((noinline, aligned(4))) static void behind(void) {}

static jmp_buf place;
__attribute__((noinline)) static void leaves(int n) {
    if (n)
        leaves(n - 1);
    longjmp(place, 7);
}

int main(void) {
    *(volatile uint32_t *)0xe000e014 = 4999;
    *(volatile uint32_t *)0xe000e018 = 0;
    *(volatile uint32_t *)0xe000e010 = 7;

    double *list = malloc(100 * sizeof *list);
    uint32_t seed = 1;
    for (int i = 0; i < 100; i++) {
        seed = seed * 1103515245 + 12345;
        list[i] = sin(seed >> 16) * 1000;
    }
    qsort(list, 100, sizeof *list, by_size);
    for (int i = 0; i < 100; i += 9)
        printf("%d: %.6f %g %a\n", i, list[i], exp(list[i] / 100), sqrt(fabs(list[i])));
    free(list);

    uint32_t code[64];
    uint32_t from = (uint32_t)crc & ~1u, length = ((uint32_t)behind & ~1u) - from;
    if (length > sizeof code)
        printf("%u bytes are too long\n", (unsigned)length);
    memcpy(code, (const void *)from, sizeof code);
    __asm__ volatile("dsb\n isb");
    uint32_t (*copied)(const uint8_t *, uint32_t) = (uint32_t(*)(const uint8_t *, uint32_t))((uint32_t)code | 1);
    printf("%08x %08x\n", (unsigned)crc((const uint8_t *)"123456789", 9),
           (unsigned)copied((const uint8_t *)"123456789", 9));

    int n = setjmp(place);
    if (!n)
        leaves(5);
    char text[40];
    snprintf(text, sizeof text, "%s %lld %5.3e", "back", 123456789012345678LL / (n - 4), strtod("6.02214076e23", NULL));
    puts(text);
    float x = 3.0f;
    for (int i = 0; i < 20; i++)
        x = x * 0.75f + sqrtf(x) - 0.125f;
    printf("%.9g %d\n", x, (int)lroundf(x * 100));
    while (ticks < 5)
        __asm__ volatile("wfi");
    puts("ticks");
    return 0;
}
