/* Says what somebody does with the knob, the button and the switch. */
#include "board.h"
#include "button.h"
#include "encoder_drv.h"
#include "hal.h"

int main(void) {
    static encoder_state knob;
    static button_state push, key;
    hal_uart_init(BOARD_SERIAL, 115200);
    encoder_init(&knob, BOARD_TURN_A, BOARD_TURN_B);
    button_init(&push, BOARD_PUSH, HAL_IN_PULLUP);
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_MODE, HAL_IN_PULLUP);
    bool mode = hal_pin_read(BOARD_MODE), seen = mode;
    uint32_t since = 0;
    hal_uart_puts(BOARD_SERIAL, "ready\n");
    for (;;) {
        int turned = encoder_turned(&knob);
        if (turned)
            hal_uart_puts(BOARD_SERIAL, turned > 0 ? "right\n" : "left\n");
        if (button_pressed(&push))
            hal_uart_puts(BOARD_SERIAL, "push\n");
        if (button_pressed(&key))
            hal_uart_puts(BOARD_SERIAL, "key\n");
        bool now = hal_pin_read(BOARD_MODE);
        if (now != seen) {
            seen = now;
            since = hal_millis();
        }
        if (seen != mode && hal_millis() - since > 20) {
            mode = seen;
            hal_uart_puts(BOARD_SERIAL, mode ? "mode 1\n" : "mode 0\n");
        }
    }
}
