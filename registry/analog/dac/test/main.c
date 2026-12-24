#include "board.h"
#include "dac_drv.h"
#include "hal.h"
#include "tca9548a_drv.h"

/* Both, behind the switch. */
#define ADDRESS 0x60

enum { TO_ONE = 1, TO_FOUR = 2 };

static int choose(uint8_t branch) {
    return tca9548a_choose(BOARD_BUS, BOARD_SW_ADDRESS, branch);
}

static int first(int before, int now) {
    return before ? before : now;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, 100000);
    hal_sleep_ms(100);
    int e = choose(TO_ONE);
    e = first(e, mcp4725_write(BOARD_BUS, ADDRESS, 1024));
    e = first(e, choose(TO_FOUR));
    e = first(e, mcp4728_write(BOARD_BUS, ADDRESS, 0, DAC_2V048, 2048));
    e = first(e, mcp4728_write(BOARD_BUS, ADDRESS, 1, DAC_4V096, 3000));
    e = first(e, mcp4728_write(BOARD_BUS, ADDRESS, 2, DAC_SUPPLY, 4095));
    hal_uart_puts(BOARD_SERIAL, e ? "write failed\n" : "written\n");
    hal_sleep_ms(100);
    e = mcp4728_keep(BOARD_BUS, ADDRESS, 3, DAC_2V048, 3072);
    e = first(e, choose(TO_ONE));
    e = first(e, mcp4725_keep(BOARD_BUS, ADDRESS, 3072));
    hal_uart_puts(BOARD_SERIAL, e ? "keep failed\n" : "kept\n");
    for (;;)
        hal_sleep_ms(1000);
}
