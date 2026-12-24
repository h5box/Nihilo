#include "say.h"

#include "hal_spi.h"

static void deselected(hal_pin pin) {
    hal_pin_mode(pin, HAL_OUT);
    hal_pin_write(pin, true);
}

int main(void) {
    say_begin();
    deselected(BOARD_BUS_CS);
    deselected(BOARD_SECOND);
    uint8_t data[3] = {0x12, 0x34, 0x56};
    say("bytes");
    say_number(hal_spi_init(BOARD_BUS, 1000000, 0));
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, data, data, sizeof data);
    for (int i = 0; i < 3; i++) {
        say_hex(data[i], 2);
    }
    say("\nwords");
    say_number(hal_spi_init(BOARD_BUS, 4000000, 3));
    say_hex(hal_spi_exchange16(BOARD_BUS, BOARD_SECOND, 0x8001), 4);
    say_hex(hal_spi_exchange16(BOARD_BUS, BOARD_SECOND, 0x7ffe), 4);
    hal_spi_init(BOARD_BUS, 1000000, 0);
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, NULL, NULL, 2);
    say("\nnothing sent\ntoo slow");
    say_number(hal_spi_init(BOARD_BUS, 1, 0));
    say("\n");

    /* Twice 50 us, 8 us of bits and 50 us; between the two another 50 us have to pass. */
    hal_spi_init(BOARD_BUS, 1000000, 0);
    hal_spi_gap(BOARD_BUS, 50000);
    uint32_t began = hal_micros();
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, NULL, NULL, 1);
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, NULL, NULL, 1);
    say_within("gap", hal_micros() - began, 264, 400);
    say("done\n");
    rest();
}
