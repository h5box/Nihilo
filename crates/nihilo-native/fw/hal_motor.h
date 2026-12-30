/* hal_motor.h - three half bridges, in step with the converter that measures their currents.
 *
 * `mcu.bridge(drive)` becomes BOARD_DRIVE, made by HAL_BRIDGE(uh, ul, vh, vl, wh, wl, unit): the
 * upper and the lower transistor of u, v and w, each of which conducts while its output is high.
 * The pulses are centre aligned; in every period T
 *
 *   0    is the middle of the pulses of the upper transistors. Duties said since the last time take
 *        effect, all three together.
 *   T/2  is the middle of the time in which all lower transistors conduct. The currents are sampled
 *        from here on, as many at once as the chip has converters, then the further inputs. As soon
 *        as all are converted the callback comes.
 *   T    begins the next one. Duties that the callback said in time count from here on, half a
 *        period after the currents they follow from; later ones count from 2 T.
 *
 * With a `gain` the converter gets the voltage between the pin and ground so many times larger. An amplifier
 * knows nothing below ground, so a shunt that carries current both ways needs an offset: with a resistor r
 * from the shunt to the pin and R from the pin to the supply, no current at all converts to gain * r / (r + R)
 * of full scale. Aim at one half, and measure it while the bridge is off.
 *
 * With a duty d the lower transistor has conducted for (1 - d) T / 2 when its shunt is sampled. If
 * the amplifier takes longer to settle the number is wrong: stay below that duty, or use that the
 * three currents add up to zero.
 *
 * `over` names currents, bit i for current[i], that the comparators of the chip watch all the time, not only when
 * they are sampled: when the voltage at such a pin rises `over_volts` above what hal_motor_init() found there, with
 * the bridge off and before any gain, all six go off as if the trip input had tripped. That takes about a
 * microsecond and no core. hal_mcu.h says which pins a chip can watch, and how finely. If it cannot watch all
 * that are named, or not at so many volts, hal_motor_init() returns HAL_ERANGE; it never watches fewer. Only a rise
 * trips: what flows through a shunt from the transistor to ground. So a short circuit from the supply to a phase, or
 * from one phase to another, is seen in the shunt where it leaves; one from a phase to ground passes by all of them.
 */
#ifndef HAL_MOTOR_H
#define HAL_MOTOR_H

#include "hal.h"
#ifndef HAL_HAS_MOTOR
#error "this chip has no motor timer"
#endif

typedef struct hal_motor_setup {
    uint32_t pwm_hertz;    /* 1 / T */
    uint32_t dead_time_ns; /* neither of a phase conducts when they take turns; rounded up */
    uint8_t currents;      /* 2, those of u and v, or 3 */
    uint8_t inputs;        /* 0..4 further ones: supply, temperature, .. */
    hal_adc current[3];
    uint8_t gain;     /* 2, 4, 8, 16, 32 or 64: the chip's own amplifiers before the converters, see below; else 0 */
    hal_adc input[4]; /* hal_adc_read() still works in main() for what is not named here */
    hal_pin trip;     /* HAL_NO_PIN if there is none */
    bool trip_high;   /* the level at which it trips */
    uint8_t over;     /* currents that trip as well, see above; 0 for none */
    float over_volts; /* at the pin: amperes times ohms of the shunt, less what its resistors take */
} hal_motor_setup;

typedef struct hal_motor_sample {
    uint16_t current[3], input[4]; /* 65535 is full scale, as for hal_adc_read() */
    uint16_t missed;               /* periods left out before this one: the callback took too long */
    bool late; /* the last callback said its duties after T, so they count a period later than they were meant to */
} hal_motor_sample;

/* Starts the beat with the bridge off and duties of 0. step(context, ..) comes once per period,
 * from the interrupt of highest priority, also while the bridge is off: no current flows then, and
 * the offsets of the amplifiers can be measured. HAL_ERANGE: not with these pins, inputs or
 * numbers, and nothing has started. */
int hal_motor_init(hal_motor motor, const hal_motor_setup *setup,
                   void (*step)(void *context, const hal_motor_sample *now), void *context);
/* Share of the period in which the upper transistor conducts, 0 for never and 65535 for always. The
 * lower one has the rest. */
void hal_motor_duty(hal_motor motor, uint16_t u, uint16_t v, uint16_t w);
/* On: the pulses begin within a period; no effect while tripped. Off: all six are low at once,
 * wherever the period is. The motor then coasts, and its current returns to the supply through the
 * diodes of the transistors. */
void hal_motor_on(hal_motor motor, bool on);

/* The trip input switches all six off within a microsecond, without the core; the callback goes on.
 * They stay off until hal_motor_clear(), which does nothing while the input still trips, and then
 * hal_motor_on(). The currents of `over` do the same. */
bool hal_motor_tripped(hal_motor motor);
void hal_motor_clear(hal_motor motor);

#endif
