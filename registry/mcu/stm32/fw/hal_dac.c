/* hal_dac.c - see hal_dac.h, for DAC1 and DAC2 of the STM32G4 (RM chapter 22). */
#include "hal_mcu.h"
#ifdef HAL_HAS_DAC
#include "hal_dac.h"
#include "stm32.h"

#define DAC_CR(dac) ((dac) + 0x00)
#define DHR12R(dac, k) ((dac) + 0x08 + 0x0c * (k))
#define DAC_SR(dac) ((dac) + 0x34)
#define DAC_MCR(dac) ((dac) + 0x3c)
#define HFSEL_160 (2u << 14) /* RM table 191 */
#define READY_US 100         /* DS table 68: 7.5 at the most */

void hal_dac_write(hal_dac out, uint16_t value) {
    static const uint32_t bases[] = {[HAL_DAC1] = 0x50000800, [HAL_DAC2] = 0x50000c00};
    uint32_t dac = bases[out.unit], k = out.channel - 1u, code = (value * 4095u + 32767) / 65535;
    uint32_t mask = irqs_off(); /* the other channel has the same registers */
    io_set(RCC_AHB2ENR, BIT(16 + out.unit));
    io_get(RCC_AHB2ENR);
    bool on = io_get(DAC_CR(dac)) >> 16 * k & 1;
    if (!on) {
        io_set(GPIO_MODER(out.pin), 3u << 2 * (out.pin & 15)); /* analog */
        io_put(DAC_MCR(dac), HFSEL_160);                       /* both with their buffers */
        io_put(DHR12R(dac, k), code);
        io_set(DAC_CR(dac), BIT(16 * k));
    }
    irqs_back(mask);
    turns(DAC_SR(dac), BIT(11 + 16 * k), BIT(11 + 16 * k), READY_US);
    if (on)
        io_put(DHR12R(dac, k), code);
}
#endif
