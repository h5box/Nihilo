/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-29: embassy-rp USB Device driver (src/usb/device.rs:894-896)
 * writes USB_INT_EP_CTRL = 0xFFFE in Driver::start() while configured in
 * USB Device mode (MAIN_CTRL.HOST_NDEVICE = 0). Per RP2350 DS 12.7.5,
 * INT_EP_CTRL ("Host: Enable interrupt endpoint 1 -> 15") has no effect in
 * Device mode, yet rp2350/soc/usb.c:564,579 refuses it unconditionally. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define REG32(a) (*(volatile uint32_t *)(a))

#define RESETS_RESET      REG32(0x40020000u)
#define RESETS_RESET_DONE REG32(0x40020008u)
#define USB_MAIN_CTRL     REG32(0x50110040u)
#define USB_INT_EP_CTRL   REG32(0x50110054u)
#define USB_MUXING        REG32(0x50110074u)
#define USB_PWR           REG32(0x50110078u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    RESETS_RESET &= ~(1u << 28); /* release USBCTRL reset */
    while (!(RESETS_RESET_DONE & (1u << 28))) {}

    USB_MUXING = (1u << 0) | (1u << 3);     /* TO_PHY | SOFTCON */
    USB_PWR = (1u << 2) | (1u << 3);        /* VBUS_DETECT | OVERRIDE */
    USB_MAIN_CTRL = (1u << 0);              /* CONTROLLER_EN=1, HOST_NDEVICE=0 (Device) */

    /* Exact embassy-rp src/usb/device.rs:894-896 write in Device mode: */
    USB_INT_EP_CTRL = 0xFFFEu;

    hal_uart_puts(BOARD_HOST, "USB_DEV_OK\r\n");
    for (;;)
        hal_idle();
}
