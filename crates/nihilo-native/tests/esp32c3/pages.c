/* The table of pages decides which part of the flash is seen at an address (TRM 3.3.3): one twice, one instead of
 * another, and as before. */
#include "hal.h"

#define print ((int (*)(const char *, ...))0x40000040)
#define PAGE 0x10000u
#define TABLE ((volatile uint32_t *)0x600c5000)

typedef uint32_t function(uint32_t n);
function triples, squares;

/* In RAM, since the pages move under it */
__attribute__((section(".ramcode"), noinline)) static void shows(uint32_t at, uint32_t page) {
    TABLE[at] = page;
    ((void (*)(void))0x400004d8)(); /* Cache_Invalidate_ICache_All */
}

static uint32_t page_of(function *f) {
    return ((uint32_t)f - 0x42000000) / PAGE;
}

static void calls(const char *when, uint32_t spare) {
    /* Through a variable, so that the compiler does not know the answer. */
    function *volatile f[] = {triples, squares};
    print("%s: %d %d", when, f[0](7), f[1](7));
    if (TABLE[spare] < spare) {
        f[0] = (function *)(0x42000000 + spare * PAGE);
        print(", spare %d", f[0](7));
    }
    print("\n");
}

int main(void) {
    enum { SPARE = 20 };
    uint32_t a = page_of(triples), b = page_of(squares);
    calls("at first", SPARE);
    shows(SPARE, a);
    calls("the first one twice", SPARE);
    shows(SPARE, b);
    calls("the second one twice", SPARE);
    shows(a, b);
    calls("nothing but the second", SPARE);
    shows(a, a);
    shows(SPARE, 0x100);
    calls("no spare", SPARE);
    shows(SPARE, SPARE);
    calls("as at first", SPARE);
    print("done\n");
    for (;;)
        hal_idle();
}

/* Each at the start of a page, and the first one alone in its own */
__attribute__((aligned(0x10000), noinline)) uint32_t triples(uint32_t n) {
    for (uint32_t i = 0, step = n; i < 2; i++)
        n += step;
    return n;
}
__attribute__((aligned(0x10000), noinline)) uint32_t squares(uint32_t n) {
    return n * n;
}
