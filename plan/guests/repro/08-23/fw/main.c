/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-23: ESP-IDF (efuse_hal_chip_revision / efuse_ll_get_mac) and Rust
 * esp-hal (efuse::Efuse::major_chip_version / minor_chip_version / mac_address)
 * read EFUSE_RD_MAC_SPI_SYS_0..5_REG (0x60008844..0x60008858, TRM v1.4 4.5)
 * during every boot. Nihilo adc.c:62-65 only maps 0x5C..0x78. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define EFUSE_RD_MAC_SPI_SYS(n) (*(volatile uint32_t *)(0x60008844u + 4u * (n)))

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    uint32_t acc = 0;
    for (uint32_t i = 0; i < 6; i++)
        acc ^= EFUSE_RD_MAC_SPI_SYS(i);
    (void)acc;

    hal_uart_puts(BOARD_HOST, "EFUSE_OK\r\n");
    for (;;)
        hal_idle();
}
