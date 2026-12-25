/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-25: ESP-IDF (regi2c_ctrl.c) and Rust esp-hal (soc/esp32c3/regi2c.rs,
 * analog/adc/dig_ctrl.rs) program SAR ADC1 calibration (REGI2C_SAR_I2C = 0x69),
 * BBPLL (0x66), and regulators (0x6d) through mask ROM rom_i2c_writeReg /
 * rom_i2c_readReg / *_Mask (0x40001954..0x40001960, esp32c3.rom.ld:988-991).
 * Nihilo (both 5a1eb56c and claude/nihilo-esp32 53e9c304) misclassifies these
 * as "a function for the radio, which is not modelled", even though adc.c:10-58
 * already models the internal analog I2C bus (0x6000E000) they drive. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RTC_ANA_CONF (*(volatile uint32_t *)0x60008034u)

typedef uint8_t (*rom_i2c_read_fn)(uint8_t block, uint8_t host_id, uint8_t reg);
typedef void (*rom_i2c_write_fn)(uint8_t block, uint8_t host_id, uint8_t reg, uint8_t data);

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    RTC_ANA_CONF |= (1u << 22); /* SAR_I2C_PU (esp-hal regi2c.rs:155) */

    rom_i2c_write_fn i2c_wr = (rom_i2c_write_fn)0x4000195Cu;
    rom_i2c_read_fn i2c_rd = (rom_i2c_read_fn)0x40001954u;

    i2c_wr(0x69u, 0u, 2u, 0x04u); /* REGI2C_SAR_I2C (0x69, host_id=0), reg 2 (ADC_SAR1_DREF) */
    uint8_t v = i2c_rd(0x69u, 0u, 2u);
    (void)v;

    hal_uart_puts(BOARD_HOST, "ROM_I2C_OK\r\n");
    for (;;)
        hal_idle();
}
