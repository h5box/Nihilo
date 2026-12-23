#include "thermo.h"

int thermo_read(hal_i2c bus, uint8_t address) {
    uint8_t raw[2];
    int e = hal_i2c_read(bus, address, raw, sizeof raw);
    return e ? e : THERMO_SCALE * raw[1];
}
