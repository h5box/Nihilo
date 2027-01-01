/* A clock on four pages: letters in three sizes, and what the glass does not have is not seen. */
#include "board.h"
#include "oled_32.h"

enum { AT = 0x3c };

int main(void) {
    hal_i2c_init(BOARD_BUS, 400000);
    for (;;) {
        if (oled_32_init(BOARD_BUS, AT) != HAL_OK) {
            hal_sleep_ms(100);
            continue;
        }
        oled_text(BOARD_BUS, AT, 0, 0, 2, "385" OLED_DEGREE "C");
        oled_text(BOARD_BUS, AT, 0, 3, 1, "tip 42 W");
        oled_text(BOARD_BUS, AT, 0, 5, 1, "below");
        hal_sleep_ms(400);
        oled_fill(BOARD_BUS, AT, 0, 0, OLED_WIDTH, OLED_32_PAGES, 0);
        oled_text(BOARD_BUS, AT, 0, 0, 4, "off");
        hal_sleep_ms(400);
    }
}
