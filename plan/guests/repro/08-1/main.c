/* Repro 08-1: setting RCC_CTLR.CSSON while HSEON=0 (as ch32fun SystemInit does
 * in HSI+PLL mode). CH32V003 RM 3.4.1: CSS only activates when HSE is ready. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_CTLR (*(volatile uint32_t *)0x40021000u)
#define RCC_CSSON (1u << 19)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_CTLR |= RCC_CSSON;
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
