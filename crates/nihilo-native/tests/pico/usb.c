/* The serial port that the SDK makes of USB, with TinyUSB: says hello, counts and sends back what it hears. */
#include <pico/stdio_usb.h>
#include <pico/stdlib.h>
#include <pico/unique_id.h>
#include <stdio.h>

int main(void) {
    stdio_init_all();
    char number[2 * PICO_UNIQUE_BOARD_ID_SIZE_BYTES + 1];
    pico_get_unique_board_id_string(number, sizeof number);
    bool greeted = false;
    for (;;) {
        if (!greeted && stdio_usb_connected()) {
            printf("hello from %s\n", number);
            greeted = true;
        }
        int c = getchar_timeout_us(1000);
        if (c == '#') {
            for (int i = 0; i < 1000; i++)
                printf("%03d ", i);
            printf("end\n");
        } else if (c >= 0) {
            putchar(c);
        }
    }
}
