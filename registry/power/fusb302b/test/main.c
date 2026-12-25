/* A device that wants 12 V and 1.5 A, and after two seconds up to 20 V. With SOURCE high it is the other end of the
 * cable instead: it looks for a device and gives the chip in the cable its supply. */
#include "board.h"
#include "fusb302b_drv.h"
#include "hal.h"

static void number(int32_t value) {
    char text[12], *p = text + sizeof text;
    *--p = 0;
    do
        *--p = (char)('0' + value % 10);
    while (value /= 10);
    hal_uart_puts(BOARD_SERIAL, p);
}

static void offer(const char *what, fusb302b_offer o) {
    hal_uart_puts(BOARD_SERIAL, what);
    number(o.millivolts);
    hal_uart_puts(BOARD_SERIAL, " mV ");
    number(o.milliamps);
    hal_uart_puts(BOARD_SERIAL, " mA\n");
}

static int set(uint8_t reg, uint8_t value) {
    const uint8_t bytes[] = {reg, value};
    return hal_i2c_write(BOARD_BUS, BOARD_U_ADDRESS, bytes, sizeof bytes);
}

static uint8_t get(uint8_t reg) {
    uint8_t value = 0xff;
    hal_i2c_write_read(BOARD_BUS, BOARD_U_ADDRESS, &reg, 1, &value, 1);
    return value;
}

static void source(void) {
    set(0x0b, 0x07);
    set(0x06, 0x04);
    /* 100 mA for VCONN, and both ends in turn. */
    set(0x0d, 0x08);
    set(0x08, 0x03);
    while (!(get(0x3e) & 0x40))
        hal_sleep_ms(1);
    hal_uart_puts(BOARD_SERIAL, "device on CC");
    number(get(0x3d) >> 3 & 7);
    hal_uart_puts(BOARD_SERIAL, "\n");
    set(0x08, 0x02);
    /* It is on CC2: a pull-up and the comparators there, VCONN on CC1. */
    set(0x02, 0x98);
    while (!(get(0x3e) & 0x80))
        hal_sleep_ms(1);
    hal_uart_puts(BOARD_SERIAL, get(0x41) & 1 ? "too much out of VCONN\n" : "?\n");
}

int main(void) {
    static fusb302b port;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_pin_mode(BOARD_SOURCE, HAL_IN);
    hal_sleep_ms(20);
    if (hal_pin_read(BOARD_SOURCE)) {
        source();
        for (;;)
            hal_sleep_ms(1000);
    }
    int e = fusb302b_open(&port, BOARD_BUS, BOARD_U_ADDRESS);
    if (!e)
        e = fusb302b_want(&port, 12000, 1500);
    hal_uart_puts(BOARD_SERIAL, e ? "ERR open\n" : "ready\n");
    uint32_t start = hal_millis();
    bool more = false;
    while (e >= 0) {
        e = fusb302b_run(&port);
        if (e == FUSB302B_ATTACHED) {
            hal_uart_puts(BOARD_SERIAL, "attached ");
            number(port.basic);
            hal_uart_puts(BOARD_SERIAL, " mA\n");
        } else if (e == FUSB302B_AGREED) {
            for (unsigned i = 0; i < port.count && !more; i++)
                offer("offer ", port.offers[i]);
            offer("has ", port.contract);
        } else if (e == FUSB302B_REFUSED) {
            hal_uart_puts(BOARD_SERIAL, "refused\n");
        } else if (e == FUSB302B_RESET) {
            hal_uart_puts(BOARD_SERIAL, "reset\n");
        } else if (e == FUSB302B_DETACHED) {
            hal_uart_puts(BOARD_SERIAL, "detached\n");
        }
        if (!more && hal_millis() - start > 2000) {
            more = true;
            e = fusb302b_want(&port, 20000, 3000);
        }
        hal_sleep_ms(2);
    }
    hal_uart_puts(BOARD_SERIAL, "ERR\n");
    for (;;)
        hal_sleep_ms(1000);
}
