/* The drive of the blower: what stands between the wires of the handle and the motor.
 *
 * period() runs in the interrupt of the converters, 30000 times a second, and is the only place that touches the
 * bridge; what it does stands in drive.c. main() reads the wires and the thermistor and tells how things are. */
#include "board.h"
#include "drive.h"
#include "hal_motor.h"
#include "motor_heat.h"
#include "phases.h"

/* The transistors switch so often. 40000 cost the board 0.3 W more; at 24000 the current of a rotor that is caught at
 * full speed comes close to the limit, and the field turns once in eight periods. */
#define HERTZ 30000
/* The gate driver waits for a gate to be low and 100 ns more (DRV8323H, 8.3.1.4.3); with a pause in its inputs that is
 * as long as both together, some 200 ns, the pulses at the motor are those that were asked for. */
#define DEAD_NS 200

/* The amplifiers of the gate driver: GAIN at ground is 5 V/V, around half of the supply. */
#define GAIN 5
#define SHUNT_OHMS 2e-3f
#define VDD 3.3f
#define AMPS_FULL (VDD / (GAIN * SHUNT_OHMS))
#define VOLTS_FULL (VDD * (float)(BOARD_RV1_OHMS + BOARD_RV2_OHMS) / (float)BOARD_RV2_OHMS)

/* Thermistor beside the transistors: 10 kohm at 25 C against 10 kohm to the supply, B 3380 K. */
#define NTC_KELVIN 298.15f
#define NTC_BETA 3380.0f
/* C: less from here on, and nothing from there on. Below that it may start again. */
#define WARM 90.0f
#define HOT 105.0f
#define COOLED 95.0f

/* ms: how often it tells how things are, and how long it goes on without a command. A command comes every 100 ms at
 * least, and 300 ms after the last one nothing may push the fan any more. */
#define TELLS 50
#define PATIENCE 250

static const drive_config CONFIG = {
    .hertz = HERTZ,
    .dead_s = DEAD_NS * 1e-9f,
    /* Leaves 1.75 us for the lower transistor, half of them before the sample; the amplifiers settle within 0.15 us
     * (DRV8323H, 7.5). */
    .duty_most = 0.9475f,
    /* The middle of the pulses starts both converters. Their clock is that of the core, 180 MHz, by 6: 30 MHz. After at
     * most 3 clocks they sample for 13.5 and convert for 12.5; the second one has C first and then B. So C and A have
     * been seen 0.55 us after the middle, and B 3 + 26 + 13.5 clocks after it: 1.42 us. The driver of the converters
     * says so (stm32_motor.h of the AT32M412), and test/chip.c asks it. phases.h says why there is more room behind B.
     */
    .third_s = THIRD_SEEN_S + THIRD_ROOM_S,
    /* The motor and what turns with it: packages/my/motor and packages/my/fan say where the numbers come from. */
    .poles = 7,
    .flux = 3.083e-4f,
    .ohms = 0.029f, /* 25 mohm of a phase, 1.9 of a transistor and 2 of a shunt */
    .henries = 5e-6f,
    .inertia = 4.14e-6f,
    .amps_most = 30,
    .amps_long = 15,
    .amps_trip = 42,
    /* Of 3 ohm across an upper transistor the shunt sees 3.1 A with empty cells. A sound board stays below 2.4 A:
     * amplifiers and shunts that do not agree by 4 % make 1.1 A while something holds the rotor, and the drift of the
     * three amplifiers 1.2 A over 80 K (DRV8323, SLVSDJ3D, 7.5: 10 uV/K, typical). Only the drift within one run
     * counts, for `period` learns the zeros anew whenever the bridge rests. */
    .amps_astray = 2.5f,
    .astray_s = 0.01f,
    .amps_push = 12,
    /* 10 A would bring 26 400 turns from 11.1 V instead of 25 200, and 0.6 W more into the board. */
    .amps_weak = 5,
    /* What the cells and the switch in the handle bear: 12 A for good and 18 A for a second. */
    .supply_long = 12,
    .supply_most = 18,
    .supply_s = 1,
    /* While the program asks for no current the drive reads less than 0.1 A here, whatever its amplifiers are off: a
     * current that stands still and a field that turns make no power. */
    .supply_back = 1,
    /* At the board. Cells that stand at 9.0 V are empty; the divider and the supply of the converter are off by 2 % at
     * the most, and so it stops at 8.8. */
    .volts_full = 9.6f,
    .volts_least = 8.8f,
    .pack_ohms = 0.07f,
    .volts_trip = 15,
    .volts_jump = 2,
    .rpm_least = 3000,
    /* `v 30000` means as fast as it may, and that is what the wheel bears: its stress grows with the square of the
     * speed. All speeds are as good as the clock of the chip, -2 to 1.5 % (AT32M412 datasheet 2.03, table 30). */
    .rpm_most = 26400,
    .rpm_fault = 28000,
    .fault_s = 0.02f,
    .ramp = 4000,
};

