/* Exercises drv2605l_drv: init, actuator diagnostics, RTP drive, VBAT readout, and ROM effect playback. */
#include "board.h"
#include "drv2605l_drv.h"

static void put_u(const char *tag, uint32_t v) {
    char buf[12];
    int i = 11;
    buf[i] = 0;
    do
        buf[--i] = (char)('0' + v % 10u);
    while (v /= 10u);
    hal_uart_puts(BOARD_SERIAL, tag);
    hal_uart_puts(BOARD_SERIAL, buf + i);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_pin_mode(BOARD_EN, HAL_OUT);
    hal_pin_write(BOARD_EN, true);
    hal_sleep_ms(3);

    if (drv2605l_init(BOARD_BUS, BOARD_HAP_ADDRESS) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }

    uint8_t st = 0xff;
    if (drv2605l_diagnose(BOARD_BUS, BOARD_HAP_ADDRESS, &st) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR diag\n");
    else
        put_u("diag=", st & (DRV2605L_STAT_DIAG_FAIL | DRV2605L_STAT_OC_DETECT));

    uint16_t mv = 0;
    if (drv2605l_read_vbat_mv(BOARD_BUS, BOARD_HAP_ADDRESS, &mv) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR vbat\n");
    else
        put_u("vbat=", (mv + 50u) / 100u);

    if (drv2605l_play_effect(BOARD_BUS, BOARD_HAP_ADDRESS, 1) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR play\n");
    int done = 0;
    for (int i = 0; i < 30; i++) {
        hal_sleep_ms(2);
        int busy = drv2605l_busy(BOARD_BUS, BOARD_HAP_ADDRESS);
        if (busy == 0) {
            done = 1;
            break;
        }
    }
    put_u("done=", (uint32_t)done);

    if (drv2605l_set_rtp(BOARD_BUS, BOARD_HAP_ADDRESS, 127) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR rtp\n");

    for (;;)
        hal_sleep_ms(20);
}
