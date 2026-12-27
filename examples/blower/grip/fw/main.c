#include "board.h"
#include "hal.h"
int main(void) {
    hal_init();
    for (;;)
        hal_sleep_ms(1000);
}
