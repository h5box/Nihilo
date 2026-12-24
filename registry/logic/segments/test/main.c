#include "board.h"
#include "ht16k33_drv.h"
#include "tm1637_drv.h"

static void number(int n) {
    char text[3] = {(char)('0' + n / 10), (char)('0' + n % 10), 0};
    hal_uart_puts(BOARD_SERIAL, n < 10 ? text + 1 : text);
}

int main(void) {
    static const uint8_t left[2] = {1, 2};
    const tm1637 t = {BOARD_CLK, BOARD_DIO};
    int key = TM1637_NO_KEY, e;
    uint32_t keys = 0;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);
    e = tm1637_start(&t);
    if (!e)
        e = tm1637_show(&t, 0, left, 2);
    if (!e)
        e = tm1637_brightness(&t, 4);
    if (!e)
        e = ht16k33_start(BOARD_BUS, BOARD_H_ADDRESS, true);
    if (!e)
        e = ht16k33_show(BOARD_BUS, BOARD_H_ADDRESS, 0, left, 2);
    if (!e)
        e = ht16k33_brightness(BOARD_BUS, BOARD_H_ADDRESS, 7);
    if (!e)
        e = tm1637_key(&t, &key);
    hal_uart_puts(BOARD_SERIAL, e || key != TM1637_NO_KEY ? "wrong\r\n" : "ready\r\n");
    while (hal_pin_read(BOARD_CALL))
        hal_sleep_ms(1);
    e = tm1637_key(&t, &key);
    if (!e)
        e = ht16k33_keys(BOARD_BUS, BOARD_H_ADDRESS, &keys);
    hal_uart_puts(BOARD_SERIAL, e ? "wrong" : "key ");
    number(key == TM1637_NO_KEY ? 99 : key);
    hal_uart_puts(BOARD_SERIAL, " ");
    for (int i = 0; i < 24; i++)
        if (keys >> i & 1)
            number(i);
    hal_uart_puts(BOARD_SERIAL, hal_pin_read(BOARD_CALL) ? "\r\n" : " still called\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
