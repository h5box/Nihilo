/* hal.h without its buses, hal_timer.h and hal_encoder.h, against what the headers promise. */
#include "program.h"

#include "hal_encoder.h"
#include "hal_timer.h"

#include <math.h>
#include <stm32_io.h>
#include <string.h>

#ifdef STM32G031
#define HERTZ 64e6
enum { READING = 40 }; /* cycles: several registers, and all again when a millisecond ends */
#define LOOKING 0.35e6 /* ps between two looks at the time */
#define PIN_NRST PIN_PF2
enum { PWM_PIN = PIN_PA7 };
#else
#define HERTZ 170e6
enum { READING = 25 };
#define LOOKING 0.1e6 /* ps between two looks at the time */
#define PIN_NRST PIN_PG10
enum { PWM_PIN = PIN_PA4 };
#endif
#define STEP (1e12 / HERTZ)

/* ------------------------------------------------------------------- time */

static void clocks(void) {
    program_start();
    CHECK_NEAR(rig_hertz(), HERTZ, 500);
    CHECK(hal_cycles_hertz() == HERTZ);
    uint32_t ms = hal_millis(), us = hal_micros(), cycles = hal_cycles();
    nh_time from = bench_now(b);
    uint32_t seed = 1;
    for (int i = 0; i < 300; i++) {
        program_runs(random_below(&seed, 100000000)); /* up to 0.1 ms */
        double gone = (double)(bench_now(b) - from) * 1e-12;
        CHECK_NEAR((double)(hal_micros() - us), gone * 1e6, 1.5);
        CHECK_NEAR((double)(hal_millis() - ms), gone * 1e3, 1.01);
        CHECK_NEAR((double)(hal_cycles() - cycles), gone * HERTZ, READING);
    }
}

/* Never backwards, not even around the end of a millisecond, where an interrupt changes it. */
static void time_goes_on(void) {
    program_start();
    uint32_t before = hal_micros();
    for (int i = 0; i < 3000; i++) {
        program_runs_to((bench_now(b) / NH_MS + (i % 50 == 0)) * NH_MS + (bench_now(b) % NH_MS));
        for (int k = 0; k < 5; k++) {
            uint32_t us = hal_micros();
            CHECK(us - before < 1100);
            before = us;
        }
        program_works(random_below(&(uint32_t){(uint32_t)i}, 999));
    }
}

/* Somebody keeps the handler away, each time a little longer than the last. */
static void late_ticks(void) {
    program_start();
    uint32_t us = hal_micros();
    nh_time from = bench_now(b);
    for (uint32_t i = 0; i < 90; i++) {
        program_runs_to(from + (i + 1) * NH_MS - 20 * NH_US);
        uint32_t old = io_irq_off();
        program_runs((20 + 10 * i) * NH_US);
        io_irq_restore(old);
    }
    CHECK_NEAR((double)(hal_micros() - us), (double)(bench_now(b) - from) * 1e-6, 1.5);
}

static void waits(void) {
    program_start();
    static const uint32_t us[] = {0, 1, 10, 777, 5000};
    for (int i = 0; i < 5; i++) {
        nh_time from = bench_now(b);
        hal_delay_us(us[i]);
        CHECK_NEAR((double)(bench_now(b) - from), us[i] * 1e6 + LOOKING / 2, LOOKING / 2 + 0.01e6);
    }
    static const uint32_t ms[] = {0, 1, 2, 20};
    for (int i = 0; i < 4; i++) {
        program_runs(321 * NH_US);
        nh_time from = bench_now(b);
        hal_sleep_ms(ms[i]);
        double took = (double)(bench_now(b) - from) * 1e-9;
        CHECK(took >= ms[i] && took <= ms[i] + 1.01);
    }
}

