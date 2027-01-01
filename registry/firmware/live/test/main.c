/* A lamp that shines while somebody orders it, and two numbers that it has been told. They, whether it shines and two
 * voltages are said 100 times a second. */
#include "board.h"
#include "hal.h"
#include "live.h"

static const live_channel SAYS[] = {{"volts VSENSE", "V", 1000},
                                    {"volts V3V3", "V", 1000},
                                    {"lit", "", 1},
                                    {"left", "rad/s", 100},
                                    {"right", "rad/s", 100}};
/* `right` takes half of what it took at first once `left` has been told its most. */
static live_number takes[] = {{"left", "rad/s", 100, -500, 500}, {"right", "rad/s", 100, -500, 500}};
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
    if (!live_begin(&on_cable, &(live_setup){.says = SAYS,
                                             .channels = 5,
                                             .takes = takes,
                                             .numbers = 2,
                                             .text = true,
                                             .room = room,
                                             .bytes = sizeof room,
                                             .baud = 115200,
                                             .at_once = 2,
                                             .put = put}))
        return 1;
    bool lit = false;
    int32_t wheels[2] = {0};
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
        for (uint8_t i = 0; i < 2; i++)
            live_told(&on_cable, i, &wheels[i]);
        if (wheels[0] == 500 && takes[1].most == 500) {
            takes[1].least = -250;
            takes[1].most = 250;
            live_changed(&on_cable, 1);
        }
        /* Nobody holds the button any more. */
        if (!live_ordered(&on_cable)) {
            lit = false;
            wheels[0] = wheels[1] = 0;
        }
        hal_pin_write(BOARD_LAMP, !lit);
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 10;
            uint32_t supply = hal_supply_mv(), sense = (uint32_t)hal_adc_read(BOARD_SENSE) * supply >> 16;
            live_row(&on_cable, (int32_t[]){(int32_t)sense, (int32_t)supply, lit, wheels[0], wheels[1]});
        }
    }
}
