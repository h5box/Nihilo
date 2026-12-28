/* A lamp that shines while somebody orders it. Whether it does and two voltages are said 100 times a second. */
#include "board.h"
#include "hal.h"
#include "live.h"

static const live_channel SAID[] = {{"volts VSENSE", "V", 1000}, {"volts V3V3", "V", 1000}, {"lit", "", 1}};
static uint8_t room[96];
static live on_cable;

static void put(void *to, const uint8_t *bytes, size_t n) {
    (void)to;
    hal_uart_write(BOARD_SERIAL, bytes, n);
}

int main(void) {
    hal_pin_write(BOARD_LAMP, true);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_uart_init(BOARD_SERIAL, 115200);
    if (!live_begin(&on_cable, SAID, 3, room, sizeof room, 115200, 2, put, 0))
        return 1;
    bool lit = false;
    for (uint32_t next = hal_millis();;) {
        int c;
        while ((c = hal_uart_get(BOARD_SERIAL)) >= 0)
            live_byte(&on_cable, (uint8_t)c);
        live_beat(&on_cable);
        while ((c = live_get(&on_cable)) >= 0) {
            if (c == '1' || c == '0')
                lit = c == '1';
            if (c == '?')
                live_text(&on_cable, lit ? "lit\n" : "dark\n", lit ? 4 : 5);
        }
        /* Nobody holds the button any more. */
        if (!live_ordered(&on_cable))
            lit = false;
        hal_pin_write(BOARD_LAMP, !lit);
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 10;
            uint32_t supply = hal_supply_mv(), sense = (uint32_t)hal_adc_read(BOARD_SENSE) * supply >> 16;
            live_row(&on_cable, (int32_t[]){(int32_t)sense, (int32_t)supply, lit});
        }
    }
}