/* A beat of its own frequency, first after one period */
static int beats;
static nh_time beat_at[100];
static uint32_t beat_works;
static void beat(void *context) {
    CHECK(context == &beats);
    CHECK(beats < 100);
    beat_at[beats++] = bench_now(b);
    program_works(beat_works);
}
static void every(void) {
    static const uint32_t hertz[] = {1, 3, 100, 997, 1000, 10000, 48000, 85000};
    for (int i = 0; i < 8; i++) {
        program_start();
        beats = 0;
        beat_works = 0;
        nh_time from = bench_now(b), period = NH_S / hertz[i];
        CHECK(hal_every(hertz[i], beat, &beats) == HAL_OK);
        while (beats < 3)
            hal_idle();
        CHECK_NEAR((double)(beat_at[0] - from), (double)period, (double)period * 1e-3 + 1e6);
        CHECK_NEAR((double)(beat_at[2] - beat_at[1]), (double)period, (double)period * 1e-3 + 0.1e6);
        CHECK(hal_every(0, NULL, NULL) == HAL_OK);
        beats = 0;
        program_runs(2 * period < 10 * NH_MS ? 2 * period : 10 * NH_MS);
        CHECK(beats == 0);
        rig_end();
    }
}
static void late_beats_are_left_out(void) {
    program_start();
    CHECK(hal_every(200000000, beat, &beats) == HAL_ERANGE);
    beats = 0;
    beat_works = (uint32_t)(HERTZ / 10000 * 7 / 2); /* 3.5 periods of 0.1 ms */
    CHECK(hal_every(10000, beat, &beats) == HAL_OK);
    program_runs(4 * NH_MS);
    CHECK(beats == 10); /* every fourth */
    for (int i = 1; i < 10; i++)
        CHECK_NEAR((double)(beat_at[i] - beat_at[i - 1]), 0.4e9, 0.1e6);
}

/* A beat that is due while interrupts are off, as in the callback of a motor, does not outlive its end. */
static void a_beat_due_is_forgotten(void) {
    for (int again = 0; again < 2; again++) {
        program_start();
        beats = 0;
        beat_works = 0;
        CHECK(hal_every(10000, beat, &beats) == HAL_OK);
        program_runs(50 * NH_US);
        uint32_t old = io_irq_off();
        program_runs(100 * NH_US);
        CHECK(hal_every(again ? 1000 : 0, beat, &beats) == HAL_OK);
        nh_time from = bench_now(b);
        io_irq_restore(old);
        program_runs(1500 * NH_US);
        CHECK(beats == again);
        if (again)
            CHECK_NEAR((double)(beat_at[0] - from), 1e9, 1e6);
        rig_end();
    }
}

/* Main and an interrupt switch on clocks that stand in the same register: both run afterwards. */
static void drives_once(void *context) {
    (void)context;
    if (!beats++)
        hal_pwm_set((hal_pwm)HAL_PWM(PA7, TIM3, 2, 0), 20000, 500);
}
static void clocks_of_two(void) {
    int within = 0;
    for (int cycles = 0; cycles < 240; cycles += 3) {
        program_start();
        beats = 0;
        CHECK(hal_every(10000, drives_once, NULL) == HAL_OK);
        nh_time due = bench_now(b) + 100 * NH_US;
        program_runs_to(due - (nh_time)(cycles / 170e6 * 1e12));
        within += !beats;
        hal_uart_init((hal_uart)HAL_UART(PA2, PA3, USART2), 115200);
        within -= !beats;
        program_runs(200 * NH_US);
        CHECK(get(RCC_APB1ENR) & BIT(1));  /* TIM3 */
        CHECK(get(RCC_APB1ENR) & BIT(17)); /* USART2 */
        rig_end();
    }
    CHECK(within > 20); /* so often the beat came meanwhile */
}

/* ------------------------------------------------------------------- pins */

