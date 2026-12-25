/* Repro 08-12: enabling FDCAN_CCCR.TXP (Transmit Pause, bit 14) during FDCAN
 * initialization, as all 4 official STM32CubeG4 FDCAN examples do
 * (hfdcan1.Init.TransmitPause = ENABLE). RM0440 Rev 9 Section 44.4.7 p. 1933. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_APB1ENR1 (*(volatile uint32_t *)0x40021058u)
#define FDCAN1_CCCR (*(volatile uint32_t *)0x40006418u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_APB1ENR1 |= 1u << 25; /* FDCANEN */
    FDCAN1_CCCR |= 1u << 0;   /* INIT */
    while (!(FDCAN1_CCCR & 1u)) {
    }
    FDCAN1_CCCR |= 1u << 1;   /* CCE */
    FDCAN1_CCCR |= 1u << 14;  /* TXP: Transmit Pause */
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
