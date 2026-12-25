/* Portable SPI Mode 1 driver for the TI ADS124S08 24-bit 12-channel ADC on any hal_spi.h. */
#ifndef ADS124S08_DRV_H
#define ADS124S08_DRV_H

#include "hal_spi.h"

typedef struct {
    hal_spi bus;
    hal_pin cs;
    hal_pin drdy; /* active-low DRDY input pin */
} ads124s08;

/* Register addresses (SBAS660C Table 25, p. 72). */
enum {
    ADS124S08_REG_ID = 0x00,
    ADS124S08_REG_STATUS = 0x01,
    ADS124S08_REG_INPMUX = 0x02,
    ADS124S08_REG_PGA = 0x03,
    ADS124S08_REG_DATARATE = 0x04,
    ADS124S08_REG_REF = 0x05,
    ADS124S08_REG_IDACMAG = 0x06,
    ADS124S08_REG_IDACMUX = 0x07,
    ADS124S08_REG_VBIAS = 0x08,
    ADS124S08_REG_SYS = 0x09,
};

/* Input MUX / IDAC MUX channel codes. */
enum {
    ADS124S08_AIN0 = 0,
    ADS124S08_AIN1 = 1,
    ADS124S08_AIN2 = 2,
    ADS124S08_AIN3 = 3,
    ADS124S08_AIN4 = 4,
    ADS124S08_AIN5 = 5,
    ADS124S08_AIN6 = 6,
    ADS124S08_AIN7 = 7,
    ADS124S08_AIN8 = 8,
    ADS124S08_AIN9 = 9,
    ADS124S08_AIN10 = 10,
    ADS124S08_AIN11 = 11,
    ADS124S08_AINCOM = 12,
    ADS124S08_DISCONNECTED = 15,
};

/* PGA register bits (0x03). */
enum {
    ADS124S08_PGA_BYPASS = 0x00,
    ADS124S08_PGA_ENABLE = 0x08,
    ADS124S08_GAIN_1 = 0,
    ADS124S08_GAIN_2 = 1,
    ADS124S08_GAIN_4 = 2,
    ADS124S08_GAIN_8 = 3,
    ADS124S08_GAIN_16 = 4,
    ADS124S08_GAIN_32 = 5,
    ADS124S08_GAIN_64 = 6,
    ADS124S08_GAIN_128 = 7,
};

/* Data rate codes in DATARATE[3:0] (0x04), plus single-shot mode bit. */
enum {
    ADS124S08_DR_20 = 0x04,
    ADS124S08_DR_100 = 0x07,
    ADS124S08_DR_400 = 0x09,
    ADS124S08_DR_1000 = 0x0b,
    ADS124S08_DR_4000 = 0x0d,
    ADS124S08_LOW_LATENCY = 0x10,
    ADS124S08_SINGLE_SHOT = 0x20,
};

/* Reference register bits (0x05). */
enum {
    ADS124S08_REFSEL_REF0 = 0x00,
    ADS124S08_REFSEL_REF1 = 0x04,
    ADS124S08_REFSEL_INT = 0x08,
    ADS124S08_REFCON_OFF = 0x00,
    ADS124S08_REFCON_ON = 0x01,
    ADS124S08_REFCON_ALWAYS = 0x02,
    ADS124S08_REFN_BUF_DIS = 0x10,
    ADS124S08_REFP_BUF_DIS = 0x20,
};

/* IDAC magnitude codes in IDACMAG[3:0] (0x06). */
enum {
    ADS124S08_IDAC_OFF = 0,
    ADS124S08_IDAC_10UA = 1,
    ADS124S08_IDAC_50UA = 2,
    ADS124S08_IDAC_100UA = 3,
    ADS124S08_IDAC_250UA = 4,
    ADS124S08_IDAC_500UA = 5,
    ADS124S08_IDAC_750UA = 6,
    ADS124S08_IDAC_1000UA = 7,
    ADS124S08_IDAC_1500UA = 8,
    ADS124S08_IDAC_2000UA = 9,
};

/* Initializes SPI Mode 1, issues RESET, verifies DEV_ID == 0 (ADS124S08), and clears FL_POR. */
int ads124s08_init(const ads124s08 *d, uint32_t hertz);

/* Reads and writes a single configuration register. */
int ads124s08_read_reg(const ads124s08 *d, uint8_t reg, uint8_t *out);
int ads124s08_write_reg(const ads124s08 *d, uint8_t reg, uint8_t value);

/* Starts or stops conversions via SPI START/STOP commands. */
void ads124s08_start(const ads124s08 *d);
void ads124s08_stop(const ads124s08 *d);

/* Convenience helpers for MUX, PGA, reference, and dual IDAC routing. */
int ads124s08_set_mux(const ads124s08 *d, uint8_t muxp, uint8_t muxn);
int ads124s08_set_pga(const ads124s08 *d, bool enable, uint8_t gain_code);
int ads124s08_set_idac(const ads124s08 *d, uint8_t mag_code, uint8_t i1_mux, uint8_t i2_mux);

/* Waits up to timeout_ms for DRDY low and reads a 24-bit signed sample via RDATA
 * (+/-8388608 corresponds to +/-VREF / Gain). Assumes SYS.SENDSTAT=0 and SYS.CRC=0. */
int ads124s08_read_data(const ads124s08 *d, uint32_t timeout_ms, int32_t *out);

#endif
