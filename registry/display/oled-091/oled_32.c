#include "oled_32.h"

int oled_32_init(hal_i2c bus, uint8_t address) {
    /* 32 rows at the COM pins of one side, one after the other, and the contrast of the module's maker. */
    static const uint8_t GLASS[] = {0x00, 0xa8, 0x1f, 0xda, 0x02, 0x81, 0x8f};
    int e = oled_init(bus, address);
    return e ? e : hal_i2c_write(bus, address, GLASS, sizeof GLASS);
}