/* Periods without a pulse after which the amplifiers show their zero: the gate driver wakes up within 1 ms. The zero is
 * learned by this share in each period from then on, so that of the 2 A that it may be wrong (4 mV, DRV8323, SLVSDJ3D,
 * 7.5) some 30 mA are left after the 6 ms that the drive waits before each start. */
#define SETTLED 45
#define LEARNS (1.0f / 32)

static drive motor;
/* Codes of the three currents without one, in the order of the setup: learned while the bridge rests, when it does not
 * matter which one is seen last. */
static float zero[3];
static volatile uint32_t periods;

#pragma clang section text = ".ramcode"
static void period(void *context, const hal_motor_sample *now) {
    static bool on;
    drive_sample s = {.volts = (float)now->input[0] * (VOLTS_FULL / 65535.0f)};
    float duty[3];
    (void)context;
    /* The amplifier turns the voltage round: a current into the motor, up from ground through the shunt, lifts it. */
    if (on)
        for (int i = 0; i < 3; i++)
            s.amps[i] = ((float)now->current[PHASE[i]] - zero[PHASE[i]]) * (AMPS_FULL / 65535.0f);
    const bool stays = drive_step(&motor, &s, duty);
    uint16_t share[3];
    for (int i = 0; i < 3; i++)
        share[PHASE[i]] = (uint16_t)(duty[i] * 65535.0f);
    hal_motor_duty(BOARD_DRIVE, share[0], share[1], share[2]);
    if (stays != on)
        hal_motor_on(BOARD_DRIVE, stays);

    /* From here on there is time. */
    if (!on && motor.since > SETTLED)
        for (int i = 0; i < 3; i++)
            zero[i] += ((float)now->current[i] - zero[i]) * LEARNS;
    /* The gate driver has seen too much voltage across a transistor, or has no supply for the gates, and has let go. */
    if (on && !hal_pin_read(BOARD_FAULT))
        drive_trip(&motor);
    /* The line HOLD has taken the pulses and the gate driver away. */
    if (hal_motor_tripped(BOARD_DRIVE)) {
        drive_let_go(&motor);
        hal_motor_clear(BOARD_DRIVE);
    }
    on = drive_think(&motor) && stays;
    if (stays && !on)
        hal_motor_on(BOARD_DRIVE, false);
    periods++;
}
#pragma clang section text = ""

/* ------------------------------------------------------------------- warmth */

/* ln(x) for x > 0, good to 1e-4 between 0.03 and 30. */
static float ln(float x) {
    float whole = 0;
    while (x > 1.5f) {
        x *= 0.5f;
        whole += 0.69314718f;
    }
    while (x < 0.75f) {
        x *= 2;
        whole -= 0.69314718f;
    }
    const float y = (x - 1) / (x + 1), z = y * y;
    return whole + 2 * y * (1 + z * (1.0f / 3 + z * (1.0f / 5 + z * (1.0f / 7))));
}

/* A wire that is off or shorted reads as colder than it can be or hotter than it bears. */
static float celsius(uint16_t code) {
    const float share = (float)code / 65535.0f;
    if (share > 0.99f || share < 0.005f)
        return 200;
    return 1 / (1 / NTC_KELVIN + ln(share / (1 - share)) / NTC_BETA) - 273.15f;
}

static float warmth = 25; /* C, at the thermistor */
static motor_heat bell;

static void feel(float seconds) {
    static bool felt;
    static uint32_t starts;
    const float now = celsius(hal_adc_read(BOARD_WARMTH));
    warmth += (now - warmth) * (felt ? 0.1f : 1);
    felt = true;
    motor.share = foc_clamp(1 - 0.8f * (warmth - WARM) / (HOT - WARM), 0.2f, 1);
    if (warmth > HOT)
        motor.refused = DRIVE_HOT;
    else if (warmth < COOLED)
        motor.refused = DRIVE_GOOD;

    if (starts != motor.starts) {
        starts = motor.starts;
        motor_heat_starts(&bell, motor.felt_ohms ? motor.ohms : 0, warmth);
    }
    motor_heat_step(&bell, motor.told_square, motor.told_speed / CONFIG.poles, seconds);
    drive_no_faster(&motor, motor_heat_allows(&bell, warmth));
}

