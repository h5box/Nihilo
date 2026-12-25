/* Driver for the ams-OSRAM AS5048A 14-bit magnetic rotary encoder over SPI Mode 1 on any hal_spi.h. */
#ifndef AS5048A_DRV_H
#define AS5048A_DRV_H

#include "hal_spi.h"

/* Power-up startup time before valid readings (datasheet p. 8: 10 ms max). */
#define AS5048A_START_MS 10

enum {
    AS5048A_REG_NOP = 0x0000,
    AS5048A_REG_ERRFL = 0x0001,
    AS5048A_REG_PROG = 0x0003,
    AS5048A_REG_ZPOSM = 0x0016,
    AS5048A_REG_ZPOSL = 0x0017,
    AS5048A_REG_DIAAGC = 0x3ffd,
    AS5048A_REG_MAG = 0x3ffe,
    AS5048A_REG_ANGLE = 0x3fff,
};

/* Diagnostic bits in AS5048A_REG_DIAAGC (p. 17). */
enum {
    AS5048A_DIAG_OCF = 1 << 8,
    AS5048A_DIAG_COF = 1 << 9,
    AS5048A_DIAG_COMP_LOW = 1 << 10,  /* magnetic field too strong (> 70 mT) */
    AS5048A_DIAG_COMP_HIGH = 1 << 11, /* magnetic field too weak (< 30 mT) */
};

/* Configures SPI mode 1 with >= 350 ns CS gap and waits for startup. */
int as5048a_init(hal_spi bus, hal_pin cs, uint32_t hertz);

/* Reads any 14-bit register (two pipelined 16-bit transfers). Checks parity and error flag.
 * Returns HAL_OK, or HAL_EDATA on parity or device error flag. */
int as5048a_read_reg(hal_spi bus, hal_pin cs, uint16_t reg, uint16_t *out);

/* Writes a 14-bit value to a writable register (ZPOSM/ZPOSL/PROG) and verifies readback. */
int as5048a_write_reg(hal_spi bus, hal_pin cs, uint16_t reg, uint16_t value);

/* Convenience helper: reads the 14-bit angle (0..16383) from register 0x3FFF. */
int as5048a_read_angle(hal_spi bus, hal_pin cs, uint16_t *angle);

/* Writes the 14-bit zero-position offset into ZPOSM (0x0016) and ZPOSL (0x0017). */
int as5048a_set_zero(hal_spi bus, hal_pin cs, uint16_t zero14);

/* Reads and clears the error flag register (0x0001). */
int as5048a_clear_error(hal_spi bus, hal_pin cs, uint16_t *errfl);

#endif
