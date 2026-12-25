/* Asks both pairs the same, and says where their answers differ. */
#include "board.h"
#include "hal.h"
#include "hal_spi.h"
#include "spi_hand.h"

static void hex(uint32_t v) {
    char text[4] = " 00";
    text[1] = "0123456789abcdef"[v >> 4 & 15];
    text[2] = "0123456789abcdef"[v & 15];
    hal_uart_puts(BOARD_SERIAL, text);
}
static bool alike = true;

static void ask(bool second, const uint8_t *out, uint8_t *in, int n) {
    uint8_t by_hand[8];
    const spi_hand wires = {.cs = second ? BOARD_CS2 : BOARD_CS,
                            .sck = BOARD_SCK,
                            .mosi = BOARD_MOSI,
                            .miso = BOARD_MISO,
                            .second = !second};
    spi_hand_init(&wires);
    spi_hand_exchange(&wires, out, by_hand, (size_t)n);
    hal_spi_init(BOARD_BUS, 1000000, second ? 0 : 1);
    hal_spi_exchange(BOARD_BUS, second ? BOARD_SECOND : BOARD_BUS_CS, out, in, (size_t)n);
    for (int i = 1; i < n; i++) {
        if (in[i] == by_hand[i])
            continue;
        alike = false;
        hal_uart_puts(BOARD_SERIAL, second ? "ERR second" : "ERR first");
        hex(in[i]);
        hex(by_hand[i]);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}

int main(void) {
    uint8_t in[8];
    /* No select line may be low while the other chip on its wires is asked. */
    const hal_pin selects[] = {BOARD_BUS_CS, BOARD_SECOND, BOARD_CS, BOARD_CS2};
    for (int i = 0; i < 4; i++) {
        hal_pin_write(selects[i], true);
        hal_pin_mode(selects[i], HAL_OUT);
    }
    hal_uart_init(BOARD_SERIAL, 115200);
    ask(false, (const uint8_t[]){0x83, 0x12, 0x34, 0x56, 0x78}, in, 5);
    ask(false, (const uint8_t[]){0x03, 0, 0, 0, 0}, in, 5);
    hal_uart_puts(BOARD_SERIAL, "thresholds");
    for (int i = 1; i < 5; i++)
        hex(in[i]);
    ask(false, (const uint8_t[]){0x80, 0x80}, in, 2);
    hal_sleep_ms(12);
    ask(false, (const uint8_t[]){0x80, 0xa0}, in, 2);
    hal_sleep_ms(70);
    ask(false, (const uint8_t[]){0x01, 0, 0}, in, 3);
    uint32_t ratio = (uint32_t)(in[1] << 8 | in[2]) >> 1;
    hal_uart_puts(BOARD_SERIAL, "\nratio");
    hex((ratio + 32) >> 8); /* a quarter, and noise does not matter */
    hex(ratio);
    /* The reference on, and AUX. */
    ask(true, (const uint8_t[]){0x87, 0, 0}, in, 3);
    hal_sleep_ms(1);
    ask(true, (const uint8_t[]){0xe7, 0, 0xe7, 0, 0}, in, 5);
    hal_uart_puts(BOARD_SERIAL, "\naux");
    for (int i = 1; i < 5; i++)
        hex(in[i]);
    hal_uart_puts(BOARD_SERIAL, alike ? "\nanswers alike\n" : "\nERR\n");
    for (;;)
        hal_sleep_ms(1000);
}
