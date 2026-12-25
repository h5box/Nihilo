/* Repro 08-7: clearing PWRSMEN in RCC_APB1SMENR1 in Run mode (exact sequence
 * in ChibiOS stm32_clock_init -> rccEnablePWRInterface(false)). RM0440 7.4.23:
 * sleep-mode clock gating applies only in Sleep/Stop modes, not Run mode. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_APB1ENR1 (*(volatile uint32_t *)0x40021058u)
#define RCC_APB1SMENR1 (*(volatile uint32_t *)0x40021078u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_APB1ENR1 |= 1u << 28;
    RCC_APB1SMENR1 &= ~(1u << 28);
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
