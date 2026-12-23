#include "hal.h"
#include "board.h"

#define REG(address) (*(volatile uint32_t *)(address))
enum { OUT = 0x40000000, NOW = 0x40000004 };

#ifdef BOARD_REMAP_I2C1
static const uint8_t remap = BOARD_REMAP_I2C1;
#else
static const uint8_t remap;
#endif
uint8_t hal_remapped;

void hal_init(void) {
    hal_remapped = remap;
}
uint32_t hal_micros(void) {
    return REG(NOW) / 1000;
}
void hal_uart_puts(hal_uart port, const char *text) {
    (void)port;
    while (*text)
        REG(OUT) = (uint8_t)*text++;
}
void hal_pin_write(hal_pin pin, bool high) {
    REG(OUT) = (uint8_t)((high ? 'A' : 'a') + pin);
}
int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n) {
    for (size_t i = 0; i < n; i++)
        data[i] = (uint8_t)(address + bus.scl + i);
    return HAL_OK;
}
