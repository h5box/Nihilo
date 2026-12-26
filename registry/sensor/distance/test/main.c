/* Says both distances ten times in a second, in centimetres. */
#include "board.h"
#include "gp2y0a21_drv.h"
#include "hcsr04_drv.h"

static void say(const char *who, uint32_t number) {
    char text[12];
    int n = sizeof text;
    text[--n] = 0;
    do
        text[--n] = (char)('0' + number % 10);
    while ((number /= 10) > 0);
    hal_uart_puts(BOARD_SERIAL, who);
    hal_uart_puts(BOARD_SERIAL, text + n);
    hal_uart_puts(BOARD_SERIAL, " cm\n");
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hcsr04_init(BOARD_TRIG, BOARD_ECHO);
    hal_sleep_ms(60);
    for (;;) {
        uint16_t mm = 0;
        int e = hcsr04_read(BOARD_TRIG, BOARD_ECHO, 14, &mm);
        if (e == HAL_OK)
            say("sound ", (mm + 5u) / 10);
        else
            hal_uart_puts(BOARD_SERIAL, e == HAL_ERANGE ? "sound none\n" : "ERR\n");
        /* Halved by two resistors. */
        say("light ", (gp2y0a21_mm((hal_adc_read(BOARD_HALF) * 6600u + 32768) / 65536) + 5u) / 10);
        hal_sleep_ms(70);
    }
}
