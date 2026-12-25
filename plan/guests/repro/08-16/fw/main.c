/* SPDX-License-Identifier: Apache-2.0
 * Minimal repro for 08-16: On STM32G031/G431/G474, FLASH_CR.OPTLOCK (bit 30)
 * is set-only (rs): writing 0 leaves OPTLOCK=1 (RM0444 3.7.5 p. 113, RM0440
 * 5.7.6 p. 210). embassy-stm32 (src/flash/v4.rs:105) writes FLASH_CR from
 * scratch with PER=1, PNB=31, OPTLOCK=0, then sets STRT=1. Nihilo refuses and
 * drops the first write, so the page is not erased and STRT faults without PER.
 */
#include <stdint.h>

#define REG32(addr) (*(volatile uint32_t *)(addr))

#define RCC_IOPENR REG32(0x40021034u)
#define GPIOA_MODER REG32(0x50000000u)
#define GPIOA_BSRR  REG32(0x50000018u)

#define FLASH_KEYR REG32(0x40022008u)
#define FLASH_SR   REG32(0x40022010u)
#define FLASH_CR   REG32(0x40022014u)

#define LAST_PAGE_ADDR 0x0800F800u /* page 31 of 64 KiB STM32G031G8 flash */

int main(void) {
    RCC_IOPENR |= (1u << 0); /* GPIOA */
    GPIOA_MODER = (GPIOA_MODER & ~(3u << 10)) | (1u << 10);

    /* Unlock FLASH_CR (RM0444 3.3.6). */
    FLASH_KEYR = 0x45670123u;
    FLASH_KEYR = 0xCDEF89ABu;

    /* Write FLASH_CR from scratch with PER=1, PNB=31, OPTLOCK=0 (as embassy-stm32 does). */
    FLASH_CR = (31u << 3) | (1u << 1);
    FLASH_CR |= (1u << 16); /* STRT */
    while (FLASH_SR & (1u << 16)) {
    }
    FLASH_CR |= (1u << 31); /* LOCK */

    if (REG32(LAST_PAGE_ADDR) == 0xFFFFFFFFu)
        GPIOA_BSRR = (1u << 5);

    for (;;) {
    }
}
