/* Repro 08-8: enabling DBG_SLEEP in DBGMCU_CR (0xE0042004), as Zephyr's
 * soc_early_init_hook() and Embassy's embassy_stm32::init() both do on boot.
 * RM0440 Rev 9 Section 47.15 (Table 447, pp. 2117-2121): DBGMCU_CR at
 * 0xE0042004 and DBGMCU_APB*FZR at 0xE0042008..0xE0042010 are R/W registers
 * (already modelled on STM32F405 in registry/mcu/stm32f4/soc/power.c). */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define DBGMCU_CR (*(volatile uint32_t *)0xE0042004u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    DBGMCU_CR |= 1u; /* DBG_SLEEP */
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
