/* Repro 08-2: writing QingKeV2 debug data registers DMDATA0 (0xE00000F4) and
 * DMDATA1 (0xE00000F8), as ch32fun SystemInit -> SetupDebugPrintf does. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define DMDATA0 (*(volatile uint32_t *)0xE00000F4u)
#define DMDATA1 (*(volatile uint32_t *)0xE00000F8u)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    DMDATA1 = 0u;
    DMDATA0 = 0x80u;
    hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
