/* How long the ROM takes before the program begins, and whether it waits until its greeting has left UART0. Nothing is
 * written but the registers that every program uses; no pin is driven but those of the USB port. The key '!' lets the
 * watchdog bite after a second, for a third kind of start. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_usb.h"

#define SYSTIMER_UNIT0_OP REG(0x60023004)
#define SYSTIMER_UNIT0_LOW REG(0x60023044)

static void say(const char *name, uint32_t value) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, text + at);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

int main(void) {
    /* Bytes of the greeting that still wait in the FIFO of UART0, and the state of its transmitter: 0 is idle */
    uint32_t waiting = UART_STATUS(0) >> 16 & 0x3ff, state = REG(0x6000006c) >> 4 & 15;
    /* The system timer counts 16 MHz from the reset on, unless the ROM sets it back. */
    SYSTIMER_UNIT0_OP = BIT(30);
    while (!(SYSTIMER_UNIT0_OP & BIT(29))) {
    }
    uint32_t ticks = SYSTIMER_UNIT0_LOW;
    hal_usb_init(BOARD_HOST);
    while (!hal_usb_connected(BOARD_HOST)) {
    }
    hal_sleep_ms(300); /* until somebody has opened the port again */
    for (;;) {
        say("reset ", hal_reset_reason());
        say("systimer_at_main_16mhz ", ticks);
        say("uart0_bytes_waiting ", waiting);
        say("uart0_transmitter_state ", state);
        hal_usb_puts(BOARD_HOST, "done\r\n");
        for (uint32_t since = hal_millis(); hal_millis() - since < 1000;)
            if (hal_usb_get(BOARD_HOST) == '!') {
                hal_watchdog_start(1000);
                for (;;) {
                }
            }
    }
}
