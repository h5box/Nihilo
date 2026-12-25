#include "ma732_drv.h"

int ma732_init(hal_spi bus, hal_pin cs, uint32_t hertz) {
    hal_pin_mode(cs, HAL_OUT);
    hal_pin_write(cs, true);
    int e = hal_spi_init(bus, hertz, 3);
    if (e)
        return e;
    hal_spi_gap(bus, 800);
    hal_sleep_ms(MA732_START_MS + 1);
    return HAL_OK;
}

uint16_t ma732_read_angle16(hal_spi bus, hal_pin cs) {
    return hal_spi_exchange16(bus, cs, 0x0000);
}

uint16_t ma732_read_angle14(hal_spi bus, hal_pin cs) {
    return (uint16_t)(hal_spi_exchange16(bus, cs, 0x0000) >> 2);
}

int ma732_read_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t *out) {
    if (reg > 31)
        return HAL_ERANGE;
    uint16_t cmd = (uint16_t)(0x4000u | ((uint16_t)reg << 8));
    (void)hal_spi_exchange16(bus, cs, cmd);
    hal_delay_us(2);
    uint16_t reply = hal_spi_exchange16(bus, cs, 0x0000);
    hal_delay_us(2);
    *out = (uint8_t)(reply >> 8);
    return HAL_OK;
}

int ma732_write_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t value) {
    if (reg > 31)
        return HAL_ERANGE;
    uint16_t cmd = (uint16_t)(0x8000u | ((uint16_t)reg << 8) | value);
    (void)hal_spi_exchange16(bus, cs, cmd);
    hal_sleep_ms(MA732_NVM_WAIT_MS);
    uint16_t reply = hal_spi_exchange16(bus, cs, 0x0000);
    hal_delay_us(2);
    return (uint8_t)(reply >> 8) == value ? HAL_OK : HAL_EDATA;
}

int ma732_set_bct(hal_spi bus, hal_pin cs, uint8_t bct, uint8_t et_mask) {
    int e = ma732_write_reg(bus, cs, MA732_REG_BCT, bct);
    if (e)
        return e;
    return ma732_write_reg(bus, cs, MA732_REG_ET, et_mask & 0x03u);
}

int ma732_field_status(hal_spi bus, hal_pin cs) {
    uint8_t r = 0;
    int e = ma732_read_reg(bus, cs, MA732_REG_STATUS, &r);
    if (e)
        return e;
    int flags = MA732_FIELD_OK;
    if (r & 0x40u)
        flags |= MA732_FIELD_LOW;
    if (r & 0x80u)
        flags |= MA732_FIELD_HIGH;
    return flags;
}
