#include "as5048a_drv.h"

static bool odd_parity(uint16_t w) {
    w ^= w >> 8;
    w ^= w >> 4;
    w ^= w >> 2;
    return ((w ^ (w >> 1)) & 1u) != 0;
}

static uint16_t with_even_parity(uint16_t word15) {
    word15 &= 0x7fffu;
    return (uint16_t)(word15 | (odd_parity(word15) ? 0x8000u : 0u));
}

int as5048a_init(hal_spi bus, hal_pin cs, uint32_t hertz) {
    hal_pin_mode(cs, HAL_OUT);
    hal_pin_write(cs, true);
    int e = hal_spi_init(bus, hertz, 1);
    if (e)
        return e;
    hal_spi_gap(bus, 400);
    hal_sleep_ms(AS5048A_START_MS + 1);
    return HAL_OK;
}

int as5048a_read_reg(hal_spi bus, hal_pin cs, uint16_t reg, uint16_t *out) {
    uint16_t cmd = with_even_parity((uint16_t)(0x4000u | (reg & 0x3fffu)));
    (void)hal_spi_exchange16(bus, cs, cmd);
    hal_delay_us(1);
    uint16_t reply = hal_spi_exchange16(bus, cs, 0x0000);
    hal_delay_us(1);
    if (odd_parity(reply) || (reply & 0x4000u))
        return HAL_EDATA;
    *out = (uint16_t)(reply & 0x3fffu);
    return HAL_OK;
}

int as5048a_write_reg(hal_spi bus, hal_pin cs, uint16_t reg, uint16_t value) {
    uint16_t cmd = with_even_parity((uint16_t)(reg & 0x3fffu));
    uint16_t data = with_even_parity((uint16_t)(value & 0x3fffu));
    (void)hal_spi_exchange16(bus, cs, cmd);
    hal_delay_us(1);
    (void)hal_spi_exchange16(bus, cs, data);
    hal_delay_us(1);
    uint16_t reply = hal_spi_exchange16(bus, cs, 0x0000);
    hal_delay_us(1);
    if (odd_parity(reply) || (reply & 0x4000u))
        return HAL_EDATA;
    return (reply & 0x3fffu) == (value & 0x3fffu) ? HAL_OK : HAL_EDATA;
}

int as5048a_read_angle(hal_spi bus, hal_pin cs, uint16_t *angle) {
    return as5048a_read_reg(bus, cs, AS5048A_REG_ANGLE, angle);
}

int as5048a_set_zero(hal_spi bus, hal_pin cs, uint16_t zero14) {
    int e = as5048a_write_reg(bus, cs, AS5048A_REG_ZPOSM, (uint16_t)((zero14 >> 6) & 0xffu));
    if (e)
        return e;
    return as5048a_write_reg(bus, cs, AS5048A_REG_ZPOSL, (uint16_t)(zero14 & 0x3fu));
}

int as5048a_clear_error(hal_spi bus, hal_pin cs, uint16_t *errfl) {
    uint16_t cmd = with_even_parity((uint16_t)(0x4000u | AS5048A_REG_ERRFL));
    (void)hal_spi_exchange16(bus, cs, cmd);
    hal_delay_us(1);
    uint16_t reply = hal_spi_exchange16(bus, cs, 0x0000);
    hal_delay_us(1);
    if (odd_parity(reply))
        return HAL_EDATA;
    if (errfl)
        *errfl = (uint16_t)(reply & 0x0007u);
    return HAL_OK;
}
