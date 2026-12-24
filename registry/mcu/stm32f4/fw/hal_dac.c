/* hal_dac.c - see hal_dac.h, for the two converters of the STM32F4 (RM chapter 14). */
#include "hal_dac.h"
#include "stm32.h"

#define DAC_CR 0x40007400u
#define DAC_DHR12R(k) (DAC_CR + 0x08 + 0x0c * (k))
#define AWAKE_US 10 /* DS table 74, tWAKEUP at the most */

void hal_dac_write(hal_dac out, uint16_t value) {
    uint32_t k = out.channel - 1u;
    uint32_t mask = irqs_off(); /* the other channel has the same registers */
    io_set(RCC_APB1ENR, BIT(29));
    io_get(RCC_APB1ENR); /* RM 7.2.13: two cycles until the clock is there */
    io_put(DAC_DHR12R(k), (value * 4095u + 32767) / 65535);
    bool on = io_get(DAC_CR) >> 16 * k & 1;
    if (!on) {
        io_set(GPIO_MODER(out.pin), 3u << 2 * (out.pin & 15)); /* analog */
        io_set(DAC_CR, BIT(16 * k));                           /* with its buffer */
    }
    irqs_back(mask);
    if (!on)
        hal_delay_us(AWAKE_US);
}
