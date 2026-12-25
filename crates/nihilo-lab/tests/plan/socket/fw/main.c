/* Greets the computer that opens its port, and lights its lamp when it hears `test`. What it says 1.5 s
   after its start hears only who has the port open by then. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"

int main(void) {
    char line[16];
    size_t length = 0;
    bool greeted = false, over = false;
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_usb_init(BOARD_HOST);
    for (;; hal_idle()) {
        bool open = hal_usb_connected(BOARD_HOST);
        if (open && !greeted)
            greeted = !hal_usb_puts(BOARD_HOST, "socket 1.0\r\n");
        if (!over && hal_millis() >= 1500) {
            over = true;
            hal_usb_puts(BOARD_HOST, "half way\r\n");
        }
        for (int c; (c = hal_usb_get(BOARD_HOST)) >= 0;) {
            if (c != '\n' && c != '\r') {
                if (length < sizeof line - 1)
                    line[length++] = (char)c;
                continue;
            }
            line[length] = 0;
            if (length == 4 && line[0] == 't' && line[1] == 'e' && line[2] == 's' && line[3] == 't') {
                hal_pin_write(BOARD_LAMP, true);
                hal_usb_puts(BOARD_HOST, "TEST ok\r\n");
            }
            length = 0;
        }
    }
}
