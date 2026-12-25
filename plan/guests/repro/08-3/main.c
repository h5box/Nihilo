/* Repro 08-3: calling the ESP32-C3 mask ROM memcpy at 0x40000358 (documented
 * in Espressif's esp32c3.rom.ld and called by esp32c3-direct-boot-example on
 * startup). Works on Espressif QEMU; faults in Nihilo (no code at 0x40000358). */
#include "board.h"
#include "hal.h"
#include <stdint.h>

typedef void *(*rom_memcpy_fn)(void *, const void *, unsigned);

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    const char src[4] = {'T', 'E', 'S', 'T'};
    char dst[4] = {0, 0, 0, 0};
    ((rom_memcpy_fn)0x40000358u)(dst, src, 4u);
    if (dst[0] == 'T' && dst[3] == 'T')
        hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
