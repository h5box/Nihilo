/* Single-wire UART driver for Trinamic TMC2226 / TMC2209 on any hal_half.h. */
#ifndef TMC2226_DRV_H
#define TMC2226_DRV_H

#include "hal_half.h"

enum {
    TMC2226_REG_GCONF = 0x00,
    TMC2226_REG_GSTAT = 0x01,
    TMC2226_REG_IFCNT = 0x02,
    TMC2226_REG_SLAVECONF = 0x03,
    TMC2226_REG_IOIN = 0x06,
    TMC2226_REG_IHOLD_IRUN = 0x10,
    TMC2226_REG_TPOWERDOWN = 0x11,
    TMC2226_REG_TSTEP = 0x12,
    TMC2226_REG_TPWMTHRS = 0x13,
    TMC2226_REG_TCOOLTHRS = 0x14,
    TMC2226_REG_VACTUAL = 0x22,
    TMC2226_REG_SGTHRS = 0x40,
    TMC2226_REG_SG_RESULT = 0x41,
    TMC2226_REG_MSCNT = 0x6a,
    TMC2226_REG_CHOPCONF = 0x6c,
    TMC2226_REG_DRV_STATUS = 0x6f,
    TMC2226_REG_PWMCONF = 0x70,
};

/* Initializes the half-duplex UART (9600 to 500000 baud, typically 115200). */
int tmc2226_init(hal_half port, uint32_t baud);

/* Writes a 32-bit register to node `addr` (0..3 set by MS1_AD0 and MS2_AD1). */
int tmc2226_write(hal_half port, uint8_t addr, uint8_t reg, uint32_t value);

/* Reads a 32-bit register from node `addr` (0..3). Returns HAL_OK, HAL_ETIMEOUT, or HAL_EDATA. */
int tmc2226_read(hal_half port, uint8_t addr, uint8_t reg, uint32_t *out);

/* Sets IHOLD (0..31), IRUN (0..31), and IHOLDDELAY (0..15) in IHOLD_IRUN (0x10). */
int tmc2226_set_current(hal_half port, uint8_t addr, uint8_t irun, uint8_t ihold, uint8_t delay);

/* Sets internal pulse generator speed VACTUAL (signed 24-bit, 0 returns control to STEP/DIR). */
int tmc2226_set_vactual(hal_half port, uint8_t addr, int32_t vactual);

#endif
