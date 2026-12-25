/* Repro 08-21: Exact ESP-IDF (adc_oneshot_hal.c:62-63, adc_ll.h:51-55) and
 * esp-hal (src/analog/adc/dig_ctrl.rs:108-140) SAR ADC1 clock configuration:
 *   APB_SARADC_CLKM_CONF_REG: CLK_SEL=2 (APB), CLK_EN=1, DIV_NUM=15, DIV_B=1, DIV_A=0
 *   APB_SARADC_CTRL_REG:      SAR_CLK_DIV=1
 * Nihilo esp32c3/soc/adc.c:123 refuses DIV_B=1 even when DIV_A=0, and line 125
 * faults SAR_CLK_DIV=1. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define SARADC_CTRL      (*(volatile uint32_t *)0x60040000u)
#define SARADC_CLKM_CONF (*(volatile uint32_t *)0x60040054u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    /* First call initializes SAR ADC1 and loads eFuse initial code cleanly. */
    (void)hal_adc_mv(BOARD_SENS);

    /* Apply exact ESP-IDF & esp-hal defaults: DIV_NUM=15, DIV_B=1, DIV_A=0, SAR_CLK_DIV=1. */
    SARADC_CLKM_CONF = (2u << 21) | (1u << 20) | (0u << 14) | (1u << 8) | 15u;
    SARADC_CTRL = (SARADC_CTRL & ~(0xFFu << 7)) | (1u << 7);

    int mv = hal_adc_mv(BOARD_SENS);
    if (mv > 1400 && mv < 1900)
        hal_uart_puts(BOARD_HOST, "ADC_OK\r\n");

    for (;;)
        hal_idle();
}
