/* Sets three voltages, one after the other, and says what current the shunts show in each phase, in mA. */
#include "say.h"

#include "hal_motor.h"

/* BEGIN: ms, by then a chip that trims its amplifiers has done so */
enum { BEGIN = 14, SAMPLES = 40, GAIN = 16, SHUNT_MOHM = 10 };

static volatile struct {
    uint32_t left, sum[3], low[3], high[3];
} seen;

static uint16_t duty[3];

static void step(void *context, const hal_motor_sample *now) {
    (void)context;
    hal_motor_duty(BOARD_DRIVE, duty[0], duty[1], duty[2]);
    if (!seen.left)
        return;
    for (int i = 0; i < 3; i++) {
        uint32_t x = now->current[i];
        seen.sum[i] += x;
        seen.low[i] = x < seen.low[i] ? x : seen.low[i];
        seen.high[i] = x > seen.high[i] ? x : seen.high[i];
    }
    seen.left--;
}

static void until(uint32_t ms) {
    while (hal_millis() < ms)
        hal_idle();
}

static void measure(uint32_t *mean) {
    for (int i = 0; i < 3; i++) {
        seen.sum[i] = seen.high[i] = 0;
        seen.low[i] = 65535;
    }
    seen.left = SAMPLES;
    while (seen.left)
        hal_idle();
    for (int i = 0; i < 3; i++)
        mean[i] = seen.sum[i] / SAMPLES;
}

int main(void) {
    say_begin();
    static const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 3,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V, BOARD_AMPS_W},
        .gain = GAIN,
        .trip = HAL_NO_PIN,
    };
    say("init");
    say_number(hal_motor_init(BOARD_DRIVE, &setup, step, NULL));
    say("\n");
    uint32_t none[3], now[3];
    until(BEGIN + 1);
    measure(none);
    say("none");
    for (int i = 0; i < 3; i++)
        say_number((int32_t)none[i]);
    say("\n");
    static const uint16_t duties[3][3] = {{36700, 30800, 30800}, {26000, 39000, 32000}, {3277, 16384, 22938}};
    for (int k = 0; k < 3; k++) {
        for (int i = 0; i < 3; i++)
            duty[i] = duties[k][i];
        hal_motor_on(BOARD_DRIVE, true);
        until(BEGIN + 6 * (uint32_t)k + 6);
        measure(now);
        say("mA");
        for (int i = 0; i < 3; i++) /* 3.3 V are 65535; the resistors of the offset take 1/48 of the shunt's voltage */
            say_number((int32_t)((int64_t)((int32_t)none[i] - (int32_t)now[i]) * 3300000 * 48 / 47 / 65535 / GAIN /
                                 SHUNT_MOHM));
        say(" within");
        for (int i = 0; i < 3; i++)
            say_number((int32_t)(seen.high[i] - seen.low[i]));
        say("\n");
    }
    rest();
}
