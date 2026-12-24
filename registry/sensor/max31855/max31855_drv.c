#include "max31855_drv.h"

#include "spi_hand.h"

static spi_hand wires(hal_pin cs, hal_pin sck, hal_pin so) {
    return (spi_hand){.cs = cs, .sck = sck, .miso = so, .no_mosi = true};
}

void max31855_init(hal_pin cs, hal_pin sck, hal_pin so) {
    spi_hand s = wires(cs, sck, so);
    spi_hand_init(&s);
}

int max31855_read(hal_pin cs, hal_pin sck, hal_pin so, max31855_result *r) {
    spi_hand s = wires(cs, sck, so);
    uint8_t b[4];
    spi_hand_exchange(&s, NULL, b, sizeof b);
    int16_t far = (int16_t)(b[0] << 8 | b[1]), own = (int16_t)(b[2] << 8 | b[3]);
    r->fault = b[3] & 7;
    r->centi = (far >> 2) * 25;
    r->own_centi = (own >> 4) * 25 / 4;
    /* Two bits are always 0, and one says whether any of the three is set. */
    if (b[1] & 2 || b[3] & 8 || (b[1] & 1) != (r->fault != 0) || !(b[0] | b[1] | b[2] | b[3]))
        return HAL_ENACK;
    return r->fault ? HAL_EDATA : HAL_OK;
}
