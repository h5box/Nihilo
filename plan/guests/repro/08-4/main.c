/* Repro 08-4: configuring PA2 as alternate function 7 (USART2_TX) by writing
 * GPIOA_MODER before GPIOA_AFRL, as libopencm3 gpio_mode_setup + gpio_set_af
 * does. RM0090 8.4.1 / 8.4.9: independent registers; STM32G4/G0 already allow
 * a 100 us grace window in registry/mcu/stm32/soc/pins.c. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_AHB1ENR (*(volatile uint32_t *)0x40023830u)
#define GPIOA_MODER (*(volatile uint32_t *)0x40020000u)
#define GPIOA_AFRL (*(volatile uint32_t *)0x40020020u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_AHB1ENR |= 1u;
    GPIOA_MODER = (GPIOA_MODER & ~(3u << 4)) | (2u << 4);
    GPIOA_AFRL = (GPIOA_AFRL & ~(15u << 8)) | (7u << 8);
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
