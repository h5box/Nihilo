/* SPDX-License-Identifier: Apache-2.0
 * Minimal repro for 08-14: STM32CubeF4 and Zephyr hal_stm32 USB_DeactivateEndpoint()
 * (stm32f4xx_ll_usb.c:684,700) unconditionally clear a bit in OTG_FS_DEACHMSK
 * (0x5000083C) whenever HAL_PCD_EP_Close() runs.
 */
#include <stdint.h>

#define REG32(addr) (*(volatile uint32_t *)(addr))

#define RCC_AHB1ENR    REG32(0x40023830u)
#define RCC_AHB2ENR    REG32(0x40023834u)
#define GPIOC_MODER    REG32(0x40020800u)
#define GPIOC_BSRR     REG32(0x40020818u)
#define OTG_FS_DEACHMSK REG32(0x5000083Cu)
#define OTG_FS_DAINTMSK REG32(0x5000081Cu)

int main(void) {
    RCC_AHB1ENR |= (1u << 2); /* GPIOC */
    RCC_AHB2ENR |= (1u << 7); /* OTGFSEN */
    (void)RCC_AHB2ENR;

    GPIOC_MODER = (GPIOC_MODER & ~(3u << 14)) | (1u << 14);

    /* Identical to ST HAL USB_DeactivateEndpoint() closing IN EP1: */
    OTG_FS_DEACHMSK &= ~(1u << 1);
    OTG_FS_DAINTMSK &= ~(1u << 1);

    GPIOC_BSRR = (1u << 7);
    for (;;) {
    }
}
