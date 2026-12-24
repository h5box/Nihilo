/* How long the ROM takes before the program begins, whether it waits until its greeting has left UART0, and which RAM
 * a reset leaves as it was. Nothing is written but free RAM and the registers that every program uses; no pin is
 * driven but those of the USB port. The key '!' lets the watchdog bite after a second, '*' is a reset by software. */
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

extern uint32_t _ebss[];
#define TOP 0x3fce0000u
enum { BLOCK = 1024 };

/* One bit for each block of RAM that is not as fill() has left it before the reset. */
static uint32_t changed[384 / 32 + 1], first;

__attribute__((always_inline)) static inline uint32_t mark(uint32_t at) {
    return at * 2654435761u ^ 0x5aa55aa5;
}

static void compare(void) {
    first = ((uint32_t)_ebss + BLOCK - 1) & ~(BLOCK - 1u);
    for (uint32_t at = first; at < TOP; at += 4)
        if (*(volatile uint32_t *)at != mark(at)) {
            uint32_t block = (at - first) / BLOCK;
            changed[block / 32] |= 1u << block % 32;
        }
}

/* All but what this program has on its stack */
static void fill(void) {
    uint32_t here;
    __asm__ volatile("mv %0, sp" : "=r"(here));
    for (uint32_t at = first; at < here - 256; at += 4)
        *(volatile uint32_t *)at = mark(at);
}

static void say_changed(void) {
    uint32_t blocks = (TOP - first) / BLOCK;
    say("ram_looked_at_from ", first);
    for (uint32_t b = 0; b < blocks; b++) {
        bool is = changed[b / 32] >> b % 32 & 1, was = b && changed[(b - 1) / 32] >> (b - 1) % 32 & 1;
        if (is != was)
            say(is ? "ram_changed_from " : "ram_kept_from ", first + b * BLOCK);
    }
}

int main(void) {
    /* Bytes of the greeting that still wait in the FIFO of UART0, and the state of its transmitter: 0 is idle */
    uint32_t waiting = UART_STATUS(0) >> 16 & 0x3ff, state = REG(0x6000006c) >> 4 & 15;
    /* The system timer counts 16 MHz from the reset on, unless the ROM sets it back. */
    SYSTIMER_UNIT0_OP = BIT(30);
    while (!(SYSTIMER_UNIT0_OP & BIT(29))) {
    }
    uint32_t ticks = SYSTIMER_UNIT0_LOW;
    compare();
    fill();
    hal_usb_init(BOARD_HOST);
    while (!hal_usb_connected(BOARD_HOST)) {
    }
    hal_sleep_ms(300); /* until somebody has opened the port again */
    for (;;) {
        say("reset ", hal_reset_reason());
        say("systimer_at_main_16mhz ", ticks);
        say("uart0_bytes_waiting ", waiting);
        say("uart0_transmitter_state ", state);
        say_changed();
        hal_usb_puts(BOARD_HOST, "done\r\n");
        for (uint32_t since = hal_millis(); hal_millis() - since < 1000;) {
            int key = hal_usb_get(BOARD_HOST);
            if (key == '*')
                RTC_OPTIONS0 = RTC_OPTIONS0 | SW_SYS_RST;
            if (key == '!') {
                hal_watchdog_start(1000);
                for (;;) {
                }
            }
        }
    }
}
