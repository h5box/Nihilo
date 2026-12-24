#include "aw9523b_drv.h"

enum { INPUT = 0x00, OUTPUT = 0x02, CONFIG = 0x04, ID = 0x10, MODE = 0x12, DIM = 0x20, RESET = 0x7f };

static int put(hal_i2c bus, uint8_t address, uint8_t at, uint8_t value) {
    uint8_t out[2] = {at, value};
    return hal_i2c_write(bus, address, out, sizeof out);
}
/* One by one, for the manual knows no longer transfers. */
static int put_both(hal_i2c bus, uint8_t address, uint8_t first, uint16_t value) {
    int e = put(bus, address, first, (uint8_t)value);
    return e ? e : put(bus, address, (uint8_t)(first + 1), (uint8_t)(value >> 8));
}
static int get(hal_i2c bus, uint8_t address, uint8_t at, uint8_t *value) {
    return hal_i2c_write_read(bus, address, &at, 1, value, 1);
}

int aw9523b_start(hal_i2c bus, uint8_t address) {
    uint8_t id = 0;
    int e = put(bus, address, RESET, 0);
    if (!e)
        e = get(bus, address, ID, &id);
    return e ? e : id == 0x23 ? 0 : HAL_EDATA;
}

int aw9523b_inputs(hal_i2c bus, uint8_t address, uint16_t which) {
    return put_both(bus, address, CONFIG, which);
}

int aw9523b_write(hal_i2c bus, uint8_t address, uint16_t pins) {
    return put_both(bus, address, OUTPUT, pins);
}

int aw9523b_read(hal_i2c bus, uint8_t address, uint16_t *pins) {
    uint8_t low = 0, high = 0;
    int e = get(bus, address, INPUT, &low);
    if (!e)
        e = get(bus, address, INPUT + 1, &high);
    *pins = (uint16_t)(low | high << 8);
    return e;
}

int aw9523b_leds(hal_i2c bus, uint8_t address, uint16_t which) {
    return put_both(bus, address, MODE, (uint16_t)~which);
}

int aw9523b_led(hal_i2c bus, uint8_t address, int pin, uint8_t level) {
    if (pin < 0 || pin > 15)
        return HAL_ERANGE;
    /* P1_0 to P1_3 come first, and P1_4 to P1_7 last. */
    int n = pin < 8 ? pin + 4 : pin < 12 ? pin - 8 : pin;
    return put(bus, address, (uint8_t)(DIM + n), level);
}
