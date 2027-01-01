/* Letters in three sizes, and a word below the glass that nobody may see. */
#include "board.h"
#include "oled32.h"

enum { AT = 0x3c };

int main(void) {
    hal_i2c_init(BOARD_BUS, 400000);
    for (;;) {
        if (oled32_init(BOARD_BUS, AT) != HAL_OK) {
            hal_sleep_ms(100);
            continue;
        }
        oled_text(BOARD_BUS, AT, 0, 0, 3, "320" OLED_DEGREE);
        oled_text(BOARD_BUS, AT, 0, 3, 1, "ready 65 W");
        oled_text(BOARD_BUS, AT, 0, 4, 2, "hidden");
        hal_sleep_ms(500);
        oled_fill(BOARD_BUS, AT, 0, 0, OLED_WIDTH, OLED32_PAGES, 0);
        oled_text(BOARD_BUS, AT, 0, 0, 4, "150");
        hal_sleep_ms(500);
    }
}
