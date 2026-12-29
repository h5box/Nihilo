/* Two lamps of the old kind: orange and blue at half the brightness, then green on the first alone. */
#include "board.h"
#include "ws2812.h"

int main(void) {
    static const ws2812_color two[] = {{255, 128, 0}, {0, 0, 255}}, green = {0, 255, 0};
    hal_init();
    ws2812_show(BOARD_STRIP, two, 2, 128);
    hal_sleep_ms(20);
    ws2812_show(BOARD_STRIP, &green, 1, 255);
    for (;;)
        hal_sleep_ms(1000);
}