/* -------------------------------------------------------------------- wires */

static uint32_t heard; /* ms, when the last command came */

/* `v 12000`; whatever else comes is left alone. */
static void hear(uint32_t now) {
    static char line[12];
    static uint32_t length;
    for (int c; (c = hal_uart_get(BOARD_HANDLE)) >= 0;) {
        if (c != '\n' && c != '\r') {
            line[length < sizeof line ? length : sizeof line - 1] = (char)c;
            length += length < sizeof line;
            continue;
        }
        uint32_t rpm = 0, i = 2;
        while (i < length && line[i] >= '0' && line[i] <= '9' && rpm < 100000)
            rpm = 10 * rpm + (uint32_t)(line[i++] - '0');
        if (length > 2 && length < sizeof line && line[0] == 'v' && line[1] == ' ' && i == length) {
            drive_wants(&motor, (float)rpm);
            heard = now;
        }
        length = 0;
    }
}

static char *digits(char *to, uint32_t n) {
    char all[10];
    int k = 0;
    do
        all[k++] = (char)('0' + n % 10);
    while (n /= 10);
    while (k)
        *to++ = all[--k];
    return to;
}

static char *words(char *to, const char *text) {
    while (*text)
        *to++ = *text++;
    return to;
}

/* Two places behind the point. */
static char *cents(char *to, float x) {
    const uint32_t n = (uint32_t)(foc_clamp(x, 0, 1000) * 100 + 0.5f);
    to = digits(to, n / 100);
    *to++ = '.';
    *to++ = (char)('0' + n / 10 % 10);
    *to++ = (char)('0' + n % 10);
    return to;
}

/* s 11987 a 2.31 v 11.42 t 41 e 0 m 87: `m` is how warm the motor is by counting */
static void tell(void) {
    char line[48], *to = line;
    to = digits(words(to, "s "), (uint32_t)(drive_rpm(&motor) + 0.5f));
    to = cents(words(to, " a "), motor.told_amps);
    to = cents(words(to, " v "), motor.told_volts);
    to = words(to, " t ");
    if (warmth < 0)
        *to++ = '-';
    to = digits(to, (uint32_t)(foc_abs(warmth) + 0.5f));
    *to++ = ' ';
    *to++ = 'e';
    *to++ = ' ';
    *to++ = (char)('0' + motor.error);
    to = digits(words(to, " m "), (uint32_t)(foc_clamp(warmth + bell.above, 0, 999) + 0.5f));
    *to++ = '\n';
    hal_uart_write(BOARD_HANDLE, line, (size_t)(to - line));
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_FAULT, HAL_IN);
    hal_uart_init(BOARD_HANDLE, 115200);

    drive_init(&motor, &CONFIG);
    for (int i = 0; i < 3; i++)
        zero[i] = 32768;
    const hal_motor_setup setup = {
        .pwm_hertz = HERTZ,
        .dead_time_ns = DEAD_NS,
        .currents = 3,
        .inputs = 1,
        /* The first channel of the timer drives C; phases.h says which phase of the drive that is. */
        .current = {BOARD_AMPS_C, BOARD_AMPS_B, BOARD_AMPS_A},
        .input = {BOARD_SUPPLY},
        /* The handle pulls this line up, and with it the gate driver's ENABLE. Low, or broken, it is a stop. */
        .trip = BOARD_HOLD,
        .trip_high = false,
    };
    while (hal_motor_init(BOARD_DRIVE, &setup, period, 0) != HAL_OK)
        hal_sleep_ms(100);
    hal_watchdog_start(50);

    uint32_t felt = 0, told = 0, seen = 0;
    for (;;) {
        hal_idle();
        const uint32_t now = hal_millis();
        hear(now);
        if (now - heard > PATIENCE)
            drive_stop(&motor);
        if (now - felt >= 5) {
            feel((float)(now - felt) * 1e-3f);
            felt = now;
            /* Both halves have to be at work. */
            if (periods != seen)
                hal_watchdog_feed();
            seen = periods;
        }
        /* Whatever happens, also without a command and with an error: by this the handle knows whether we have a
         * supply. */
        if (now - told >= TELLS) {
            told = now;
            tell();
        }
    }
}
