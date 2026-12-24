#include "hal_dac.h"
#include "say.h"

static void step(const char *name, uint32_t value) {
    hal_dac_write(BOARD_LEVEL, (uint16_t)value);
    hal_sleep_ms(1);
    say_within(name, hal_adc_read(BOARD_BACK), value - 1300, value + 1300);
}

int main(void) {
    say_begin();
    step("quarter", 65536 / 4);
    step("half", 65536 / 2);
    step("most", 65536 * 4 / 5);
    say("done\n");
    rest();
}
