/* Words and half words at every address, in RAM and in flash. */
#include "firmware.h"

static const uint8_t constants[] = {0x81, 0x12, 0xf3, 0x94, 0xe5, 0x26, 0xb7, 0x48, 0xd9, 0x6a, 0x7b, 0xfc,
                                    0x0d, 0x8e, 0xaf, 0x30, 0x51, 0xc2, 0x63, 0xf4, 0x05, 0x96, 0x77, 0xe8};
static uint8_t bytes[24];

/* The compiler does not know where they lead. */
#define LOAD(name, instruction)                                                                                        \
    __attribute__((noinline)) static uint32_t name(const uint8_t *at) {                                                \
        uint32_t value;                                                                                                \
        __asm__(instruction " %0, 0(%1)" : "=r"(value) : "r"(at) : "memory");                                          \
        return value;                                                                                                  \
    }
LOAD(word, "lw")
LOAD(half, "lh")
LOAD(positive, "lhu")

__attribute__((noinline)) static void put_word(uint8_t *at, uint32_t value) {
    __asm__ volatile("sw %0, 0(%1)" : : "r"(value), "r"(at) : "memory");
}
__attribute__((noinline)) static void put_half(uint8_t *at, uint32_t value) {
    __asm__ volatile("sh %0, 0(%1)" : : "r"(value), "r"(at) : "memory");
}

/* On the stack, and at an address that the translator knows. */
__attribute__((noinline)) static uint32_t nearby(uint32_t value) {
    uint32_t out;
    __asm__ volatile("addi sp, sp, -16\n sw %1, 0(sp)\n sw %1, 4(sp)\n sh %1, 3(sp)\n sw %1, 9(sp)\n lw %0, 2(sp)\n"
                     "lh t0, 11(sp)\n add %0, %0, t0\n addi sp, sp, 16\n"
                     "la t0, bytes\n sw %0, 5(t0)\n lhu t1, 7(t0)\n add %0, %0, t1\n"
                     "la t0, constants\n lw t1, 3(t0)\n add %0, %0, t1\n lh t1, 5(t0)\n add %0, %0, t1"
                     : "=&r"(out)
                     : "r"(value)
                     : "t0", "t1", "memory");
    return out;
}

int main(void) {
    for (uint32_t i = 0; i < 20; i++) {
        uint32_t read[] = {word(constants + i), half(constants + i), positive(constants + i)};
        put(read, sizeof read);
        put_word(bytes + i, read[0]);
        put_half(bytes + (i * 7 + 1) % 20, read[2]);
        uint32_t again[] = {word(bytes + i / 2), half(bytes + i), positive(bytes + 20 - i), nearby(read[0])};
        put(again, sizeof again);
        put(bytes, sizeof bytes);
    }
    return 42;
}
