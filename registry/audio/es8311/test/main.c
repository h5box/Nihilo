/* Verifies es8311_drv I2C init, chip ID readout, PGA gain setting, and 24-bit I2S recording. */
#include "board.h"
#include "es8311_drv.h"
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
    if (es8311_read_id(BOARD_BUS, ES8311_ADDR_LOW, &id) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR id\n");
        for (;;)
            hal_sleep_ms(20);
    }
    put_u("id=", id);

    if (es8311_init(BOARD_BUS, ES8311_ADDR_LOW) != HAL_OK ||
        es8311_set_mic_gain_db(BOARD_BUS, ES8311_ADDR_LOW, 12) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(20);
    }

    hal_i2s_init(BOARD_SOUND, 16000);
    int32_t peak = 0;
    uint32_t crossings = 0;
    bool pos = false;
    for (size_t got_total = 0; got_total < 800;) {
        size_t n = hal_i2s_record(BOARD_SOUND, frames, 64);
        for (size_t i = 0; i < n; i++) {
            int32_t s = frames[2 * i] >> 8;
            int32_t a = s < 0 ? -s : s;
            if (a > peak)
                peak = a;
            if (pos ? s < -50000 : s > 50000) {
                pos = !pos;
                if (pos)
                    crossings++;
            }
        }
        got_total += n;
        if (!n)
            hal_idle();
    }
    /* At 16 kHz over 800 frames (50 ms), a 1 kHz tone crosses zero ~50 times with peak ~1.67e6 (20% FS). */
    bool ok = peak > 1000000 && peak < 2500000 && crossings >= 40 && crossings <= 60;
    if (ok)
        put_u("tone=", 1);
    else
        hal_uart_puts(BOARD_SERIAL, "ERR tone\n");

    for (;;)
        hal_sleep_ms(20);
}
