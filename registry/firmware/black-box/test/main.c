/* What is noted: the button and the air as they are given to the device, the supply behind its
 * divider, and what the program makes of it. */
#include "black_box.h"
#include "board.h"
#include "hal.h"
#include "sht40_drv.h"

enum { BUTTON, AIR, SUPPLY, WARM, TERM };
static const box_channel SEEN[] = {
    [BUTTON] = {"sw.pressed", "", BOX_INPUT, 1, 0},     [AIR] = {"env.temperature", "C", BOX_INPUT, 100, 10},
    [SUPPLY] = {"supply", "V", BOX_MEASURED, 1000, 25}, [WARM] = {"warm", "", BOX_STATE, 1, 0},
    [TERM] = {"term", "", BOX_COMMAND, 1, 0},
};
BOX_ROOM(room, BOX_WORDS(5, 96));
static black_box box;

#define SUPPLY_LOW_MV 4300
#define DEBOUNCE_MS 20

static int32_t supply_mv(void) {
    uint32_t pin = (uint32_t)hal_adc_read(BOARD_VSENSE) * hal_supply_mv() >> 16;
    return (int32_t)(pin * ((BOARD_RTOP_OHMS + BOARD_RBOT_OHMS) / 100) / (BOARD_RBOT_OHMS / 100));
}

static void put(void *to, const char *text, size_t n) {
    (void)to;
    hal_uart_write(BOARD_SERIAL, text, n);
}

static void receive(void) {
    static char line[8];
    static size_t length;
    int c;
    while ((c = hal_uart_get(BOARD_SERIAL)) >= 0) {
        if (c != '\n') {
            if (length < sizeof line)
                line[length++] = (char)c;
            continue;
        }
        box_text(&box, TERM, line, length);
        if (length == 3 && line[0] == 'b' && line[1] == 'o' && line[2] == 'x')
            box_print(&box, BOARD_NAME, "box", put, 0);
        length = 0;
    }
}

int main(void) {
    hal_pin_mode(BOARD_WARMER, HAL_OUT);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    box_begin(&box, room, sizeof room, SEEN, 5, hal_reset_reason());

    bool warm = false, was = false, acted = false;
    uint32_t since = 0, next = hal_millis();
    for (;;) {
        uint32_t now = hal_millis();
        bool pressed = !hal_pin_read(BOARD_BUTTON);
        box_note(&box, BUTTON, pressed);
        if (pressed != was) {
            was = pressed;
            acted = false;
            since = now;
        }
        int32_t supply = supply_mv();
        box_note(&box, SUPPLY, supply);
        if (pressed && !acted && now - since >= DEBOUNCE_MS) {
            acted = true;
            warm = !warm && supply >= SUPPLY_LOW_MV;
        }
        if (supply < SUPPLY_LOW_MV)
            warm = false;
        hal_pin_write(BOARD_WARMER, warm);
        hal_pin_write(BOARD_LAMP, !warm);
        box_note(&box, WARM, warm);
        if ((int32_t)(now - next) >= 0) {
            sht40_sample air;
            next += 500;
            if (sht40_read(BOARD_BUS, BOARD_ENV_ADDRESS, &air) == HAL_OK)
                box_note(&box, AIR, air.centi_celsius);
        }
        receive();
        hal_idle();
    }
}