static void pins(void) {
    static const struct {
        hal_pin pin;
        int at;
#ifdef STM32G031
    } some[] = {{HAL_PA0, PIN_PA0}, {HAL_PB4, PIN_PB4},   {HAL_PB6, PIN_PB6},
                {HAL_PB8, PIN_PB8}, {HAL_PC14, PIN_PC14}, {HAL_PC6, PIN_PC6}};
    static const hal_pin jtag = HAL_NO_PIN;
#else
    } some[] = {{HAL_PA0, PIN_PA0},   {HAL_PB4, PIN_PB4},   {HAL_PB6, PIN_PB6},
                {HAL_PB15, PIN_PB15}, {HAL_PC13, PIN_PC13}, {HAL_PC15, PIN_PC15}};
    static const hal_pin jtag = HAL_PB4;
#endif
    for (int i = 0; i < 6; i++) {
        program_start();
        hal_pin pin = some[i].pin;
        int at = some[i].at;
        /* No resistor of USB-C at PB6; that at PB4 belongs to JTAG. */
        CHECK(bench_pulls(b, at) == (pin == jtag ? NH_HIGH : NH_Z) && bench_drives(b, at) == NH_Z);
        hal_pin_mode(pin, HAL_IN_PULLUP);
        CHECK(hal_pin_read(pin));
        bench_wire(b, at, NH_LOW);
        CHECK(!hal_pin_read(pin));
        bench_wire(b, at, NH_Z);
        hal_pin_mode(pin, HAL_IN_PULLDOWN);
        CHECK(!hal_pin_read(pin));
        bench_wire(b, at, NH_HIGH);
        CHECK(hal_pin_read(pin));
        bench_wire(b, at, NH_Z);
        hal_pin_mode(pin, HAL_IN);
        CHECK(bench_pulls(b, at) == NH_Z);
        hal_pin_write(pin, true); /* before it becomes an output: it begins with that */
        hal_pin_mode(pin, HAL_OUT);
        CHECK(bench_drives(b, at) == NH_HIGH && hal_pin_read(pin));
        hal_pin_write(pin, false);
        CHECK(bench_drives(b, at) == NH_LOW && !hal_pin_read(pin));
        hal_pin_mode(pin, HAL_OUT_OPEN_DRAIN);
        CHECK(bench_drives(b, at) == NH_LOW);
        hal_pin_write(pin, true);
        CHECK(bench_drives(b, at) == NH_Z);
        hal_pin_mode(pin, HAL_ANALOG);
        CHECK(bench_drives(b, at) == NH_Z && bench_pulls(b, at) == NH_Z);
        rig_end();
    }
}

/* ---------------------------------------------------------- pulse outputs */

static nh_time edge_after(int pin, bool high, nh_time from) {
    const bench_edge *list;
    int n = bench_edges(b, &list);
    for (int i = 0; i < n; i++)
        if (list[i].at > from && list[i].pin == pin && list[i].high == high)
            return list[i].at;
    return NH_NEVER;
}

