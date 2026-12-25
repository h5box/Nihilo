#include "screen.h"

#include "board.h"
#include "oled.h"

static bool present;

/* Whatever comes is shown at once. A display that was upset by a spark gets a new start. */
static void print(uint8_t x, uint8_t page, uint8_t scale, const char *text) {
    if (!present)
        present = oled_init(BOARD_BUS, BOARD_OLED_ADDRESS) == HAL_OK;
    if (present)
        present = oled_text(BOARD_BUS, BOARD_OLED_ADDRESS, x, page, scale, text) == HAL_OK;
}

/* `value` with its last digit behind a point if there is to be one, and blanks before it up to `width`, so
 * that nothing stays of a longer number that stood there. */
static void number(char *to, int width, int32_t value, bool point) {
    uint32_t v = value < 0 ? (uint32_t)-value : (uint32_t)value;
    int at = width, digits = 0;
    to[at] = 0;
    do {
        if (point && digits == 1)
            to[--at] = '.';
        to[--at] = (char)('0' + v % 10);
        v /= 10;
        digits++;
    } while (at > 1 && (v || (point && digits < 2)));
    if (value < 0)
        to[--at] = '-';
    while (at > 0)
        to[--at] = ' ';
}

static int32_t rounded(int32_t value, int32_t by) {
    return (value + (value < 0 ? -by / 2 : by / 2)) / by;
}

void screen_climate(int16_t centi_celsius, uint16_t centi_percent) {
    char text[8];
    number(text, 5, rounded(centi_celsius, 10), true);
    print(0, 0, 3, text);
    number(text, 3, rounded(centi_percent, 100), false);
    text[3] = ' ';
    text[4] = '%';
    text[5] = 0;
    print(0, 4, 2, text);
}

void screen_no_sensor(void) {
    print(0, 0, 3, " --.-");
    print(0, 4, 2, " -- %");
}

void screen_cell(uint32_t mv, bool low, bool charges) {
    char text[8];
    number(text, 3, rounded((int32_t)mv, 100), true);
    print(0, 7, 1, text);
    print(24, 7, 1, " V");
    print(56, 7, 1, charges ? "WARM: USB" : low ? "LOW      " : "         ");
}
