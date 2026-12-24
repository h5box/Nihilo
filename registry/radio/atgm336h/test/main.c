/* Reads the receiver at its 9600 baud and says over the same port what it understood. */
#include "board.h"
#include "hal.h"
#include "nmea.h"

static nmea reader;

int main(void) {
    bool had = false;
    hal_uart_init(BOARD_SERIAL, 9600);
    hal_uart_puts(BOARD_SERIAL, "ready\n");
    for (;;) {
        int byte = hal_uart_get(BOARD_SERIAL);
        if (byte < 0) {
            hal_idle();
            continue;
        }
        if (!nmea_take(&reader, (char)byte))
            continue;
        const nmea_place *p = &reader.place;
        if (p->fix != had)
            hal_uart_puts(BOARD_SERIAL, !p->fix ? "lost\n" : p->latitude_e7 < 0 ? "south\n" : "north\n");
        had = p->fix;
    }
}
