/* Repro 08-6: writing DAC_STMODR with TIM2_TRGO (TSEL=4) while WAVE1=00
 * (sawtooth disabled), exactly as ST's HAL_DAC_ConfigChannel() does for every
 * hardware-triggered DAC channel. RM0440 22.7.23 (p. 760): DAC_STMODR only
 * applies when sawtooth wave generation (WAVE=11) is enabled. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_AHB2ENR (*(volatile uint32_t *)0x4002104Cu)
#define DAC1_CR (*(volatile uint32_t *)0x50000800u)
#define DAC1_STMODR (*(volatile uint32_t *)0x50000860u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_AHB2ENR |= 1u << 16;
    DAC1_CR = (4u << 2) | (1u << 1); /* TEN1=1, TSEL1=4 (TIM2_TRGO), WAVE1=00 */
    DAC1_STMODR = 4u;                /* STRSTTRIGSEL1=4 written by HAL_DAC_ConfigChannel */
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
