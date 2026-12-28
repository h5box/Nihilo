/* hal_motor.h on TIM1, ADC1 and ADC2, against what the header promises. */
#include "program.h"

#include "hal_motor.h"
#include "hal_timer.h"

#include <math.h>
#include <stm32_io.h>
#include <string.h>

#define HERTZ 170e6
#define STEP (1e12 / HERTZ) /* of the timer, ps */

static const hal_motor bridge = HAL_BRIDGE(PA8, PB13, PA9, PB14, PA10, PB15, TIM1);
static const int upper[3] = {PIN_PA8, PIN_PA9, PIN_PA10}, lower[3] = {PIN_PB13, PIN_PB14, PIN_PB15};
#define TRIP PIN_PB12
static const hal_motor_setup usual = {
    .pwm_hertz = 40000,
    .dead_time_ns = 200,
    .currents = 3,
    .inputs = 2,
    .current = {HAL_ADC(PA0, 1), HAL_ADC(PA1, 2), HAL_ADC(PA2, 3)},
    .input = {HAL_ADC(PA4, 17), HAL_ADC(PB0, 15)},
    .trip = HAL_PIN(PB12),
};
static const int currents[3] = {PIN_PA0, PIN_PA1, PIN_PA2}, inputs[2] = {PIN_PA4, PIN_PB0};

/* What the callback has seen, and what it shall do. */
enum { SEEN = 128 };
static struct {
    int count;
    hal_motor_sample sample[SEEN];
    nh_time at[SEEN];
    const void *context;
    void (*act)(void);
} seen;

static bool quiet;
static void step(void *context, const hal_motor_sample *now) {
    if (quiet)
        return;
    CHECK(seen.count < SEEN);
    seen.at[seen.count] = bench_now(b);
    seen.sample[seen.count++] = *now;
    seen.context = context;
    if (seen.act)
        seen.act();
}

static int with(const hal_motor_setup *setup) {
    return hal_motor_init(bridge, setup, step, NULL);
}

static void motor_starts(const hal_motor_setup *setup) {
    program_start();
    memset(&seen, 0, sizeof seen);
    bench_wire(b, TRIP, NH_HIGH);
    CHECK(hal_motor_init(bridge, setup, step, &seen) == HAL_OK);
}

/* The period of the pulses that is meant, and that of the timer, whose steps are whole. */
static double period_of(double hertz) {
    return 2 * round(HERTZ / 2 / hertz) * STEP;
}

/* The next change of a pin to `high` after `from`. */
static nh_time edge_after(int pin, bool high, nh_time from) {
    const bench_edge *list;
    int n = bench_edges(b, &list);
    for (int i = 0; i < n; i++)
        if (list[i].at > from && list[i].pin == pin && list[i].high == high)
            return list[i].at;
    return NH_NEVER;
}
static int edges_since(int pin, nh_time from) {
    const bench_edge *list;
    int n = bench_edges(b, &list), found = 0;
    for (int i = 0; i < n; i++)
        found += list[i].at >= from && list[i].pin == pin;
    return found;
}

/* ----------------------------------------------------------------- pulses */

/* Centre of the pulse of an upper transistor that begins after `from`; its dead time lies before it. */
static double middle(int pin, nh_time from, double *length) {
    nh_time rise = edge_after(pin, true, from), fall = edge_after(pin, false, rise);
    CHECK(fall != NH_NEVER);
    *length = (double)(fall - rise);
    return ((double)rise + (double)fall) / 2;
}

static void pulses_have_one_middle(void) {
    static const uint32_t hertz[] = {1400, 8000, 20000, 40000, 100000};
    static const uint32_t dead[] = {0, 100, 200, 748, 1500, 3000, 5900};
    for (int f = 0; f < 5; f++) {
        for (int d = 0; d < 7; d++) {
            hal_motor_setup setup = usual;
            setup.pwm_hertz = hertz[f];
            setup.dead_time_ns = dead[d];
            double period = period_of(hertz[f]);
            if (period < 8e6 * (dead[d] / 1000.0))
                continue;
            motor_starts(&setup);
            hal_motor_duty(bridge, 20000, 32768, 45000);
            hal_motor_on(bridge, true);
            program_runs((nh_time)(2.5 * period));
            nh_time from = bench_now(b);
            program_runs((nh_time)(3 * period));
            static const double duty[3] = {20000 / 65535.0, 32768 / 65535.0, 45000 / 65535.0};
            double first = 0;
            for (int i = 0; i < 3; i++) {
                double length, next_length, at = middle(upper[i], from, &length);
                double next = middle(upper[i], (nh_time)(at + length / 2), &next_length);
                CHECK_NEAR(next - at, period, STEP / 10);
                CHECK_NEAR(next_length, length, STEP / 10);
                nh_time falls = edge_after(upper[i], false, (nh_time)at),
                        takes_over = edge_after(lower[i], true, falls - 1);
                double wait = (double)(takes_over - falls);
                /* At least what was asked for, and rounded up to a step of the generator: 1, 2, 8 or 16 cycles */
                CHECK(wait >= dead[d] * 1e3 - 50 && wait <= dead[d] * 1e3 + (wait > 504 * STEP ? 16.1 : 8.1) * STEP);
                nh_time stops = edge_after(lower[i], false, takes_over), rises = edge_after(upper[i], true, stops - 1);
                CHECK_NEAR((double)(rises - stops), wait, STEP / 10);
                CHECK_NEAR(length + wait, duty[i] * period, 1.01 * STEP);
                double begins = at - wait / 2; /* the middle without a dead time */
                if (!i)
                    first = begins;
                double apart = fmod(fabs(begins - first) + period / 2, period) - period / 2;
                CHECK_NEAR(apart, 0, STEP);
            }
            rig_end();
        }
    }
}

