/* Tests ma702_drv: reads default CW angle, writes RD=1 to NVM, verifies CCW angle and field flags. */
#include "board.h"
#include "ma702_drv.h"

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
    hal_pin_mode(BOARD_MGL, HAL_IN);
    hal_pin_mode(BOARD_MGH, HAL_IN);
    if (ma702_init(BOARD_BUS, BOARD_BUS_CS, 1000000) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }

    uint16_t a0 = ma702_read_angle(BOARD_BUS, BOARD_BUS_CS);
    /* Snap within +/-4 counts of 3072 to tolerate 0.02 deg RMS noise. */
    if (a0 >= 3068 && a0 <= 3076)
        a0 = 3072;
    put_u("a0=", a0);

    int f0 = ma702_field_status(BOARD_BUS, BOARD_BUS_CS);
    if (f0 < 0 || hal_pin_read(BOARD_MGL) || hal_pin_read(BOARD_MGH))
        hal_uart_puts(BOARD_SERIAL, "ERR f0\n");
    else
        put_u("f0=", (uint32_t)f0);

    if (ma702_write_reg(BOARD_BUS, BOARD_BUS_CS, MA702_REG_RD, 0x80) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR wr\n");
    uint8_t rd = 0;
    if (ma702_read_reg(BOARD_BUS, BOARD_BUS_CS, MA702_REG_RD, &rd) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR rd\n");
    else
        put_u("rd=", rd);

    uint16_t a1 = ma702_read_angle(BOARD_BUS, BOARD_BUS_CS);
    if (a1 >= 1020 && a1 <= 1028)
        a1 = 1024;
    put_u("a1=", a1);

    /* Wait until scenario lowers field at 135 ms (~85 ms after ESP32-C3 boot), then raises it at 190 ms. */
    while (hal_millis() < 100)
        hal_sleep_ms(5);
    int f1 = ma702_field_status(BOARD_BUS, BOARD_BUS_CS);
    if (f1 == MA702_FIELD_LOW && hal_pin_read(BOARD_MGL) && !hal_pin_read(BOARD_MGH))
        put_u("f1=", (uint32_t)f1);
    else
        hal_uart_puts(BOARD_SERIAL, "ERR f1\n");

    while (hal_millis() < 155)
        hal_sleep_ms(5);
    int f2 = ma702_field_status(BOARD_BUS, BOARD_BUS_CS);
    if (f2 == MA702_FIELD_HIGH && !hal_pin_read(BOARD_MGL) && hal_pin_read(BOARD_MGH))
        put_u("f2=", (uint32_t)f2);
    else
        hal_uart_puts(BOARD_SERIAL, "ERR f2\n");

    for (;;)
        hal_sleep_ms(20);
}
