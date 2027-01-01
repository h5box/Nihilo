#include "say.h"

#include "hal_spi.h"

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_BUS_CS, HAL_OUT);
    hal_pin_write(BOARD_BUS_CS, true);
    say("sent");
    say_number(hal_spi_init(BOARD_BUS, 1000000, 0));
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, (const uint8_t[]){0x12, 0x34}, NULL, 2);
    say("\ndone\n");
    rest();
}
