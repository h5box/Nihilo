/* A ring of 24 and one of 8 behind it: a ramp of colours, and what is left of it when it is sent again shorter. */
#include "board.h"
#include "ws2812.h"

enum { LAMPS = 32 };

int main(void) {
    static ws2812_color colors[LAMPS];
    hal_init();
    for (int i = 0; i < LAMPS; i++)
        colors[i] = (ws2812_color){(uint8_t)(i * 8), 0, 0};
    colors[24] = (ws2812_color){0, 200, 0};
    ws2812_show(BOARD_STRIP, colors, LAMPS, 255);
    hal_sleep_ms(20);
    for (int i = 0; i < LAMPS; i++)
        colors[i] = (ws2812_color){255, 255, 255};
    ws2812_show(BOARD_STRIP, colors, LAMPS, 255);
    hal_sleep_ms(20);
    for (int i = 0; i < LAMPS; i++)
        colors[i] = (ws2812_color){0, 0, 0};
    ws2812_show(BOARD_STRIP, colors, 24, 255);
    for (;;)
        hal_sleep_ms(1000);
}