/* Some of the outputs in package.nhl, all timers, all channels, complementary ones, too */
static const struct {
    hal_pwm out;
    int pin;
} outputs[] = {
#ifdef STM32G031
    {HAL_PWM(PA8, TIM1, 1, 0), PIN_PA8},  {HAL_PWM(PA7, TIM1, 1, 1), PIN_PA7},  {HAL_PWM(PA11, TIM1, 4, 0), PIN_PA11},
    {HAL_PWM(PB1, TIM1, 3, 1), PIN_PB1},  {HAL_PWM(PA5, TIM2, 1, 0), PIN_PA5},  {HAL_PWM(PA3, TIM2, 4, 0), PIN_PA3},
    {HAL_PWM(PA7, TIM3, 2, 0), PIN_PA7},  {HAL_PWM(PB0, TIM3, 3, 0), PIN_PB0},  {HAL_PWM(PB8, TIM16, 1, 0), PIN_PB8},
    {HAL_PWM(PB6, TIM16, 1, 1), PIN_PB6}, {HAL_PWM(PA7, TIM17, 1, 0), PIN_PA7}, {HAL_PWM(PB7, TIM17, 1, 1), PIN_PB7},
#else
    {HAL_PWM(PA8, TIM1, 1, 0), PIN_PA8},   {HAL_PWM(PB13, TIM1, 1, 1), PIN_PB13},
    {HAL_PWM(PA11, TIM1, 4, 0), PIN_PA11}, {HAL_PWM(PB15, TIM1, 3, 1), PIN_PB15},
    {HAL_PWM(PA5, TIM2, 1, 0), PIN_PA5},   {HAL_PWM(PB11, TIM2, 4, 0), PIN_PB11},
    {HAL_PWM(PA4, TIM3, 2, 0), PIN_PA4},   {HAL_PWM(PB0, TIM3, 3, 0), PIN_PB0},
    {HAL_PWM(PB7, TIM4, 2, 0), PIN_PB7},   {HAL_PWM(PB9, TIM8, 3, 0), PIN_PB9},
    {HAL_PWM(PB4, TIM8, 2, 1), PIN_PB4},   {HAL_PWM(PB14, TIM15, 1, 0), PIN_PB14},
    {HAL_PWM(PA3, TIM15, 2, 0), PIN_PA3},  {HAL_PWM(PA6, TIM16, 1, 0), PIN_PA6},
    {HAL_PWM(PB6, TIM16, 1, 1), PIN_PB6},  {HAL_PWM(PA7, TIM17, 1, 0), PIN_PA7},
#endif
};

static void shows(int pin, double hertz, double duty) {
    nh_time from = bench_now(b), period = (nh_time)(1e12 / hertz);
    program_runs(4 * period);
    double cycles = HERTZ / hertz, unit = (floor(cycles / 65536) + 1) * STEP;
    nh_time rise = edge_after(pin, true, from + period), fall = edge_after(pin, false, rise);
    nh_time next = edge_after(pin, true, rise);
    CHECK(next != NH_NEVER);
    CHECK_NEAR((double)(next - rise), 1e12 / hertz, 1.01 * unit);
    CHECK_NEAR((double)(fall - rise), duty * 1e12 / hertz, 1.51 * unit);
}

static void pulse_outputs(void) {
    static const uint32_t hertz[] = {50, 1000, 20000, 1000000};
    for (size_t i = 0; i < sizeof outputs / sizeof *outputs; i++) {
        program_start();
        for (int k = 0; k < 4; k++) {
            hal_pwm_set(outputs[i].out, hertz[k], 250);
            program_runs(k ? 21 * NH_MS : 0); /* the period before this one ends */
            shows(outputs[i].pin, hertz[k], 0.25);
        }
        hal_pwm_set(outputs[i].out, 1000000, 1000);
        program_runs(5 * NH_US);
        nh_time from = bench_now(b);
        program_runs(50 * NH_US);
        CHECK(bench_level(b, outputs[i].pin) && edge_after(outputs[i].pin, false, from) == NH_NEVER);
        hal_pwm_set(outputs[i].out, 0, 500);
        program_runs(5 * NH_US);
        from = bench_now(b);
        program_runs(50 * NH_US);
        CHECK(!bench_level(b, outputs[i].pin) && edge_after(outputs[i].pin, true, from) == NH_NEVER);
        rig_end();
    }
}

/* An output that is at rest first, by its duty or without any frequency, begins within a period of being asked
 * to. A counter that nobody has given a period goes to 2^32 on TIM2, for 25 s. */
static void rests_first(void) {
    static const uint32_t rests[] = {20000, 1000, 0};
    for (size_t i = 0; i < sizeof outputs / sizeof *outputs; i++)
        for (int k = 0; k < 3; k++) {
            program_start();
            hal_pwm_set(outputs[i].out, rests[k], 0);
            program_runs(5 * NH_MS);
            CHECK(bench_drives(b, outputs[i].pin) == NH_LOW);
            CHECK(edge_after(outputs[i].pin, true, 0) == NH_NEVER);
            nh_time asked = bench_now(b), before = rests[k] == 1000 ? NH_MS : 50 * NH_US;
            hal_pwm_set(outputs[i].out, 20000, 500);
            program_runs(before + 100 * NH_US);
            /* The driver itself takes some 170 cycles, a microsecond on the G4. */
            CHECK(edge_after(outputs[i].pin, true, asked) < asked + before + 170 * (nh_time)(1e12 / HERTZ));
            shows(outputs[i].pin, 20000, 0.5);
            rig_end();
        }
}

