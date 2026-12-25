#include "board.h"
#include "button.h"
#include "hal.h"

/* A machine with several of them gives each its own: `Tip(NUMBER: 7)`. */
#ifndef NUMBER
#define NUMBER 0
#endif

#define TEXT(x) #x
#define SAY(x) TEXT(x)

int main(void) {
    static button_state touch;
    hal_uart_init(BOARD_LINK, 115200);
    button_init(&touch, BOARD_TOUCH, HAL_IN_PULLUP);
    /* It only tells, and moves nothing: a touch counts even if the cable was loose for a moment. */
    button_counts_start(&touch);
    for (;;) {
        if (button_pressed(&touch))
            hal_uart_puts(BOARD_LINK, "tip " SAY(NUMBER) " touched\n");
        hal_sleep_ms(2);
    }
}