/* 0 is never, 65535 always: not even a short gap. */
static void never_and_always(void) {
    motor_starts(&usual);
    hal_motor_on(bridge, true);
    program_runs(100 * NH_US);
    CHECK(edges_since(PIN_PA8, 0) == 0 && bench_drives(b, PIN_PA8) == NH_LOW && bench_drives(b, PIN_PB13) == NH_HIGH);
    hal_motor_duty(bridge, 65535, 0, 65535);
    program_runs(50 * NH_US);
    nh_time from = bench_now(b);
    program_runs(200 * NH_US);
    for (int i = 0; i < 3; i++) {
        CHECK(edges_since(upper[i], from) == 0 && edges_since(lower[i], from) == 0);
        CHECK(bench_drives(b, upper[i]) == (i == 1 ? NH_LOW : NH_HIGH));
        CHECK(bench_drives(b, lower[i]) == (i == 1 ? NH_HIGH : NH_LOW));
    }
}

/* ---------------------------------------------------------------- samples */

/* A voltage that rises with time tells when it was looked at: 3.3 V in RAMP from `ramp` on. */
#define RAMP (40 * NH_US)
static nh_time ramp;
static void climbs(void *arg) {
    double x = (double)(bench_now(b) - ramp) / (double)RAMP;
    if (x > 1)
        return;
    for (int i = 0; i < 3; i++)
        bench_volts(b, currents[i], 3.3 * x);
    for (int i = 0; i < 2; i++)
        bench_volts(b, inputs[i], 3.3 * x);
    at(bench_now(b) + 5 * NH_NS, climbs, arg);
}
static nh_time looked(uint16_t value) {
    return ramp + (nh_time)(value / 65535.0 * (double)RAMP);
}

static void samples_in_the_middle(void) {
    motor_starts(&usual);
    hal_motor_duty(bridge, 32768, 32768, 32768);
    hal_motor_on(bridge, true);
    program_runs(100 * NH_US);
    double period = period_of(40000), length;
    int before = seen.count;
    ramp = bench_now(b);
    climbs(NULL);
    double top = middle(PIN_PA8, bench_now(b) - 60 * NH_US, &length) - 100e3; /* half the dead time */
    while (top < (double)ramp)
        top += period;
    program_runs(RAMP);
    int found = 0;
    for (int i = before; i < seen.count; i++) {
        const hal_motor_sample *s = &seen.sample[i];
        double expect = fmod((double)looked(s->current[0]) - top, period);
        if (looked(s->current[0]) < ramp + NH_US || seen.at[i] > ramp + RAMP)
            continue;
        found++;
        if (expect < 0)
            expect += period;
        /* The sampling time ends 0.44 us and a few cycles after the middle; both at once. A step of
         * the converter is 10 ns of the ramp, one of the ramp 5. */
        CHECK_NEAR(expect, period / 2 + 0.49e6, 0.05e6);
        CHECK_NEAR((double)looked(s->current[1]), (double)looked(s->current[0]), 0.01e6 + 1);
        CHECK_NEAR((double)looked(s->current[2]) - (double)looked(s->current[0]), 0.882e6, 0.02e6);
        for (int k = 0; k < 2; k++)
            CHECK(looked(s->input[k]) > looked(s->current[0]) + 0.5 * NH_US);
        /* The callback comes when all are there, and at once. */
        nh_time last = looked(s->input[0]) > looked(s->input[1]) ? looked(s->input[0]) : looked(s->input[1]);
        CHECK(seen.at[i] > last && seen.at[i] < last + 1 * NH_US);
    }
    CHECK(found >= 1);
    CHECK(seen.context == &seen);
}

