/* hal_pulses(), lamps, and an interrupt that takes its time. */
#include "board.h"
#include "hal.h"
#include "hal_timer.h"
#include "ws2812b.h"

static void tell(const char *what, bool right) {
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, right ? " right\r\n" : " wrong\r\n");
}

/* What measures the driver, or runs while it is in a hurry, does not wait for the flash. */
HAL_IN_RAM static void busy(void *context) {
    hal_delay_us(*(uint32_t *)context);
}

static uint8_t bytes[100];
HAL_IN_RAM static uint8_t count(void *state) {
    return (uint8_t)(*(uint32_t *)state)++;
}

/* The time of a train on the lamps' wire, which is right to 5 us */
HAL_IN_RAM static bool lasts(size_t n, uint32_t period) {
    uint32_t from = hal_micros(), whole = (uint32_t)n * 8 * period / 1000;
    int e = hal_pulses(BOARD_STRIP, bytes, n, 350, 650, period);
    uint32_t took = hal_micros() - from;
    return !e && took >= whole && took < whole + 90;
}

int main(void) {
    static const ws2812b_color colors[] = {{255, 128, 1}, {0, 64, 192}};
    static const uint8_t few[] = {0xa1}, two[] = {0x40};
    uint32_t state = 0, us;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pwm_set(BOARD_OTHER, 1000, 500);

    bool good = hal_pulses(BOARD_PROBE, few, 1, 350, 650, 799) == HAL_ERANGE;
    good = good && hal_pulses(BOARD_PROBE, few, 1, 140, 650, 1300) == HAL_ERANGE;
    good = good && hal_pulses(BOARD_PROBE, few, 1, 350, 1200, 1300) == HAL_ERANGE;
    good = good && hal_pulses(BOARD_PROBE, few, 1, 350, 1301, 1300) == HAL_ERANGE;
    good = good && hal_pulses(BOARD_PROBE, few, 1, 350, 650, 100000001) == HAL_ERANGE;
    tell("range", good);

    /* For the scope */
    good = !hal_pulses(BOARD_PROBE, few, 0, 350, 650, 1300) && !hal_pulses(BOARD_PROBE, few, 1, 350, 650, 1300);
    good = good && !hal_pulses(BOARD_PROBE, two, 1, 0, 800, 800) &&
           !hal_pulses(BOARD_PROBE, two, 1, 1000000, 2000000, 5000000);
    tell("shapes", good);

    good = true;
    for (size_t n = 23; n < 27; n++)
        good = good && lasts(n, 1300);
    tell("lengths", good && lasts(48, 1300) && lasts(100, 1300));

    /* Every 2 ms something takes 200 us, and then 300. */
    us = 200;
    hal_every(500, busy, &us);
    tell("patient", !hal_pulses_from(BOARD_STRIP, count, &state, 5000, 350, 650, 1300) && state == 5000);
    us = 300;
    tell("late", hal_pulses_from(BOARD_STRIP, count, &state, 5000, 350, 650, 1300) == HAL_ELATE);
    hal_every(0, 0, 0);

    hal_delay_us(400);
    tell("lamps", !ws2812b_show(BOARD_STRIP, colors, 2, 255));
    hal_uart_puts(BOARD_SERIAL, "done\r\n");
    for (;;)
        hal_idle();
}
