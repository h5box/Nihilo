/* Prints the mean of 16 results of the converter as grams: 716 counts are one. */
#include "board.h"
#include "cs1237_drv.h"
#include "hal.h"

static void number(int32_t v) {
    char out[16];
    int n = sizeof out;
    uint32_t u = v < 0 ? -(uint32_t)v : (uint32_t)v;
    out[--n] = '\n';
    do {
        out[--n] = (char)('0' + u % 10);
        u /= 10;
    } while (u);
    if (v < 0)
        out[--n] = '-';
    hal_uart_write(BOARD_SERIAL, out + n, sizeof out - n);
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    cs1237 chip;
    cs1237_init(&chip, BOARD_SCLK, BOARD_DOUT);
    cs1237_set(&chip, CS1237_40_SPS, CS1237_X128);
    int32_t sum = 0;
    int n = 0;
    for (;;) {
        int32_t r;
        if (cs1237_ready(&chip) && cs1237_read(&chip, &r) == HAL_OK) {
            sum += r / 16;
            if (++n == 16) {
                number(sum / 716);
                sum = 0;
                n = 0;
            }
        }
        hal_idle();
    }
}
