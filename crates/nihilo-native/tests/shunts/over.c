/* What watches the currents: says which can be watched, and then what happens. */
#include "say.h"

#include "hal_motor.h"

enum { GAIN = 16 };

static void step(void *context, const hal_motor_sample *now) {
    (void)context, (void)now;
}

static int begins(uint8_t over, float volts) {
    const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 3,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V, BOARD_AMPS_W},
        .gain = GAIN,
        .trip = HAL_NO_PIN,
        .over = over,
        .over_volts = volts,
    };
    return hal_motor_init(BOARD_DRIVE, &setup, step, NULL);
}

int main(void) {
    say_begin();
    say("all");
    say_number(begins(7, LIMIT));
    say("\ntoo much");
    say_number(begins(WATCHED, 4)); /* more than the supply */
    say("\nwatched");
    say_number(begins(WATCHED, LIMIT));
    say("\n");
    hal_motor_duty(BOARD_DRIVE, 40000, 32000, 25000);
    for (;;) {
        hal_motor_on(BOARD_DRIVE, true);
        say("runs");
        say_number(!hal_motor_tripped(BOARD_DRIVE));
        say("\n");
        while (!hal_motor_tripped(BOARD_DRIVE))
            hal_idle();
        say("tripped\n");
        hal_motor_on(BOARD_DRIVE, true); /* does nothing */
        hal_delay_us(1000);
        hal_motor_clear(BOARD_DRIVE);
    }
}