/* Two on one timer have the frequency of the last call, and each its own duty. */
static void shared_timer(void) {
    program_start();
    hal_pwm one = HAL_PWM(PB4, TIM3, 1, 0), two = HAL_PWM(PB5, TIM3, 2, 0);
    static const uint32_t hertz[] = {20000, 1000, 50, 20000};
    hal_pwm_set(one, 5000, 250);
    for (int i = 0; i < 4; i++) {
        hal_pwm_set(two, hertz[i], i & 1 ? 0 : 600);
        program_runs(25 * NH_MS);
        shows(PIN_PB4, hertz[i], 0.25);
        if (!(i & 1))
            shows(PIN_PB5, hertz[i], 0.6);
    }
}

/* Whenever the duty changes, every pulse has one of the two lengths and every period its own. */
static void no_broken_pulse(void) {
    program_start();
#ifdef STM32G031
    hal_pwm out = HAL_PWM(PA7, TIM3, 2, 0);
#else
    hal_pwm out = HAL_PWM(PA4, TIM3, 2, 0);
#endif
    hal_pwm_set(out, 20000, 300);
    uint32_t seed = 4;
    program_runs(110 * NH_US);
    for (int i = 0; i < 300; i++) {
        hal_pwm_set(out, 20000, i & 1 ? 300 : 600);
        program_runs(random_below(&seed, 120000000));
    }
    nh_time rise = edge_after(PWM_PIN, true, 0);
    for (int n = 0;; n++) {
        nh_time fall = edge_after(PWM_PIN, false, rise), next = edge_after(PWM_PIN, true, fall);
        if (next == NH_NEVER) {
            CHECK(n > 300);
            break;
        }
        CHECK_NEAR((double)(next - rise), 50e6, 10); /* cycles are whole femtoseconds */
        double length = (double)(fall - rise);
        CHECK(fabs(length - 15e6) < STEP || fabs(length - 30e6) < STEP);
        rise = next;
    }
}

/* ------------------------------------------------------------- converters */

static void converters(void) {
#define INPUT(pin, channel)                                                                                            \
    { HAL_ADC(pin, channel), PIN_##pin }
    static const struct {
        hal_adc in;
        int pin;
#ifdef STM32G031
    } inputs[] = {INPUT(PA0, 0), INPUT(PA1, 1), INPUT(PA2, 2), INPUT(PA3, 3),   INPUT(PA4, 4),
                  INPUT(PA5, 5), INPUT(PA6, 6), INPUT(PA7, 7), INPUT(PA11, 15), INPUT(PA12, 16),
                  INPUT(PB0, 8), INPUT(PB1, 9), INPUT(PB7, 11)};
#else
    } inputs[] = {INPUT(PA0, 1),   INPUT(PA1, 2),  INPUT(PA2, 3),   INPUT(PA3, 4),  INPUT(PA4, 17), INPUT(PA5, 13),
                  INPUT(PA6, 3),   INPUT(PA7, 4),  INPUT(PB0, 15),  INPUT(PB1, 12), INPUT(PB2, 12), INPUT(PB11, 14),
                  INPUT(PB12, 11), INPUT(PB14, 5), INPUT(PB15, 15), INPUT(PF0, 10), INPUT(PF1, 10)};
#endif
    int count = sizeof inputs / sizeof *inputs;
    program_start();
    for (int i = 0; i < count; i++)
        bench_volts(b, inputs[i].pin, 0.1 + 0.18 * i);
    for (int i = 0; i < count; i++)
        CHECK_NEAR(hal_adc_read(inputs[i].in), 65535 * (0.1 + 0.18 * i) / 3.3, 20);
    bench_volts(b, PIN_PA0, 3.3);
    CHECK(hal_adc_read(inputs[0].in) == 65535);
    bench_volts(b, PIN_PA0, 0);
    CHECK(hal_adc_read(inputs[0].in) == 0);
}

