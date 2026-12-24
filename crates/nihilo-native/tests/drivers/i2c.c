#include "say.h"

enum { MEMORY = 0x51, NOBODY = 0x2c };

static void show(const char *name, int error, const uint8_t *data, int n) {
    say(name);
    say_number(error);
    for (int i = 0; i < n; i++) {
        say_hex(data[i], 2);
    }
    say("\n");
}

int main(void) {
    say_begin();
    hal_pin_write(BOARD_HOLD, true);
    hal_pin_mode(BOARD_HOLD, HAL_OUT_OPEN_DRAIN);
    hal_i2c_init(BOARD_BUS, 100000);
    uint8_t got[4] = {0};
    int e = hal_i2c_write_read(BOARD_BUS, MEMORY, (const uint8_t[]){0x10}, 1, got, 3);
    show("fresh", e, got, 3);
    e = hal_i2c_write(BOARD_BUS, MEMORY, (const uint8_t[]){0x10, 0x11, 0x22, 0x33}, 4);
    show("write", e, got, 0);
    hal_i2c_init(BOARD_BUS, 400000);
    e = hal_i2c_write_read(BOARD_BUS, MEMORY, (const uint8_t[]){0x10}, 1, got, 4);
    show("again", e, got, 4);
    e = hal_i2c_read(BOARD_BUS, MEMORY, got, 2); /* where the last one stopped */
    show("on", e, got, 2);

    say("nobody");
    say_number(hal_i2c_write(BOARD_BUS, NOBODY, (const uint8_t[]){0}, 1));
    say_number(hal_i2c_read(BOARD_BUS, NOBODY, got, 1));
    say_number(hal_i2c_write_read(BOARD_BUS, NOBODY, (const uint8_t[]){0}, 1, got, 1));
    say("\n");
    /* The address is taken, the second byte is not. */
    show("refused", hal_i2c_write(BOARD_BUS, MEMORY, (const uint8_t[]){0x90, 1, 2}, 3), got, 0);
    e = hal_i2c_write_read(BOARD_BUS, MEMORY, (const uint8_t[]){0x10}, 1, got, 1);
    show("after", e, got, 1);

    hal_pin_write(BOARD_HOLD, false);
    uint32_t start = hal_micros();
    int written = hal_i2c_write(BOARD_BUS, MEMORY, (const uint8_t[]){0x10}, 1);
    int read = hal_i2c_read(BOARD_BUS, MEMORY, got, 1);
    uint32_t took = hal_micros() - start;
    hal_pin_write(BOARD_HOLD, true);
    say("held");
    say_number(written);
    say_number(read);
    say_within("", took, 0, 60000);
    e = hal_i2c_write_read(BOARD_BUS, MEMORY, (const uint8_t[]){0x10}, 1, got, 1);
    show("free", e, got, 1);
    say("done\n");
    rest();
}
