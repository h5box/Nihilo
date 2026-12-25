/* Repro 08-5: reading TIM6 offset 0x20 (CCER), as ST HAL's __HAL_TIM_DISABLE()
 * macro does in HAL_TIM_Base_Stop / HAL_TIM_Base_DeInit (stm32g4xx_hal_tim.h,
 * stm32f4xx_hal_tim.h). RM0440 31.4.9 / RM0090 20.4.9: reserved offset reads 0. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RCC_APB1ENR1 (*(volatile uint32_t *)0x40021058u)
#define TIM6_CR1 (*(volatile uint32_t *)0x40001000u)
#define TIM6_CCER (*(volatile uint32_t *)0x40001020u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    RCC_APB1ENR1 |= 1u << 4;
    TIM6_CR1 = 1u;
    if ((TIM6_CCER & 0x00155555u) == 0u)
        TIM6_CR1 &= ~1u;
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
