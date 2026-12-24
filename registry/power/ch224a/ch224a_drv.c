#include "ch224a_drv.h"

enum { STATUS = 0x09, VOLTAGE = 0x0a, CURRENT = 0x50 };
enum { PD_ACTIVE = 0x18 }; /* bit 4: in the extended range */

int ch224a_ask(hal_i2c bus, uint8_t address, int volts) {
    static const uint8_t VOLTS[] = {5, 9, 12, 15, 20, 28};
    for (uint8_t code = 0; code < sizeof VOLTS; code++) {
        const uint8_t bytes[] = {VOLTAGE, code};
        if (VOLTS[code] == volts)
            return hal_i2c_write(bus, address, bytes, sizeof bytes);
    }
    return HAL_EDATA;
}

/* One byte at a time: the chip does not go on to the next register. */
int ch224a_milliamps(hal_i2c bus, uint8_t address, int32_t *milliamps) {
    const uint8_t status = STATUS, current = CURRENT;
    uint8_t s, steps;
    int e = hal_i2c_write_read(bus, address, &status, 1, &s, 1);
    if (!e)
        e = hal_i2c_write_read(bus, address, &current, 1, &steps, 1);
    if (!e)
        *milliamps = s & PD_ACTIVE ? steps * 50 : 0;
    return e;
}
