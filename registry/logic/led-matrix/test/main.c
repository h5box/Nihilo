#include "board.h"
#include "max7219_drv.h"

int main(void) {
    const max7219 display = {BOARD_DIN, BOARD_CLK, BOARD_LOAD};
    hal_init();
    max7219_start(&display, 2, 0x02);
    max7219_digit(&display, 0, 0xc0);
    max7219_digit(&display, 1, 5 | MAX7219_POINT);
    max7219_brightness(&display, 7);
    max7219_on(&display, true);
    for (;;)
        hal_sleep_ms(1000);
}
