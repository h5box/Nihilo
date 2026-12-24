#include "say.h"

#include "hal_motor.h"

static struct {
    volatile uint32_t beats, missed;
    volatile uint32_t u, v;
} seen;

static void step(void *context, const hal_motor_sample *now) {
    (void)context;
    seen.beats++;
    seen.missed += now->missed;
    seen.u = now->current[0];
    seen.v = now->current[1];
    hal_motor_duty(BOARD_DRIVE, 16384, 32768, 49152);
}

static void until(uint32_t ms) {
    while (hal_millis() < ms)
        hal_idle();
}

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_STOP, HAL_OUT);
    hal_pin_write(BOARD_STOP, true);
    static const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 2,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V},
        .trip = BOARD_TRIP,
    };
    say("init");
    say_number(hal_motor_init(BOARD_DRIVE, &setup, step, NULL));
    say("\n");
    until(10);
    say_within("off", seen.u + seen.v, 0, 200);
    hal_motor_on(BOARD_DRIVE, true);
    uint32_t from = hal_millis(), before = seen.beats;
    until(40);
    say_within("beats", (seen.beats - before) / (hal_millis() - from), 19, 21);
    say_within("u", seen.u, 15000, 16500);
    say_within("v", seen.v, 31300, 32900);
    hal_pin_write(BOARD_STOP, false);
    hal_delay_us(5);
    say("tripped");
    say_number(hal_motor_tripped(BOARD_DRIVE));
    say("\nheld");
    hal_motor_clear(BOARD_DRIVE); /* while the input still trips */
    say_number(hal_motor_tripped(BOARD_DRIVE));
    say("\n");
    hal_motor_on(BOARD_DRIVE, true);
    until(60);
    hal_pin_write(BOARD_STOP, true);
    hal_delay_us(5);
    hal_motor_on(BOARD_DRIVE, true); /* without hal_motor_clear() */
    say("refused");
    say_number(hal_motor_tripped(BOARD_DRIVE));
    say("\n");
    hal_motor_clear(BOARD_DRIVE);
    say("cleared");
    say_number(hal_motor_tripped(BOARD_DRIVE));
    say("\n");
    hal_motor_on(BOARD_DRIVE, true);
    until(95);
    hal_motor_on(BOARD_DRIVE, false);
    say("missed");
    say_number((int32_t)seen.missed);
    say("\n");
    rest();
}