/* Each number comes from its own pin, for all numbers of currents and inputs, at full scale too. */
static void each_from_its_pin(void) {
    static const hal_adc more[4] = {HAL_ADC(PA4, 17), HAL_ADC(PB0, 15), HAL_ADC(PA5, 13), HAL_ADC(PB1, 12)};
    static const int pins[4] = {PIN_PA4, PIN_PB0, PIN_PA5, PIN_PB1};
    for (int n = 2; n <= 3; n++) {
        for (int k = 0; k <= 4; k++) {
            hal_motor_setup setup = usual;
            setup.currents = (uint8_t)n;
            setup.inputs = (uint8_t)k;
            memcpy(setup.input, more, sizeof more);
            motor_starts(&setup);
            for (int i = 0; i < 3; i++)
                bench_volts(b, currents[i], 3.3 * (i ? 0.2 * i : 1));
            for (int i = 0; i < 4; i++)
                bench_volts(b, pins[i], 3.3 * (0.5 + 0.1 * i));
            program_runs(60 * NH_US);
            const hal_motor_sample *s = &seen.sample[seen.count - 1];
            CHECK(s->current[0] == 65535);
            for (int i = 1; i < 3; i++)
                CHECK_NEAR(s->current[i], i < n ? 65535 * 0.2 * i : 0, 20);
            for (int i = 0; i < 4; i++)
                CHECK_NEAR(s->input[i], i < k ? 65535 * (0.5 + 0.1 * i) : 0, 20);
            rig_end();
        }
    }
}

/* The amplifiers of the chip, RM table 204, at every pin that they and no output of the bridge can have */
static void amplified(void) {
    static const struct {
        int n;
        hal_adc from[3];
        int pin[3];
    } wirings[] = {
        {3, {HAL_ADC(PA1, 2), HAL_ADC(PA7, 4), HAL_ADC(PB0, 15)}, {PIN_PA1, PIN_PA7, PIN_PB0}},
        {3, {HAL_ADC(PB0, 15), HAL_ADC(PA3, 4), HAL_ADC(PA7, 4)}, {PIN_PB0, PIN_PA3, PIN_PA7}}, /* the third is given */
        {3, {HAL_ADC(PA7, 4), HAL_ADC(PB0, 15), HAL_ADC(PA1, 2)}, {PIN_PA7, PIN_PB0, PIN_PA1}},
        {2, {HAL_ADC(PA1, 2), HAL_ADC(PA7, 4)}, {PIN_PA1, PIN_PA7}},
        {2, {HAL_ADC(PA7, 4), HAL_ADC(PA1, 2)}, {PIN_PA7, PIN_PA1}},
        {2, {HAL_ADC(PB0, 15), HAL_ADC(PA3, 4)}, {PIN_PB0, PIN_PA3}},
    };
    for (int i = 0; i < 6; i++)
        for (uint8_t gain = 2; gain <= 64; gain *= 2) {
            hal_motor_setup setup = usual;
            setup.gain = gain;
            setup.currents = (uint8_t)wirings[i].n;
            memcpy(setup.current, wirings[i].from, sizeof setup.current);
            setup.input[1] = (hal_adc)HAL_ADC(PA2, 3);
            motor_starts(&setup);
            for (int k = 0; k < wirings[i].n; k++)
                bench_volts(b, wirings[i].pin[k], (0.5 + 0.8 * k) / gain);
            bench_volts(b, PIN_PA4, 1);
            bench_volts(b, PIN_PA2, 2);
            program_runs(60 * NH_US);
            const hal_motor_sample *s = &seen.sample[seen.count - 1];
            for (int k = 0; k < 3; k++)
                CHECK_NEAR(s->current[k], k < wirings[i].n ? 65535 * (0.5 + 0.8 * k) / 3.3 : 0, 24);
            CHECK_NEAR(s->input[0], 65535 / 3.3, 20);
            CHECK_NEAR(s->input[1], 65535 * 2 / 3.3, 20);
            rig_end();
        }
}

/* Once per period, with the bridge off as well, and first after half a period. */
static void once_per_period(void) {
    motor_starts(&usual);
    program_runs(1000 * NH_US);
    CHECK(seen.count == 40);
    for (int i = 1; i < seen.count; i++) {
        CHECK_NEAR((double)(seen.at[i] - seen.at[i - 1]), period_of(40000), 20 * STEP);
        CHECK(seen.sample[i].missed == 0);
    }
    for (int i = 0; i < 3; i++)
        CHECK(edges_since(upper[i], 0) == 0 && edges_since(lower[i], 0) == 0 && bench_drives(b, upper[i]) == NH_LOW &&
              bench_drives(b, lower[i]) == NH_LOW);
}

/* main() may still ask for other inputs, and gets the right ones, as does the callback. */
static void main_converts_too(void) {
    motor_starts(&usual);
    bench_volts(b, PIN_PA0, 0.5);
    bench_volts(b, PIN_PA1, 1.0);
    bench_volts(b, PIN_PA3, 2.0);
    bench_volts(b, PIN_PA7, 2.5);
    for (int i = 0; i < 300; i++) {
        CHECK_NEAR(hal_adc_read((hal_adc)HAL_ADC(PA3, 4)), 65535 * 2.0 / 3.3, 20);
        CHECK_NEAR(hal_adc_read((hal_adc)HAL_ADC(PA7, 4)), 65535 * 2.5 / 3.3, 20);
        if (seen.count > SEEN - 9)
            seen.count = 0;
        if (seen.count) {
            CHECK_NEAR(seen.sample[seen.count - 1].current[0], 65535 * 0.5 / 3.3, 20);
            CHECK_NEAR(seen.sample[seen.count - 1].current[1], 65535 * 1.0 / 3.3, 20);
        }
    }
}

