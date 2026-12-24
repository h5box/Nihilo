/* Says how hot the sensor is, about four times in a second. */
#include "board.h"
#include "max31865_drv.h"

int main(void) {
    max31865 m;
    hal_uart_init(BOARD_SERIAL, 115200);
    while (max31865_init(&m, BOARD_CS, BOARD_SCLK, BOARD_SDI, BOARD_SDO, false, true) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR\n");
        hal_sleep_ms(200);
    }
    for (;;) {
        uint16_t ratio;
        uint8_t fault;
        int e = max31865_read(&m, &ratio, &fault);
        int32_t c = max31865_centidegrees(ratio);
        if (e == HAL_OK)
            hal_uart_puts(BOARD_SERIAL, c < 0 ? "frost\n" : c < 10000 ? "mild\n" : "hot\n");
        else if (e == HAL_EDATA && fault & MAX31865_ABOVE)
            hal_uart_puts(BOARD_SERIAL, "OPEN\n");
        else
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        hal_sleep_ms(150);
    }
}
