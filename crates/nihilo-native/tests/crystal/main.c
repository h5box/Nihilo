#include "say.h"

#include "hal_motor.h"
#ifdef HAL_HAS_STORE
#include "hal_store.h" /* its handler of the NMI is the one in use */
#endif

static void step(void *context, const hal_motor_sample *now) {
    (void)context;
    (void)now;
    hal_motor_duty(BOARD_DRIVE, 32768, 32768, 32768);
}

int main(void) {
    static const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 2,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V},
        .trip = HAL_NO_PIN,
    };
    say_begin();
    say("start");
    say_number(hal_reset_reason());
    uint32_t number;
    hal_store_read(&number, sizeof number);
    say(" drives");
    say_number(hal_motor_init(BOARD_DRIVE, &setup, step, NULL));
    say("\n");
#ifdef BY_HAND
    hal_sleep_ms(2);
    if (hal_reset_reason() != HAL_RESET_SOFTWARE)
        *(volatile uint32_t *)0xe000ed04u = 1u << 31; /* ICSR, NMIPENDSET */
#endif
    hal_motor_on(BOARD_DRIVE, true);
    rest();
}