/* ----------------------------------------------------------------- duties */

static uint16_t next_duty[3];
static void says_duty(void) {
    for (int i = 0; i < 3; i++)
        next_duty[i] = (uint16_t)(20000 + (seen.count * 7919 + i * 5000) % 25000);
    hal_motor_duty(bridge, next_duty[0], next_duty[1], next_duty[2]);
}

/* What the callback says counts half a period later: the pulse whose middle is the next T has the
 * old length up to there and the new one from there on, for all three. */
static void duties_count_from_the_next_period(void) {
    motor_starts(&usual);
    seen.act = says_duty;
    hal_motor_on(bridge, true);
    program_runs(1000 * NH_US);
    double period = period_of(40000);
    for (int n = 3; n < 38; n++) {
        /* The callback came some 3 us after T/2. */
        double top = (double)seen.at[n] - 3.3e6 + period / 2;
        for (int i = 0; i < 3; i++) {
            double duty = (20000 + ((n + 1) * 7919 + i * 5000) % 25000) / 65535.0;
            nh_time falls = edge_after(upper[i], false, seen.at[n]);
            double half = duty * period / 2, middle_at = (double)falls - half;
            CHECK_NEAR(middle_at, top, 0.5e6); /* roughly; exactly: */
            static double before[3];
            if (n > 3)
                CHECK_NEAR(middle_at - before[i], period, 1.01 * STEP);
            before[i] = middle_at;
        }
    }
}

/* From main(), at any moment: a period has the three old duties or the three new ones. */
static void all_three_together(void) {
    motor_starts(&usual);
    hal_motor_on(bridge, true);
    double period = period_of(40000);
    uint32_t seed = 3;
    for (int round = 0; round < 400; round++) {
        uint16_t duty = round & 1 ? 20000 : 40000;
        seen.count = 0;
        hal_motor_duty(bridge, duty, duty, duty);
        program_runs((nh_time)(2 * period) + random_below(&seed, (uint32_t)period));
        /* Every other time close to the moment that counts, half a period after the callback */
        nh_time close = seen.at[seen.count - 1] + (nh_time)(period / 2) - 3 * NH_US + random_below(&seed, 1000000);
        if (round & 2)
            program_runs_to(close > bench_now(b) ? close : close + (nh_time)period);
    }
    const bench_edge *list;
    int n = bench_edges(b, &list);
    for (int i = 0; i < n; i++)
        if (list[i].at > 100 * NH_US && list[i].pin == PIN_PA8)
            for (int k = 1; k < 3; k++) {
                bool found = false;
                for (int j = i > 8 ? i - 8 : 0; j < n && j < i + 8; j++)
                    found |= list[j].at == list[i].at && list[j].pin == upper[k] && list[j].high == list[i].high;
                CHECK(found);
            }
    CHECK(n > 4000);
}

/* Said in either half of a period they count from its end: up to there everything is as before. */
static void not_before_the_end_of_the_period(void) {
    motor_starts(&usual);
    hal_motor_on(bridge, true);
    hal_motor_duty(bridge, 20000, 20000, 20000);
    double period = period_of(40000), length;
    program_runs(200 * NH_US);
    double bottom = middle(PIN_PA8, bench_now(b) - (nh_time)(2 * period), &length) - 100e3; /* half the dead time */
    double half[2] = {20000 / 65535.0 * period / 2, 40000 / 65535.0 * period / 2};
    for (int i = 0; i < 40; i++) {
        seen.count = 0;
        while (bottom <= (double)bench_now(b) + period)
            bottom += period;
        int old = i & 1;
        uint16_t duty = old ? 20000 : 40000;
        program_runs_to((nh_time)(bottom + (0.02 + 0.023 * i) * period));
        hal_motor_duty(bridge, duty, duty, duty);
        program_runs((nh_time)(2 * period));
        double end = bottom + period, before = end - half[old] + 200e3, after = end + half[!old];
        CHECK_NEAR((double)edge_after(PIN_PA9, true, (nh_time)(before - 2e6)), before, 1.1 * STEP);
        CHECK_NEAR((double)edge_after(PIN_PA9, false, (nh_time)(before + 1e6)), after, 1.1 * STEP);
    }
}

/* --------------------------------------------------------- on, off, trip */

static bool all_low(void) {
    for (int i = 0; i < 3; i++)
        if (bench_drives(b, upper[i]) != NH_LOW || bench_drives(b, lower[i]) != NH_LOW)
            return false;
    return true;
}

