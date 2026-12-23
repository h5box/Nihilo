#ifndef THERMO_H
#define THERMO_H

#include "hal.h"
#include "thermo_table.h"

int thermo_read(hal_i2c bus, uint8_t address);

#endif
