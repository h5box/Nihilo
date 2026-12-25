/* Works on 8 KiB of memory at AT in all the ways there are: at addresses known ahead of time and at others, whole words
 * and parts of them, up to the last byte. With RUN it jumps there. */
#include "firmware.h"

#define WORDS ((volatile uint32_t *)AT)
#define SIZE 0x2000u

static struct {
    uint32_t sum, first, last;
    uint32_t some[16];
} seen;

__attribute__((noinline)) static void fill(uint32_t *at, uint32_t n) {
    for (uint32_t i = 0; i < n; i++)
        at[i] = i * 2654435761u;
}
__attribute__((noinline)) static uint32_t sum(const uint8_t *at, uint32_t n) {
    uint32_t v = 0;
    for (uint32_t i = 0; i < n; i++)
        v = v * 31 + at[i];
    return v;
}

int main(void) {
    volatile uint32_t none = 0;
#ifdef RUN
    WORDS[0] = 0x47704770; /* bx lr, twice */
#ifdef __arm__
    ((void (*)(void))(AT + none + 1))();
#else
    ((void (*)(void))(AT + none))();
#endif
#endif
    uint8_t *bytes = (uint8_t *)(AT + none);
    fill((uint32_t *)bytes, SIZE / 4);
    WORDS[1] = 0x12345678;
    WORDS[2] += WORDS[1];
    ((volatile uint8_t *)AT)[13] = 0x9a;
    ((volatile int16_t *)AT)[9] = -2;
    bytes[SIZE - 1] = 0x55;
    memcpy(bytes + 100, bytes + 1001, 333);
#ifndef __arm__
    /* The other cores here need whole words, or the test is of something else. */
#elif __ARM_ARCH >= 7
    *(volatile uint32_t *)(bytes + none + 501) = 0xcafef00d;
    seen.some[0] = *(volatile uint32_t *)(bytes + none + 502);
    volatile float *f = (volatile float *)(bytes + 2000);
    f[0] = 1.5f;
    f[1] = f[0] * 3;
#endif
    memcpy(seen.some + 1, bytes + 96, sizeof seen.some - 4);
    seen.sum = sum(bytes, SIZE);
    seen.first = WORDS[0];
    seen.last = WORDS[SIZE / 4 - 1];
    put(&seen, sizeof seen);
    leave(0);
}
