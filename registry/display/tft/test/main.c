#include "board.h"
#include "hal.h"
#include "tft.h"

int main(void) {
    tft large = {.bus = BOARD_BUS, .cs = BOARD_BUS_CS, .rs = BOARD_RS, .reset = BOARD_LARGE_RESET, .glass = &TFT_114};
    tft small = {.bus = BOARD_BUS, .cs = BOARD_SMALL_CS, .rs = BOARD_RS, .reset = BOARD_SMALL_RESET};
    small.glass = &TFT_096;
    small.turned = 1;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    /* Neither may listen while the other is spoken to. */
    hal_pin_write(BOARD_BUS_CS, true);
    hal_pin_mode(BOARD_BUS_CS, HAL_OUT);
    hal_pin_write(BOARD_SMALL_CS, true);
    hal_pin_mode(BOARD_SMALL_CS, HAL_OUT);
    if (tft_init(&large) != HAL_OK || tft_init(&small) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
    tft_text(&large, 4, 20, 2, TFT_WHITE, TFT_BLACK, "21.5" TFT_DEGREE "C");
    tft_text(&small, 4, 20, 3, TFT_WHITE, TFT_BLACK, "ready");
    hal_uart_puts(BOARD_SERIAL, "text\n");
    hal_pwm_set(BOARD_LIGHT, 1000, 1000);
    hal_sleep_ms(400);
    tft_fill(&large, 0, 0, large.width, large.height, TFT_RED);
    tft_fill(&small, 0, 0, small.width, small.height, TFT_GREEN);
    hal_uart_puts(BOARD_SERIAL, "colours\n");
    hal_sleep_ms(300);
    tft_power(&large, false);
    tft_power(&small, false);
    hal_uart_puts(BOARD_SERIAL, "asleep\n");
    hal_sleep_ms(400);
    tft_power(&large, true);
    tft_power(&small, true);
    tft_fill(&large, 0, 0, large.width, large.height, TFT_BLUE);
    /* Numbers that run, as on a device at work. */
    for (int n = 0;; n = (n + 1) % 10) {
        const char digit[] = {(char)('0' + n), 0};
        tft_text(&small, 0, 0, 10, TFT_BLACK, TFT_WHITE, digit);
        hal_uart_puts(BOARD_SERIAL, digit);
        hal_sleep_ms(100);
    }
}
