#include "ma702_drv.h"

int ma702_init(hal_spi bus, hal_pin cs, uint32_t hertz) {
    hal_pin_mode(cs, HAL_OUT);
    hal_pin_write(cs, true);
    int e = hal_spi_init(bus, hertz, 3);
    if (e)
        return e;
    hal_spi_gap(bus, 800);
    hal_sleep_ms(MA702_START_MS + 1);
    return HAL_OK;
}

uint16_t ma702_read_angle(hal_spi bus, hal_pin cs) {
    uint16_t raw = hal_spi_exchange16(bus, cs, 0x0000);
    return (uint16_t)(raw >> 4);
}

int ma702_read_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t *out) {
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

int ma702_write_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t value) {
    if (reg > 31)
        return HAL_ERANGE;
    uint16_t cmd = (uint16_t)(0x8000u | ((uint16_t)reg << 8) | value);
    (void)hal_spi_exchange16(bus, cs, cmd);
    hal_sleep_ms(MA702_NVM_WAIT_MS);
    uint16_t reply = hal_spi_exchange16(bus, cs, 0x0000);
    hal_delay_us(2);
    return (uint8_t)(reply >> 8) == value ? HAL_OK : HAL_EDATA;
}

int ma702_field_status(hal_spi bus, hal_pin cs) {
    uint8_t r = 0;
    int e = ma702_read_reg(bus, cs, MA702_REG_STATUS, &r);
    if (e)
        return e;
    int flags = MA702_FIELD_OK;
    if (!((r >> 3 & 1u) | (r >> 2 & 1u)))
        flags |= MA702_FIELD_LOW;
    if (r & 0x80u)
        flags |= MA702_FIELD_HIGH;
    return flags;
}