static void on_and_off(void) {
    motor_starts(&usual);
    hal_motor_duty(bridge, 30000, 30000, 30000);
    uint32_t seed = 9;
    double period = period_of(40000);
    for (int round = 0; round < 40; round++) {
        seen.count = 0;
        program_runs(random_below(&seed, (uint32_t)period));
        CHECK(all_low());
        nh_time from = bench_now(b);
        hal_motor_on(bridge, true);
        program_runs((nh_time)period);
        CHECK(edge_after(PIN_PA8, true, from) <= from + (nh_time)period);
        program_runs(random_below(&seed, (uint32_t)period));
        from = bench_now(b);
        hal_motor_on(bridge, false);
        CHECK(all_low() && bench_now(b) < from + NH_US);
    }
}

static void trips(bool high, hal_pin pin, int at_pin) {
    hal_motor_setup setup = usual;
    setup.trip = pin;
    setup.trip_high = high;
    program_start();
    memset(&seen, 0, sizeof seen);
    nh_out calm = high ? NH_LOW : NH_HIGH, alarm = high ? NH_HIGH : NH_LOW;
    bench_wire(b, at_pin, calm);
    CHECK(hal_motor_init(bridge, &setup, step, NULL) == HAL_OK);
    CHECK(!hal_motor_tripped(bridge));
    hal_motor_duty(bridge, 30000, 30000, 30000);
    uint32_t seed = 5;
    for (int round = 0; round < 20; round++) {
        seen.count = 0;
        hal_motor_on(bridge, true);
        program_runs(50 * NH_US + random_below(&seed, 25000000));
        CHECK(!all_low() || edges_since(PIN_PA8, bench_now(b) - NH_US));
        /* The core does nothing meanwhile. */
        bench_wire(b, at_pin, alarm);
        run_for(NH_US);
        CHECK(all_low());
        nh_time from = bench_now(b);
        bool brief = round & 1;
        if (brief)
            bench_wire(b, at_pin, calm);
        int before = seen.count;
        program_runs(100 * NH_US);
        CHECK(hal_motor_tripped(bridge) && seen.count >= before + 3); /* the callback goes on */
        hal_motor_on(bridge, true);
        if (!brief) {
            hal_motor_clear(bridge);
            CHECK(hal_motor_tripped(bridge));
            hal_motor_on(bridge, true);
        }
        program_runs(50 * NH_US);
        CHECK(all_low() && !edges_since(PIN_PA8, from) && !edges_since(PIN_PB13, from));
        bench_wire(b, at_pin, calm);
        program_runs(NH_US);
        hal_motor_clear(bridge);
        CHECK(!hal_motor_tripped(bridge));
        program_runs(50 * NH_US);
        CHECK(all_low()); /* until somebody wants it on */
    }
}
static void trip_input(void) {
    trips(false, HAL_PIN(PB12), PIN_PB12);
    rig_end();
    trips(true, HAL_PIN(PB12), PIN_PB12);
    rig_end();
    trips(false, HAL_PIN(PA15), PIN_PA15);
    rig_end();
    trips(true, HAL_PIN(PA11), PIN_PA11); /* the second break input */
}

/* It trips before the start: nothing ever moves, and that is told. */
static void tripped_from_the_start(void) {
    program_start();
    memset(&seen, 0, sizeof seen);
    bench_wire(b, TRIP, NH_LOW);
    CHECK(hal_motor_init(bridge, &usual, step, NULL) == HAL_OK);
    program_runs(NH_US);
    CHECK(hal_motor_tripped(bridge));
    hal_motor_on(bridge, true);
    program_runs(100 * NH_US);
    CHECK(all_low() && !edges_since(PIN_PA8, 0) && !edges_since(PIN_PB13, 0));
}

/* ------------------------------------------------------------- over-current */

/* The voltage at a pin climbs by `step` each 10 ns, and stays at `end`. */
static struct {
    int pin;
    double volts, step, end;
} slope;
static void slopes(void *arg) {
    slope.volts = fmin(slope.volts + slope.step, slope.end);
    bench_volts(b, slope.pin, slope.volts);
    if (slope.volts < slope.end)
        at(bench_now(b) + 10 * NH_NS, slopes, arg);
}

/* Lets one pin rise from `from` to `end`, by `over` in 3 us, since the model finds out within 1 us that it does. Says
 * how long after the start the bridge is off; NH_NEVER: it is not. */
static nh_time off_after(int pin, double from, double end, double over) {
    nh_time begun = bench_now(b);
    slope.pin = pin, slope.volts = from, slope.end = end, slope.step = over / 300;
    slopes(NULL);
    program_runs(2 * NH_US + (nh_time)((end - from) / over * 3e6));
    if (!hal_motor_tripped(bridge))
        return NH_NEVER;
    nh_time last = begun;
    for (int i = 0; i < 3; i++)
        for (int k = 0; k < 2; k++) {
            nh_time fell = edge_after(k ? upper[i] : lower[i], false, begun);
            last = fell != NH_NEVER && fell > last ? fell : last;
        }
    CHECK(all_low());
    return last - begun;
}

