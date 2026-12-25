/* SPDX-License-Identifier: Apache-2.0
 * Minimal repro for 08-17: Touch two unrelated unmodelled peripherals on
 * STM32G031 (DBG and CRC, both routed through refuse(p, what) -> nh_fault(p,
 * "%s is not modelled", what)). Because core.c:1383 deduplicates on the raw
 * format string before vsnprintf(), only "DBG is not modelled" is emitted;
 * "CRC is not modelled" is silently dropped.
 */
#include <stdint.h>

#define REG32(addr) (*(volatile uint32_t *)(addr))

#define RCC_AHBENR  REG32(0x40021038u)
#define RCC_APBENR1 REG32(0x4002103Cu)
#define DBG_IDCODE  REG32(0x40015800u)
#define CRC_DR      REG32(0x40023000u)

int main(void) {
    /* 1. Touch unmodelled DBG block -> emits "DBG is not modelled". */
    RCC_APBENR1 |= (1u << 27);
    (void)DBG_IDCODE;

    /* 2. Touch unrelated unmodelled CRC block -> "CRC is not modelled" is silently lost! */
    RCC_AHBENR |= (1u << 12);
    CRC_DR = 0x12345678u;
    (void)CRC_DR;

    for (;;) {
    }
}
