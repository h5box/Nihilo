#include "board.h"
#include "hal.h"
#include "ltr303_drv.h"

int main(void) {
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    uint32_t mlux = 0;
    (void)ltr303_read(BOARD_BUS, BOARD_ALS_ADDRESS, &mlux);
    for (;;)
        hal_idle();
}
