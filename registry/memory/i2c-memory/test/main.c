#include "board.h"
#include "hal.h"
#include "i2c_memory_drv.h"

#define CHIP I2C_MEMORY_M24C64
#define COUNT_AT 8191 /* the last byte: empty memories have 0xff there */
#define TEXT_AT 20

static uint8_t sample(int i) {
    return (uint8_t)(i * 7 + 3);
}

static const char *text(void) {
    uint8_t sent[70], got[70];
    for (int i = 0; i < 70; i++)
        sent[i] = sample(i);
    if (i2c_memory_write(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, TEXT_AT, sent, sizeof sent))
        return " text no write";
    if (i2c_memory_read(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, TEXT_AT, got, sizeof got))
        return " text no read";
    for (int i = 0; i < 70; i++)
        if (got[i] != sample(i))
            return " text wrong";
    return " text ok";
}

/* With WC high nothing is taken, and the driver says so. */
static const char *locked(void) {
    uint8_t byte = 0;
    hal_pin_write(BOARD_LOCK, true);
    int e = i2c_memory_write(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, TEXT_AT, &byte, 1);
    hal_pin_write(BOARD_LOCK, false);
    if (e != HAL_ENACK || i2c_memory_read(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, TEXT_AT, &byte, 1))
        return " locked no";
    return byte == sample(0) ? " locked ok" : " locked wrong";
}

static char start(void) {
    uint8_t count;
    if (i2c_memory_read(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, COUNT_AT, &count, 1))
        return '?';
    count = count == 0xff ? 1 : (uint8_t)(count + 1);
    if (i2c_memory_write(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, COUNT_AT, &count, 1))
        return '?';
    return (char)('0' + count % 10);
}

/* What lies in the memory before the firmware has written anything. */
static void tell_contents(void) {
    char word[6] = "";
    if (!i2c_memory_read(BOARD_BUS, BOARD_STORE_ADDRESS, CHIP, 0, (uint8_t *)word, 5) && (uint8_t)word[0] != 0xff) {
        hal_uart_puts(BOARD_SERIAL, "it holds ");
        hal_uart_puts(BOARD_SERIAL, word);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}

int main(void) {
    char digit[2] = "";
    hal_init();
    hal_pin_write(BOARD_LOCK, false);
    hal_pin_mode(BOARD_LOCK, HAL_OUT);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);
    tell_contents();
    digit[0] = start();
    hal_uart_puts(BOARD_SERIAL, "start ");
    hal_uart_puts(BOARD_SERIAL, digit);
    hal_uart_puts(BOARD_SERIAL, text());
    hal_uart_puts(BOARD_SERIAL, locked());
    hal_uart_puts(BOARD_SERIAL, "\n");
    for (;;)
        hal_sleep_ms(100);
}
