#include "oled32.h"

int oled32_init(hal_i2c bus, uint8_t address) {
    /* 32 rows, one after the other at the pins; light and its times from the module's maker. */
    static const uint8_t GLASS[] = {0x00, 0xae, 0xa8, 0x1f, 0xa3, 0x00, 0x20, 0xda,
                                    0x02, 0x81, 0x8f, 0xd9, 0x1f, 0xdb, 0x30, 0xaf};
    int e = oled_init(bus, address);
    return e ? e : hal_i2c_write(bus, address, GLASS, sizeof GLASS);
}
