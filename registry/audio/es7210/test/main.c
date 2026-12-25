/* Verifies es7210_drv chip ID readout, I2C init at strapped address 0x41, PGA gain, and stereo I2S capture. */
#include "board.h"
#include "es7210_drv.h"
#include "hal_i2s.h"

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
    static int32_t frames[2 * 64];
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);

    uint16_t id = 0;
    if (es7210_read_id(BOARD_BUS, ES7210_ADDR_00, &id) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR id\n");
        for (;;)
            hal_sleep_ms(20);
    }
    put_u("id=", id);

    if (es7210_init(BOARD_BUS, ES7210_ADDR_00) != HAL_OK ||
        es7210_set_gain(BOARD_BUS, ES7210_ADDR_00, 1, 4) != HAL_OK || /* +12 dB */
        es7210_set_gain(BOARD_BUS, ES7210_ADDR_00, 2, 2) != HAL_OK) { /* +6 dB */
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(20);
    }

    hal_i2s_init(BOARD_SOUND, 16000);
    int32_t peak1 = 0, peak2 = 0;
    uint32_t z1 = 0, z2 = 0;
    bool p1 = false, p2 = false;
    for (size_t got_total = 0; got_total < 800;) {
        size_t n = hal_i2s_record(BOARD_SOUND, frames, 64);
        for (size_t i = 0; i < n; i++) {
            int32_t s1 = frames[2 * i] >> 8;
            int32_t s2 = frames[2 * i + 1] >> 8;
            int32_t a1 = s1 < 0 ? -s1 : s1;
            int32_t a2 = s2 < 0 ? -s2 : s2;
            if (a1 > peak1)
                peak1 = a1;
            if (a2 > peak2)
                peak2 = a2;
            if (p1 ? s1 < -50000 : s1 > 50000) {
                p1 = !p1;
                if (p1)
                    z1++;
            }
            if (p2 ? s2 < -50000 : s2 > 50000) {
                p2 = !p2;
                if (p2)
                    z2++;
            }
        }
        got_total += n;
        if (!n)
            hal_idle();
    }
    /* CH1 (+12 dB, 1 kHz) has ~2x amplitude and ~2x crossings of CH2 (+6 dB, 500 Hz). */
    bool ok = peak1 > peak2 + 300000 && peak2 > 400000 && z1 >= 40 && z1 <= 60 && z2 >= 18 && z2 <= 32;
    if (ok)
        put_u("ch12=", 1);
    else
        hal_uart_puts(BOARD_SERIAL, "ERR cap\n");

    for (;;)
        hal_sleep_ms(20);
}
