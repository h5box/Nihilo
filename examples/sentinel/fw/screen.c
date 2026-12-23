#include "screen.h"

#include "board.h"
#include "oled.h"
#include "text.h"

static bool present;

static void print(uint8_t x, uint8_t page, uint8_t scale, const char *text) {
    if (present)
        present = oled_text(BOARD_BUS, BOARD_OLED_ADDRESS, x, page, scale, text) == HAL_OK;
}

void screen_start(void) {
    present = oled_init(BOARD_BUS, BOARD_OLED_ADDRESS) == HAL_OK;
    print(0, 0, 1, BOARD_NAME " " BOARD_VERSION);
}

/* Right-aligned in 5 characters, so that old digits are always overwritten. */
static const char *number(char *buffer, int32_t hundredths) {
    char digits[12];
    int n = (int)(text_fixed(digits, hundredths, 1) - digits), pad = n < 5 ? 5 - n : 0;
    char *p = buffer;
    for (int i = 0; i < pad; i++)
        *p++ = ' ';
    text_copy(p, digits);
    return buffer;
}

void screen_show(int16_t centi_celsius, uint16_t centi_percent, bool alarm) {
    char b[12];
    if (!present) /* plugged in later, or upset by a spark */
        screen_start();
    print(0, 2, 2, number(b, centi_celsius));
    print(88, 2, 2, "C");
    print(0, 5, 2, number(b, centi_percent));
    print(88, 5, 2, "%");
    print(104, 0, 1, alarm ? "HOT" : "   ");
}

void screen_error(void) {
    print(0, 2, 2, " --.-");
    print(0, 5, 2, " --.-");
}
