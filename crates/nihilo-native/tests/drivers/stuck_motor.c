/* The first life ends in step(), which never returns: more samples have come when the watchdog bites. */
#include "say.h"

#include "hal_motor.h"

static volatile uint32_t beats;

static void step(void *context, const hal_motor_sample *now) {
    (void)now;
    if (context && beats == 20) {
        for (;;) {
        }
    }
    beats++;
}

int main(void) {
    say_begin();
    bool again = hal_reset_reason() == HAL_RESET_WATCHDOG;
    say("start");
    say_number(hal_reset_reason());
    say("\n");
    if (!again)
        hal_watchdog_start(50);
    static const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 2,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V},
        .trip = BOARD_TRIP,
    };
    say("init");
    say_number(hal_motor_init(BOARD_DRIVE, &setup, step, again ? NULL : (void *)&beats));
    say("\n");
    uint32_t before = beats;
    hal_delay_us(10000);
    say_within("beats", beats - before, again ? 199 : 1, again ? 201 : 20);
    rest();
}