/* DS table 60: conversions have to follow each other within 1 ms, so the first after a pause does not count.
 * The STM32G031 can wake its converter with the start (RM0444 15.4.6). */
static nh_time a_reading(void) {
    nh_time from = bench_now(b);
    hal_adc_read((hal_adc)HAL_ADC(PA0, 1));
    return bench_now(b) - from;
}
static void after_a_pause(void) {
    program_start();
    a_reading();
#ifdef STM32G031
    double conversion = 0;
#else
    double conversion = 60 * 6 / 170e6 * 1e12;
#endif
    nh_time one = a_reading();
    for (int i = 0; i < 3; i++) {
        program_runs(1000 * NH_US);
        CHECK_NEAR((double)(a_reading() - one), conversion, 0.4e6);
        CHECK_NEAR((double)(a_reading() - one), 0, 0.1e6);
    }
}

/* RM 5.7.1: DBG_SWEN. Without it nobody could write this chip a second time. */
static void keeps_the_debugger(void) {
    program_start();
    CHECK(get(FLASH_ACR) & BIT(18));
}

static void supply(void) {
    static const double volts[] = {3.3, 3.0, 2.7, 3.6};
    for (int i = 0; i < 4; i++) {
        program_start();
#ifdef STM32G031
        static const int supplies[] = {PIN_VDD};
#else
        static const int supplies[] = {PIN_VDD, PIN_VDDA, PIN_VREF, PIN_VBAT};
#endif
        for (size_t k = 0; k < sizeof supplies / sizeof *supplies; k++)
            bench_volts(b, supplies[k], volts[i]);
        CHECK_NEAR(hal_supply_mv(), volts[i] * 1000, 3);
        rig_end();
    }
}

static bool stopped(void) {
    return !rig_runs();
}

static void reset_reasons(void) {
    program_start();
    CHECK(hal_reset_reason() == HAL_RESET_POWER);
    hal_init(); /* main() is entered after it ran, but many call it again */
    CHECK(hal_reset_reason() == HAL_RESET_POWER);
    bench_wire(b, PIN_NRST, NH_LOW);
    run_for(100 * NH_US);
    bench_wire(b, PIN_NRST, NH_Z);
    CHECK(run_until(rig_runs, 10 * NH_MS));
    hal_init();
    CHECK(hal_reset_reason() == HAL_RESET_PIN);
}

/* It never bites before the time asked for, whatever the oscillator does (DS table 44), and not much
 * later than that allows. */
static void watchdog(void) {
    static const uint32_t times[] = {1, 10, 500, 3000, 30000, 100000};
    for (size_t i = 0; i < sizeof times / sizeof *times; i++) {
        for (double hertz = 29500; hertz <= 34000; hertz += 4500) {
            program_start();
            bench_stimulus(b, STIM_SLOW_CLOCK, hertz);
            hal_watchdog_start(times[i]);
            uint32_t ms = times[i] > 30000 ? 30000 : times[i];
            for (int fed = 0; fed < 3; fed++) {
                run_for((ms * 1000 - 50) * NH_US);
                CHECK(rig_runs());
                hal_watchdog_feed();
            }
            nh_time from = bench_now(b);
            CHECK(run_until(stopped, 2 * ms * NH_MS));
            double took = (double)(bench_now(b) - from) / NH_MS;
            CHECK(took >= ms && took < 1.16 * ms + 0.5);
            CHECK(run_until(rig_runs, 10 * NH_MS));
            hal_init();
            CHECK(hal_reset_reason() == HAL_RESET_WATCHDOG);
        }
    }
    /* Another time while it runs */
    program_start();
    hal_watchdog_start(10);
    run_for(5 * NH_MS);
    hal_watchdog_start(100);
    run_for(99 * NH_MS);
    CHECK(rig_runs());
}

