#include "board.h"
#include "hal.h"

#include <stdbool.h>

/* More than one of the halves of the ordinary RAM has */
static uint32_t large[20000];
__attribute__((section(".ccm"))) static uint32_t near[16000];

static bool memory_is_good(void) {
    for (uint32_t i = 0; i < 20000; i++)
        large[i] = i * 2654435761u;
    for (uint32_t i = 0; i < 16000; i++)
        near[i] = ~(i * 2654435761u);
    for (uint32_t i = 0; i < 16000; i++)
        if (large[i] != ~near[i])
            return false;
    return large[19999] == 19999 * 2654435761u;
}

int main(void) {
    static const char *const reasons[] = {[HAL_RESET_POWER] = "power",
                                          [HAL_RESET_PIN] = "pin",
                                          [HAL_RESET_WATCHDOG] = "watchdog",
                                          [HAL_RESET_SOFTWARE] = "software"};
    hal_pin_mode(BOARD_BLINK, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_NEAR, 1000000);
    hal_uart_init(BOARD_FAR, 1000000);
    hal_uart_puts(BOARD_SERIAL, "ready after ");
    hal_uart_puts(BOARD_SERIAL, reasons[hal_reset_reason()]);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    hal_uart_puts(BOARD_SERIAL, memory_is_good() ? "memory good\r\n" : "memory bad\r\n");
    bool key = false;
    for (uint32_t next = hal_millis() + 5;;) {
        /* What comes in goes round through both other ports before it is answered. */
        for (int got; (got = hal_uart_get(BOARD_SERIAL)) >= 0;)
            hal_uart_write(BOARD_NEAR, &(uint8_t){(uint8_t)got}, 1);
        for (int got; (got = hal_uart_get(BOARD_FAR)) >= 0;)
            hal_uart_write(BOARD_FAR, &(uint8_t){(uint8_t)got}, 1);
        static char line[32];
        static uint32_t length;
        for (int got; (got = hal_uart_get(BOARD_NEAR)) >= 0;) {
            if (got != '\r') {
                if (length < sizeof line - 1)
                    line[length++] = (char)got;
                continue;
            }
            line[length] = 0;
            length = 0;
            hal_uart_puts(BOARD_SERIAL, "heard ");
            hal_uart_puts(BOARD_SERIAL, line);
            hal_uart_puts(BOARD_SERIAL, "\r\n");
        }
        if (hal_pin_read(BOARD_KEY) != key) {
            key = !key;
            hal_uart_puts(BOARD_SERIAL, key ? "key 1\r\n" : "key 0\r\n");
        }
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 5;
            hal_pin_write(BOARD_BLINK, !hal_pin_read(BOARD_BLINK));
        }
        hal_idle();
    }
}
