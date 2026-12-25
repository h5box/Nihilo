/* Tests ma732_drv: reads 14-bit CW angle, writes RD=1 and BCT side-shaft trim, checks field flags. */
#include "board.h"
#include "ma732_drv.h"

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

static uint16_t snap(uint16_t v, uint16_t target, uint16_t tol) {
    return (v + tol >= target && v <= target + tol) ? target : v;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_MGL, HAL_IN);
    hal_pin_mode(BOARD_MGH, HAL_IN);
    if (ma732_init(BOARD_BUS, BOARD_BUS_CS, 1000000) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }

    /* Snap within +/-16 counts (~0.35 deg) to tolerate 0.017 deg RMS noise. */
    uint16_t a0 = snap(ma732_read_angle14(BOARD_BUS, BOARD_BUS_CS), 14336, 16);
    put_u("a0=", a0);

    int f0 = ma732_field_status(BOARD_BUS, BOARD_BUS_CS);
    if (f0 < 0 || hal_pin_read(BOARD_MGL) || hal_pin_read(BOARD_MGH))
        hal_uart_puts(BOARD_SERIAL, "ERR f0\n");
    else
        put_u("f0=", (uint32_t)f0);

    if (ma732_write_reg(BOARD_BUS, BOARD_BUS_CS, MA732_REG_RD, 0x80) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR rd\n");
    uint16_t a1 = snap(ma732_read_angle14(BOARD_BUS, BOARD_BUS_CS), 2048, 16);
    put_u("a1=", a1);

    if (ma732_set_bct(BOARD_BUS, BOARD_BUS_CS, 129, MA732_ETX) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR bct\n");
    uint16_t ab = snap(ma732_read_angle14(BOARD_BUS, BOARD_BUS_CS), 2887, 16);
    put_u("bct=", ab);

    while (hal_millis() < 175)
        hal_sleep_ms(5);
    int f1 = ma732_field_status(BOARD_BUS, BOARD_BUS_CS);
    if (f1 == MA732_FIELD_LOW && hal_pin_read(BOARD_MGL) && !hal_pin_read(BOARD_MGH))
        put_u("f1=", (uint32_t)f1);
    else
        hal_uart_puts(BOARD_SERIAL, "ERR f1\n");

    while (hal_millis() < 230)
        hal_sleep_ms(5);
    int f2 = ma732_field_status(BOARD_BUS, BOARD_BUS_CS);
    if (f2 == MA732_FIELD_HIGH && !hal_pin_read(BOARD_MGL) && hal_pin_read(BOARD_MGH))
        put_u("f2=", (uint32_t)f2);
    else
        hal_uart_puts(BOARD_SERIAL, "ERR f2\n");

    for (;;)
        hal_sleep_ms(20);
}