typedef struct watched {
    hal_motor_setup setup;
    int pin[3];
    double rest[3];
} watched;

static void watches(const watched *w) {
    program_start();
    memset(&seen, 0, sizeof seen);
    quiet = true;
    bench_wire(b, TRIP, NH_HIGH);
    for (int i = 0; i < w->setup.currents; i++)
        bench_volts(b, w->pin[i], w->rest[i]);
    CHECK(with(&w->setup) == HAL_OK);
    CHECK(!hal_motor_tripped(bridge));
    hal_motor_duty(bridge, 0, 0, 0); /* so all lower transistors conduct */
    double over = w->setup.over_volts;
    for (int i = 0; i < w->setup.currents; i++) {
        hal_motor_on(bridge, true);
        program_runs(60 * NH_US);
        CHECK(bench_drives(b, PIN_PB13) == NH_HIGH);
        /* A current the other way, and one just below the limit */
        bench_volts(b, w->pin[i], 0);
        program_runs(5 * NH_US);
        CHECK(off_after(w->pin[i], w->rest[i], w->rest[i] + over - 3e-3, over) == NH_NEVER);
        nh_time took = off_after(w->pin[i], w->rest[i], w->rest[i] + 2 * over, over);
        if (!(w->setup.over >> i & 1)) {
            CHECK(took == NH_NEVER);
            bench_volts(b, w->pin[i], w->rest[i]);
            continue;
        }
        /* DS table 73: 16.7 ns for the comparator; 24 cycles for the filter. The slope has steps of 10 ns, the model
         * looks every 10, and a step of the converter to analog, 0.8 mV, is up to 20. */
        double ideal = 3000 + 16.7 + 24 / 0.17;
        CHECK_NEAR((double)took / 1e3, ideal, 40);
        hal_motor_clear(bridge); /* it is still there */
        hal_motor_on(bridge, true);
        CHECK(hal_motor_tripped(bridge) && all_low());
        bench_volts(b, w->pin[i], w->rest[i]);
        program_runs(2 * NH_US);
        CHECK(hal_motor_tripped(bridge));
        hal_motor_clear(bridge);
        CHECK(!hal_motor_tripped(bridge));
    }
    /* The input for trips goes on beside them. */
    hal_motor_on(bridge, true);
    program_runs(60 * NH_US);
    CHECK(!all_low());
    if (w->setup.trip != HAL_NO_PIN) {
        bench_wire(b, TRIP, NH_LOW);
        run_for(NH_US);
        CHECK(all_low() && hal_motor_tripped(bridge));
    }
    quiet = false;
    rig_end();
}

static void over_current(void) {
    watched w = {.setup = usual, .pin = {PIN_PA1, PIN_PA7, PIN_PB0}, .rest = {0.07, 0.069, 0.069}};
    w.setup.current[0] = (hal_adc)HAL_ADC(PA1, 2);
    w.setup.current[1] = (hal_adc)HAL_ADC(PA7, 4);
    w.setup.current[2] = (hal_adc)HAL_ADC(PB0, 15);
    w.setup.input[1] = (hal_adc)HAL_ADC(PA2, 3);
    w.setup.over = 7;
    w.setup.over_volts = 0.12f;
    watches(&w);
    w.setup.gain = 16; /* the comparators hear the same */
    watches(&w);
    w.setup.over = 5;
    w.setup.trip = HAL_NO_PIN;
    watches(&w);
    w.setup.over = 2;
    w.setup.trip = usual.trip;
    watches(&w);
    /* The other pins, and rests in the middle as an amplifier outside gives them */
    w.setup.gain = 0;
    w.setup.over = 3;
    w.setup.currents = 2;
    w.setup.over_volts = 1.1f;
    w.setup.current[0] = (hal_adc)HAL_ADC(PA3, 4), w.pin[0] = PIN_PA3, w.rest[0] = 1.65;
    w.setup.current[1] = (hal_adc)HAL_ADC(PA0, 1), w.pin[1] = PIN_PA0, w.rest[1] = 1.6;
    watches(&w);
#ifdef STM32G474
    w.setup.current[0] = (hal_adc)HAL_ADC(PB11, 14), w.pin[0] = PIN_PB11;
    watches(&w);
#endif
}

/* ------------------------------------------------------------ late, wrong */

/* A callback that takes longer than a period leaves main() nothing: it does so LATE times. */
enum { LATE = 20 };
static uint32_t work;
static void works(void) {
    if (seen.count <= LATE)
        program_works(work);
}

