/* Driver for EEPROM and FRAM on I2C, on any hal.h. */
#ifndef I2C_MEMORY_DRV_H
#define I2C_MEMORY_DRV_H

#include "hal.h"

/* page 0: there are none, and nothing to wait for. */
typedef struct {
    uint32_t bytes;
    uint8_t page;
    uint8_t pointer; /* bytes of an address inside */
} i2c_memory;

#define I2C_MEMORY_M24C02 ((i2c_memory){256, 16, 1})
#define I2C_MEMORY_M24C64 ((i2c_memory){8192, 32, 2})
#define I2C_MEMORY_AT24C256C ((i2c_memory){32768, 64, 2})
#define I2C_MEMORY_FM24CL64B ((i2c_memory){8192, 0, 2})

/* Both return 0 or a negative HAL_E* code, HAL_ERANGE for bytes that the chip does not have. */
int i2c_memory_read(hal_i2c bus, uint8_t address, i2c_memory chip, uint32_t at, uint8_t *to, size_t n);
/* Waits until all of it is kept, up to 5 ms for each page. HAL_ENACK also means that the chip is
 * protected by its pin. The supply has to last until the end. */
int i2c_memory_write(hal_i2c bus, uint8_t address, i2c_memory chip, uint32_t at, const uint8_t *from, size_t n);

#endif
