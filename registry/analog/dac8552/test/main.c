#include "board.h"
#include "dac8552_drv.h"

int main(void) {
    const dac8552 dac = {BOARD_SYNC, BOARD_SCLK, BOARD_DIN};
    hal_init();
    dac8552_init(&dac);
    dac8552_off(&dac, DAC8552_B, DAC8552_1K);
    dac8552_set(&dac, DAC8552_A, 0x4000);
    while (hal_millis() < 50)
        hal_sleep_ms(1);
    dac8552_set(&dac, DAC8552_A, 0x8000);
    for (;;)
        hal_sleep_ms(1000);
}
