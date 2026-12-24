#include "tca9548a_drv.h"

int tca9548a_choose(hal_i2c bus, uint8_t address, uint8_t channels) {
    return hal_i2c_write(bus, address, &channels, 1);
}
