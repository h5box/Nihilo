/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-30: Exact Klipper src/generic/armcm_boot.c:55-68 NVIC reset loop on
 * Cortex-M33 (RP2354A, 52 IRQs) and Cortex-M4 (STM32F405/G431/G474).
 * Per ARMv8-M ARM D1.2.152-D1.2.159 & ARMv7-M ARM B3.4.3, unimplemented slots
 * in NVIC_ICER[0..15]/ICPR[0..15] (v8-M) and byte-accessible NVIC_IPR[0..495]
 * (v8-M) / NVIC_IP[0..239] (v7-M) are architecturally RAZ/WI. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define NVIC_ICER ((volatile uint32_t *)0xE000E180u)
#define NVIC_ICPR ((volatile uint32_t *)0xE000E280u)
#define NVIC_IPR  ((volatile uint8_t *)0xE000E400u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    /* Unimplemented NVIC slots (architecturally RAZ/WI on ARMv8-M): */
    for (unsigned i = 2; i < 16; i++) {
        NVIC_ICER[i] = 0xFFFFFFFFu;
        NVIC_ICPR[i] = 0xFFFFFFFFu;
    }
    for (unsigned i = 52; i < 496; i++)
        NVIC_IPR[i] = 0;

    hal_uart_puts(BOARD_HOST, "NVIC_OK\r\n");
    for (;;)
        hal_idle();
}
