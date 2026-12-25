/* Repro 08-10: enabling the 32.768 kHz LSE oscillator and waiting for LSERDY,
 * as Zephyr's clock_stm32_ll_common.c does on nucleo_g431rb. RM0440 7.2.2 /
 * 7.4.27 (pp. 274, 336): with a 32.768 kHz crystal on PC14/PC15, setting
 * RCC_BDCR.LSEON sets LSERDY within the 2 s startup time (DS table 41). */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_APB1ENR1 (*(volatile uint32_t *)0x40021058u)
#define RCC_BDCR (*(volatile uint32_t *)0x40021090u)
#define PWR_CR1 (*(volatile uint32_t *)0x40007000u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_APB1ENR1 |= 1u << 28; /* PWREN */
    PWR_CR1 |= 1u << 8;       /* DBP */
    RCC_BDCR |= 1u << 0;      /* LSEON */
    while (!(RCC_BDCR & (1u << 1))) {
        /* wait for LSERDY */
    }
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