/* DS table 60: below 2.7 V the converters bear less, and no supply goes away without passing there. */
static void falling_supply(void) {
    motor_starts(&usual);
    hal_motor_on(bridge, true);
    program_runs(200 * NH_US);
    static const int supplies[] = {PIN_VDD, PIN_VDDA, PIN_VREF};
    int before = seen.count;
    for (double volts = 3.3; volts > 1.8; volts -= 0.1) {
        for (int i = 0; i < 3; i++)
            bench_volts(b, supplies[i], volts);
        program_runs(100 * NH_US);
    }
    CHECK(seen.count - before > 40);
    no_fault();
}

static void missed_periods(void) {
    static const double took[] = {0.8, 1.3, 2.6, 4.5};
    for (int i = 0; i < 4; i++) {
        motor_starts(&usual);
        seen.act = works;
        work = (uint32_t)(took[i] * period_of(40000) / STEP);
        program_runs(3000 * NH_US);
        int missed = 0;
        for (int k = 1; k < LATE; k++)
            missed += seen.sample[k].missed;
        double periods = (double)(seen.at[LATE - 1] - seen.at[0]) / period_of(40000);
        CHECK_NEAR(LATE - 1 + missed, periods, 1);
        CHECK_NEAR(periods / (LATE - 1), took[i] < 1 ? 1 : took[i], 0.05);
        CHECK(seen.sample[seen.count - 1].missed == 0); /* it recovers */
        rig_end();
    }
}

/* Duties said after the period they were for has begun are reported with the next sample, those in time are not. */
static void works_and_says(void) {
    if (seen.count > LATE)
        return;
    program_works(work);
    says_duty();
}
static void late_duties(void) {
    /* The callback comes 0.13 of a period behind the middle, so 0.37 are left. */
    static const struct {
        double took;
        int late;
    } cases[] = {{0, 0}, {0.3, 0}, {0.42, 1}, {0.8, 1}, {1.3, 1}, {2.0, 1}};
    for (int i = 0; i < 6; i++) {
        motor_starts(&usual);
        seen.act = works_and_says;
        work = (uint32_t)(cases[i].took * period_of(40000) / STEP);
        program_runs(1500 * NH_US);
        CHECK(seen.count > LATE + 2 && !seen.sample[0].late);
        for (int k = 1; k <= LATE; k++)
            CHECK(seen.sample[k].late == cases[i].late);
        /* main() has no period to be in time for. */
        CHECK(!seen.sample[LATE + 1].late);
        hal_motor_duty(bridge, 1, 2, 3);
        program_runs(30 * NH_US);
        CHECK(!seen.sample[seen.count - 1].late);
        rig_end();
    }
}

/* Interrupts that are off for about a period: the next samples come while the handler starts on those before. */
static void taken_just_before_the_next(void) {
    for (int early = 0; early < 90; early += 2) {
        motor_starts(&usual);
        program_runs(100 * NH_US);
        nh_time period = (nh_time)period_of(40000), last = seen.at[seen.count - 1];
        uint32_t old = io_irq_off();
        program_runs_to(last + 2 * period - (nh_time)(early * STEP));
        int before = seen.count;
        io_irq_restore(old);
        program_runs(100 * NH_US);
        int periods = 0;
        for (int i = before; i < seen.count; i++)
            periods += 1 + seen.sample[i].missed;
        CHECK(periods == lround((double)(seen.at[seen.count - 1] - last) / (double)period));
        CHECK(seen.sample[before].missed <= 1);
        for (int i = before + 1; i < seen.count; i++)
            CHECK(!seen.sample[i].missed);
        rig_end();
    }
}

/* hal_adc_read() at the highest frequency that is taken, hal_supply_mv() at the one that hal_mcu.h names */
static void readings_between(void) {
    hal_motor_setup fast = usual, busy = usual;
    fast.currents = 2;
    fast.inputs = 0;
    fast.pwm_hertz = 700000;
    quiet = true;
    motor_starts(&usual);
    while (with(&fast) != HAL_OK)
        fast.pwm_hertz -= 1000;
    CHECK(fast.pwm_hertz > 250000);
    bench_volts(b, PIN_PA3, 1.1);
    bench_volts(b, PIN_PA5, 2.2);
    CHECK_NEAR(hal_adc_read((hal_adc)HAL_ADC(PA3, 4)), 65535 / 3.0, 20);
    CHECK_NEAR(hal_adc_read((hal_adc)HAL_ADC(PA5, 13)), 65535 / 1.5, 20);
    busy.pwm_hertz = 65000;
    busy.inputs = 4;
    busy.input[2] = (hal_adc)HAL_ADC(PB1, 12);
    busy.input[3] = (hal_adc)HAL_ADC(PB14, 5);
    CHECK(with(&busy) == HAL_OK);
    CHECK_NEAR(hal_supply_mv(), 3300, 3);
    busy.pwm_hertz = 100000; /* no period has room for it: it says so, soon, and nothing is left behind */
    CHECK(with(&busy) == HAL_OK);
    nh_time from = bench_now(b);
    CHECK(hal_supply_mv() == 0);
    CHECK(bench_now(b) - from < 1100 * NH_US);
    CHECK_NEAR(hal_adc_read((hal_adc)HAL_ADC(PA3, 4)), 65535 / 3.0, 20);
    busy.pwm_hertz = 20000;
    CHECK(with(&busy) == HAL_OK);
    CHECK_NEAR(hal_supply_mv(), 3300, 3);
    quiet = false;
}