/* --------------------------------------------------------------- encoders */

static int phase;
static void turn(int a, int c, int steps, nh_time each) {
    for (; steps; steps += steps > 0 ? -1 : 1) {
        phase += steps > 0 ? 1 : -1;
        int at = phase & 3; /* a leads: 00 10 11 01 */
        bench_wire(b, a, at == 1 || at == 2 ? NH_HIGH : NH_LOW);
        bench_wire(b, c, at == 2 || at == 3 ? NH_HIGH : NH_LOW);
        program_runs(each);
    }
}

static void encoders(void) {
    static const struct {
        hal_encoder encoder;
        int a, b;
#ifdef STM32G031
    } some[] = {{HAL_ENCODER(PA0, PA1, TIM2), PIN_PA0, PIN_PA1},
                {HAL_ENCODER(PA6, PA7, TIM3), PIN_PA6, PIN_PA7},
                {HAL_ENCODER(PA8, PB3, TIM1), PIN_PA8, PIN_PB3}};
#else
    } some[] = {{HAL_ENCODER(PA0, PA1, TIM2), PIN_PA0, PIN_PA1},
                {HAL_ENCODER(PA6, PA7, TIM3), PIN_PA6, PIN_PA7},
                {HAL_ENCODER(PB6, PB7, TIM4), PIN_PB6, PIN_PB7}};
#endif
    for (int i = 0; i < 3; i++) {
        program_start();
        phase = i + 1; /* wherever it stands at first counts as 0 */
        turn(some[i].a, some[i].b, 1, NH_US);
        CHECK(hal_encoder_init(some[i].encoder, i ? 100000 : 4000) == (i ? HAL_ERANGE : HAL_OK));
        CHECK(hal_encoder_init(some[i].encoder, 4000) == HAL_OK);
        CHECK(hal_encoder_read(some[i].encoder) == 0);
        turn(some[i].a, some[i].b, 10, NH_US);
        CHECK(hal_encoder_read(some[i].encoder) == 10);
        turn(some[i].a, some[i].b, -11, NH_US);
        CHECK(hal_encoder_read(some[i].encoder) == 3999);
        turn(some[i].a, some[i].b, 4000 + 1234, 100 * NH_NS);
        CHECK(hal_encoder_read(some[i].encoder) == 1233);
        bench_wire(b, some[i].a, bench_level(b, some[i].a) ? NH_LOW : NH_HIGH); /* a spark */
        run_for(30 * NH_NS);
        bench_wire(b, some[i].a, bench_level(b, some[i].a) ? NH_LOW : NH_HIGH);
        program_runs(NH_US);
        CHECK(hal_encoder_read(some[i].encoder) == 1233);
        rig_end();
    }
    program_start();
    hal_encoder wide = HAL_ENCODER(PA0, PA1, TIM2);
    CHECK(hal_encoder_init(wide, 100000) == HAL_OK);
    phase = 0;
    turn(PIN_PA0, PIN_PA1, -1, NH_US);
    CHECK(hal_encoder_read(wide) == 99999);
}

int main(void) {
    RUN(clocks);
    RUN(time_goes_on);
    RUN(late_ticks);
    RUN(waits);
    RUN(every);
    RUN(late_beats_are_left_out);
    RUN(a_beat_due_is_forgotten);
    RUN(clocks_of_two);
    RUN(pins);
    RUN(pulse_outputs);
    RUN(rests_first);
    RUN(shared_timer);
    RUN(no_broken_pulse);
    RUN(converters);
    RUN(supply);
    RUN(after_a_pause);
    RUN(keeps_the_debugger);
    RUN(reset_reasons);
    RUN(watchdog);
    RUN(encoders);
    return verdict();
}
