/* Reads the flash through its address and through three windows, one that leaves nothing in the cache, one that does
 * not look there, and one that does neither. Which reads were slow goes to the console. The numbers are those of a real
 * RP2040, whose windows are such ones: xip_missed_in_windows_ in examples/truth/records/rp2040-exact-silicon-b2.txt. */
#include "chip_registers.h"
#include "firmware.h"

#define WINDOW(n) (0x60000000u + ((uint32_t)(n) << 24))
#define SLOW 500u /* cycles, of which a line takes 1000 */

/* Behind the code, with room between what is read */
__attribute__((aligned(64))) static const uint32_t far[8 * 16] = {[0] = 1, [16] = 2, [32] = 3, [48] = 4};

__attribute__((noinline)) static uint32_t slow(uint32_t at) {
    uint32_t began = CHIP(REG_COUNT);
    (void)*(volatile const uint32_t *)at;
    return CHIP(REG_COUNT) - began > SLOW;
}
__attribute__((noinline)) static uint32_t slow_at_known(uint32_t *sum) {
    uint32_t t[8];
#define TIMED(k, at)                                                                                                   \
    t[k] = CHIP(REG_COUNT);                                                                                            \
    *sum += *(volatile const uint32_t *)(at);                                                                          \
    t[k + 1] = CHIP(REG_COUNT);
    TIMED(0, FAR)
    TIMED(2, FAR + 0x40 + WINDOW(0) - FLASH)
    TIMED(4, FAR + 0x80 + WINDOW(1) - FLASH)
    TIMED(6, FAR + 0xc0 + WINDOW(2) - FLASH)
    uint32_t all = 0;
    for (uint32_t k = 0; k < 4; k++)
        all |= (uint32_t)(t[2 * k + 1] - t[2 * k] > SLOW) << k;
    return all;
}

int main(void) {
    static const uint8_t orders[7][4] = {{0, 0, 0, 0}, {1, 1, 0, 1}, {2, 2, 0, 2}, {3, 3, 0, 3},
                                         {1, 0, 0, 1}, {2, 0, 0, 2}, {0, 1, 2, 3}};
    static const uint8_t real[7] = {1, 7, 11, 15, 3, 9, 13};
    uint32_t wrong = 0, sum = 0;
    CHIP(REG_PACE) = 1;
    slow((uint32_t)&far[7 * 16]);
    for (uint32_t i = 0; i < 7; i++) {
        uint32_t line = (uint32_t)&far[i * 16] + 32, seen = 0;
        for (uint32_t k = 0; k < 4; k++)
            seen |= slow(orders[i][k] ? line - FLASH + WINDOW(orders[i][k] - 1) : line) << k;
        put(&seen, 4);
        wrong += seen != real[i];
    }
    slow_at_known(&sum);
    uint32_t seen = slow_at_known(&sum);
    put(&seen, 4);
    return wrong || seen != 14 || sum != 20 ? 1 : 42;
}