static void impossible(void) {
#define WRONG(...)                                                                                                     \
    do {                                                                                                               \
        hal_motor_setup s = usual;                                                                                     \
        __VA_ARGS__;                                                                                                   \
        CHECK(with(&s) == HAL_ERANGE);                                                                                 \
    } while (0)
    program_start();
    memset(&seen, 0, sizeof seen);
    bench_wire(b, TRIP, NH_HIGH);
    WRONG(s.pwm_hertz = 0);
    WRONG(s.pwm_hertz = 1290);   /* the counter ends at 65535 */
    WRONG(s.pwm_hertz = 200000); /* converting takes longer than half a period */
    WRONG(s.dead_time_ns = 6000);
    WRONG(s.dead_time_ns = UINT32_MAX);
    WRONG(s.currents = 1);
    WRONG(s.currents = 4);
    WRONG(s.inputs = 5);
    WRONG(s.current[1] = (hal_adc)HAL_ADC(PA3, 4), s.current[0] = (hal_adc)HAL_ADC(PA2, 3)); /* both only on ADC1 */
    WRONG(s.current[1] = (hal_adc){HAL_PIN(PB13), 5});                                       /* no input */
    WRONG(s.trip = HAL_PIN(PA3));
    WRONG(s.gain = 2); /* no amplifier hears PA0 */
    WRONG(s.gain = 3, s.current[0] = (hal_adc)HAL_ADC(PA3, 4), s.current[2] = (hal_adc)HAL_ADC(PA7, 4));
    WRONG(s.gain = 128, s.current[0] = (hal_adc)HAL_ADC(PA3, 4), s.current[2] = (hal_adc)HAL_ADC(PA7, 4));
    /* Two that only have amplifiers at the same converter */
    WRONG(s.gain = 2, s.currents = 2, s.current[0] = (hal_adc)HAL_ADC(PB0, 15),
          s.current[1] = (hal_adc)HAL_ADC(PB14, 5));
    WRONG(s.over = 4, s.over_volts = 0.1f); /* no comparator hears PA2 */
    WRONG(s.over = 1);                      /* at how many volts? */
    WRONG(s.over = 1, s.over_volts = -0.1f);
    WRONG(s.over = 9, s.over_volts = 0.1f); /* there is no fourth current */
    WRONG(s.over = 4, s.over_volts = 0.1f, s.currents = 2);
    WRONG(s.over = 1, s.over_volts = 3.4f);
    WRONG(s.over = 3, s.over_volts = 0.1f, s.currents = 2, s.current[0] = (hal_adc)HAL_ADC(PA3, 4),
          s.current[1] = (hal_adc)HAL_ADC(PA7, 4)); /* one comparator hears either, not both */
    CHECK(bench_drives(b, PIN_PA8) == NH_Z);
    CHECK(with(&usual) == HAL_OK);
    hal_motor_setup other = usual; /* and once more with something else */
    other.pwm_hertz = 20000;
    other.trip = HAL_NO_PIN;
    program_runs(110 * NH_US);
    CHECK(with(&other) == HAL_OK);
    memset(&seen, 0, sizeof seen);
    program_runs(1000 * NH_US);
    CHECK(seen.count == 20);
    /* What is refused leaves alone what runs. */
    other.current[0] = (hal_adc)HAL_ADC(PA4, 17); /* the other converter would be the last */
    other.current[2] = (hal_adc)HAL_ADC(PA6, 3);
    other.trip = HAL_PIN(PA3);
    CHECK(with(&other) == HAL_ERANGE);
    memset(&seen, 0, sizeof seen);
    program_runs(1000 * NH_US);
    CHECK(seen.count == 20);
    hal_motor_on(bridge, true);
    program_runs(100 * NH_US);
    CHECK(!hal_motor_tripped(bridge) && bench_drives(b, PIN_PB13) == NH_HIGH);
}

int main(void) {
    RUN(pulses_have_one_middle);
    RUN(never_and_always);
    RUN(samples_in_the_middle);
    RUN(each_from_its_pin);
    RUN(amplified);
    RUN(once_per_period);
    RUN(main_converts_too);
    RUN(duties_count_from_the_next_period);
    RUN(all_three_together);
    RUN(not_before_the_end_of_the_period);
    RUN(on_and_off);
    RUN(trip_input);
    RUN(tripped_from_the_start);
    RUN(over_current);
    RUN(falling_supply);
    RUN(missed_periods);
    RUN(late_duties);
    RUN(taken_just_before_the_next);
    RUN(readings_between);
    RUN(impossible);
    return verdict();
}
