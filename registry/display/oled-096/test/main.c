/* A scale with nothing on it: letters in all four sizes, a weight that changes, the dark, and all over again. The
 * display is set up each time, as it may have lost its supply for a moment. */
#include "board.h"
#include "oled.h"

enum { AT = 0x3c };

int main(void) {
    /* Lines and boxes are no letters. */
    static const uint8_t BOX[] = {0xff, 0x81, 0x81, 0xbd, 0xbd, 0x81, 0x81, 0xff};
    hal_i2c_init(BOARD_BUS, 400000);
    for (;;) {
        if (oled_init(BOARD_BUS, AT) != HAL_OK) {
            hal_sleep_ms(100);
            continue;
        }
        oled_text(BOARD_BUS, AT, 0, 0, 1, "net  21.5" OLED_DEGREE "C {ok}");
        oled_text(BOARD_BUS, AT, 4, 1, 3, "500 g");
        oled_text(BOARD_BUS, AT, 0, 4, 4, "M@~8");
        hal_sleep_ms(300);
        oled_text(BOARD_BUS, AT, 4, 1, 3, "502 g");
        hal_sleep_ms(300);
        oled_power(BOARD_BUS, AT, false);
        hal_sleep_ms(200);
        oled_fill(BOARD_BUS, AT, 0, 0, OLED_WIDTH, OLED_PAGES, 0);
        oled_draw(BOARD_BUS, AT, 100, 0, 8, 1, BOX);
        oled_text(BOARD_BUS, AT, 17, 5, 2, "Jar 7/2");
        oled_power(BOARD_BUS, AT, true);
        hal_sleep_ms(600);
    }
}
