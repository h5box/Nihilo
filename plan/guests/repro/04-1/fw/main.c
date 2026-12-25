/* Minimal repro 04-1: RDATA + 3 bytes in a single 1 MHz SPI transfer (~0.5 us gap)
 * violates TI ADS1256 SBAS288K Table 1 t6 >= 50 * t_CLKIN (6.51 us at 7.68 MHz),
 * yet passes silently on the hardware spi port and returns the exact ADC reading. */
#include "board.h"
#include "hal.h"
#include "hal_spi.h"

static void put_hex(uint32_t v) {
    char s[9];
    for (int i = 7; i >= 0; i--) {
        uint8_t n = (v >> (i * 4)) & 0xFu;
        s[7 - i] = (char)(n < 10 ? '0' + n : 'A' + n - 10);
    }
    s[8] = 0;
    hal_uart_puts(BOARD_SER, s);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SER, 115200);
    hal_pin_write(BOARD_ADC_CS, true);
    hal_pin_mode(BOARD_ADC_CS, HAL_OUT);
    hal_pin_mode(BOARD_DRDY, HAL_IN);
    hal_spi_init(BOARD_ADC, 1000000, 1);
    hal_sleep_ms(5);

    uint8_t wcfg[6] = {0x50, 0x03, 0x02, 0x01, 0x06, 0xA1};
    hal_spi_exchange(BOARD_ADC, BOARD_ADC_CS, wcfg, NULL, 6);
    uint8_t cmd = 0xF0; /* SELFCAL */
    hal_spi_exchange(BOARD_ADC, BOARD_ADC_CS, &cmd, NULL, 1);
    while (hal_pin_read(BOARD_DRDY)) {}

    /* Faulty firmware: zero t6 wait after RDATA (0x01) at 1 MHz SCLK. */
    uint8_t tx4[4] = {0x01, 0, 0, 0}, rx4[4] = {0};
    hal_spi_exchange(BOARD_ADC, BOARD_ADC_CS, tx4, rx4, 4);
    hal_uart_puts(BOARD_SER, "no_t6=");
    put_hex(((uint32_t)rx4[1] << 16) | ((uint32_t)rx4[2] << 8) | rx4[3]);
    hal_uart_puts(BOARD_SER, "\r\ndone\r\n");
    for (;;) hal_sleep_ms(10);
}
