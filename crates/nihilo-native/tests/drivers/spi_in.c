#include "say.h"

#include "hal_spi.h"

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_BUS_CS, HAL_OUT);
    hal_pin_write(BOARD_BUS_CS, true);
    uint8_t data[2] = {0xff, 0xff};
    say("got");
    say_number(hal_spi_init(BOARD_BUS, 1000000, 0));
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, NULL, data, sizeof data);
    say_hex(data[0], 2);
    say_hex(data[1], 2);
    say("\ndone\n");
    rest();
}
