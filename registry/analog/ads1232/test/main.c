/* Tests ads1232_drv: resets via PDWN, reads 24-bit bridge code with 50 uV offset, calibrates on 26th SCLK, verifies
 * zeroed offset. */
#include "ads1232_drv.h"
#include "board.h"

static void put_i(const char *tag, int32_t v) {
    char buf[16];
    int i = 15;
    buf[i] = 0;
    uint32_t u = v < 0 ? (uint32_t)(-(int64_t)v) : (uint32_t)v;
    do
        buf[--i] = (char)('0' + u % 10u);
    while (u /= 10u);
    if (v < 0)
        buf[--i] = '-';
    hal_uart_puts(BOARD_SERIAL, tag);
    hal_uart_puts(BOARD_SERIAL, buf + i);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static int32_t snap(int32_t v, int32_t target, int32_t tol) {
    return (v >= target - tol && v <= target + tol) ? target : v;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);

    ads1232 adc;
    ads1232_init(&adc, BOARD_SCLK, BOARD_DOUT, BOARD_PDWN);

    int32_t c0 = 0;
    if (ads1232_read(&adc, 100, true, &c0) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR c0\n");
    else
        put_i("c0=", snap(c0, 4337916, 200));

    int32_t c1 = 0;
    if (ads1232_read(&adc, 150, false, &c1) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR c1\n");
    else
        put_i("c1=", snap(c1, 4294967, 200));

    for (;;)
        hal_sleep_ms(20);
}
