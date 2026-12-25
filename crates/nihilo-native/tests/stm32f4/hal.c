/* hal.h against what it promises. */
#include "program.h"

#include "hal_encoder.h"
#include "hal_timer.h"

#include <math.h>
#include <stm32_io.h>
#include <string.h>

#define HERTZ 168e6

/* ------------------------------------------------------------------- time */

static void clocks(void) {
    program_start();
    CHECK_NEAR(rig_hertz(), HERTZ, 500);
    uint32_t ms = hal_millis(), us = hal_micros();
    nh_time from = bench_now(b);
    uint32_t seed = 1;
    for (int i = 0; i < 300; i++) {
        program_runs(random_below(&seed, 100000000)); /* up to 0.1 ms */
        double gone = (double)(bench_now(b) - from) * 1e-12;
        CHECK_NEAR((double)(hal_micros() - us), gone * 1e6, 1.5);
        CHECK_NEAR((double)(hal_millis() - ms), gone * 1e3, 1.01);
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
        CHECK_NEAR((double)(bench_now(b) - from), us[i] * 1e6 + 0.05e6, 0.06e6);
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
    static const uint32_t hertz[] = {1, 3, 100, 997, 1000, 10000, 48000, 168000};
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
    CHECK(hal_every(84000000, beat, &beats) == HAL_ERANGE);
    beats = 0;
    beat_works = 16800 * 7 / 2; /* 3.5 periods of 0.1 ms */
    CHECK(hal_every(10000, beat, &beats) == HAL_OK);
    program_runs(4 * NH_MS);
    CHECK(beats == 10); /* every fourth */
    for (int i = 1; i < 10; i++)
        CHECK_NEAR((double)(beat_at[i] - beat_at[i - 1]), 0.4e9, 0.1e6);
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
        program_runs_to(due - (nh_time)(cycles / 168e6 * 1e12));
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
    } some[] = {{HAL_PA0, PIN_PA0},   {HAL_PB4, PIN_PB4},   {HAL_PB6, PIN_PB6},
                {HAL_PB15, PIN_PB15}, {HAL_PC13, PIN_PC13}, {HAL_PC15, PIN_PC15}};
    for (int i = 0; i < 6; i++) {
        program_start();
        hal_pin pin = some[i].pin;
        int at = some[i].at;
        /* The one at PB4 belongs to JTAG. */
        CHECK(bench_pulls(b, at) == (pin == HAL_PB4 ? NH_HIGH : NH_Z) && bench_drives(b, at) == NH_Z);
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

static void reset_reasons(void) {
    program_start();
    CHECK(hal_reset_reason() == HAL_RESET_POWER);
    bench_wire(b, PIN_NRST, NH_LOW);
    run_for(100 * NH_US);
    bench_wire(b, PIN_NRST, NH_Z);
    CHECK(run_until(rig_runs, 10 * NH_MS));
    hal_init();
    CHECK(hal_reset_reason() == HAL_RESET_PIN);
}

/* ----------------------------------------------------------- serial ports */

static const struct {
    hal_uart port;
    int tx, rx;
} some_ports[] = {{HAL_UART(PA9, PA10, USART1), PIN_PA9, PIN_PA10}, {HAL_UART(PB6, PB7, USART1), PIN_PB6, PIN_PB7},
                  {HAL_UART(PA2, PA3, USART2), PIN_PA2, PIN_PA3},   {HAL_UART(PC10, PB11, USART3), PIN_PC10, PIN_PB11},
                  {HAL_UART(PA0, PC11, UART4), PIN_PA0, PIN_PC11},  {HAL_UART(PC12, PD2, UART5), PIN_PC12, PIN_PD2},
                  {HAL_UART(PC6, PC7, USART6), PIN_PC6, PIN_PC7}};

/* What a port sends comes back by a wire, later by nothing. */
static int joined_tx, joined_rx;
static void wire(int pin, bool high) {
    if (pin == joined_tx)
        bench_wire(b, joined_rx, high ? NH_HIGH : NH_LOW);
}

static void serial_ports(void) {
    static const uint32_t bauds[] = {9600, 115200, 921600};
    for (int i = 0; i < 7; i++)
        for (int k = 0; k < 3; k++) {
            program_start();
            joined_tx = some_ports[i].tx;
            joined_rx = some_ports[i].rx;
            watch(wire);
            hal_uart_init(some_ports[i].port, bauds[k]);
            CHECK(hal_uart_get(some_ports[i].port) < 0);
            nh_time from = bench_now(b);
            static const char text[] = "Franz jagt im komplett verwahrlosten Taxi";
            hal_uart_puts(some_ports[i].port, text);
            hal_uart_write(some_ports[i].port, "\0\xff", 2);
            program_runs((nh_time)(40e12 / bauds[k]));
            double took = (double)(bench_now(b) - from) * 1e-12;
            CHECK(took < (10. * (sizeof text + 2) + 50) / bauds[k] + 20e-6); /* without gaps */
            for (size_t n = 0; n < sizeof text - 1; n++)
                CHECK(hal_uart_get(some_ports[i].port) == text[n]);
            CHECK(hal_uart_get(some_ports[i].port) == 0 && hal_uart_get(some_ports[i].port) == 0xff);
            CHECK(hal_uart_get(some_ports[i].port) < 0);
            rig_end();
        }
}

/* The ring takes HAL_UART_BUFFER - 1 bytes, and goes on once there is room again. */
static void full_ring(void) {
    program_start();
    joined_tx = PIN_PA9;
    joined_rx = PIN_PA10;
    watch(wire);
    hal_uart port = some_ports[0].port;
    hal_uart_init(port, 1000000);
    for (int i = 0; i < 300; i++)
        hal_uart_write(port, &(uint8_t){(uint8_t)i}, 1);
    program_runs(NH_MS);
    for (int i = 0; i < HAL_UART_BUFFER - 1; i++)
        CHECK(hal_uart_get(port) == (i & 255));
    CHECK(hal_uart_get(port) < 0);
    hal_uart_write(port, "x", 1);
    program_runs(NH_MS);
    CHECK(hal_uart_get(port) == 'x');
    /* A new rate waits for what is still on its way. */
    hal_uart_write(port, "ab", 2);
    hal_uart_init(port, 115200);
    hal_uart_write(port, "c", 1);
    program_runs(NH_MS);
    CHECK(hal_uart_get(port) == 'c' && hal_uart_get(port) < 0);
}

/* ----------------------------------------------------------------- pulses */
static nh_time edge_after(int pin, bool high, nh_time from) {
    const bench_edge *list;
    int n = bench_edges(b, &list);
    for (int i = 0; i < n; i++)
        if (list[i].at > from && list[i].pin == pin && list[i].high == high)
            return list[i].at;
    return NH_NEVER;
}

#define COUNT_OF(array) (int)(sizeof(array) / sizeof *(array))
#define STEP (1e12 / HERTZ)
/* Some of the outputs in package.nhl, all timers, all channels, complementary ones, too */
static const struct {
    hal_pwm out;
    int pin;
} outputs[] = {
    {HAL_PWM(PA8, TIM1, 1, 0), PIN_PA8},  {HAL_PWM(PB13, TIM1, 1, 1), PIN_PB13},  {HAL_PWM(PA11, TIM1, 4, 0), PIN_PA11},
    {HAL_PWM(PB1, TIM1, 3, 1), PIN_PB1},  {HAL_PWM(PA5, TIM2, 1, 0), PIN_PA5},    {HAL_PWM(PB11, TIM2, 4, 0), PIN_PB11},
    {HAL_PWM(PB5, TIM3, 2, 0), PIN_PB5},  {HAL_PWM(PB0, TIM3, 3, 0), PIN_PB0},    {HAL_PWM(PB7, TIM4, 2, 0), PIN_PB7},
    {HAL_PWM(PA2, TIM5, 3, 0), PIN_PA2},  {HAL_PWM(PC8, TIM8, 3, 0), PIN_PC8},    {HAL_PWM(PB14, TIM8, 2, 1), PIN_PB14},
    {HAL_PWM(PA2, TIM9, 1, 0), PIN_PA2},  {HAL_PWM(PA3, TIM9, 2, 0), PIN_PA3},    {HAL_PWM(PB8, TIM10, 1, 0), PIN_PB8},
    {HAL_PWM(PB9, TIM11, 1, 0), PIN_PB9}, {HAL_PWM(PB15, TIM12, 2, 0), PIN_PB15}, {HAL_PWM(PA6, TIM13, 1, 0), PIN_PA6},
    {HAL_PWM(PA7, TIM14, 1, 0), PIN_PA7},
};

static void shows(int pin, bool fast, double hertz, double duty) {
    nh_time from = bench_now(b), period = (nh_time)(1e12 / hertz);
    program_runs(4 * period);
    double clock = fast ? HERTZ : HERTZ / 2, unit = (floor(clock / hertz / 65536) + 1) * 1e12 / clock;
    nh_time rise = edge_after(pin, true, from + period), fall = edge_after(pin, false, rise);
    nh_time next = edge_after(pin, true, rise);
    CHECK(next != NH_NEVER);
    CHECK_NEAR((double)(next - rise), 1e12 / hertz, 1.01 * unit);
    CHECK_NEAR((double)(fall - rise), duty * 1e12 / hertz, 1.51 * unit);
}

static void pulse_outputs(void) {
    static const uint32_t hertz[] = {500, 3000, 20000, 1000000};
    for (int i = 0; i < COUNT_OF(outputs); i++) {
        program_start();
        for (int k = 0; k < 4; k++) {
            hal_pwm_set(outputs[i].out, hertz[k], 250);
            program_runs(k ? 21 * NH_MS / 10 : 0); /* the period before this one ends */
            uint8_t timer = outputs[i].out.timer;
            shows(outputs[i].pin, timer == HAL_TIM1 || (timer >= HAL_TIM8 && timer <= HAL_TIM11), hertz[k], 0.25);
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

/* An output that begins without pulses has them soon after it is told to, on a timer of 32 bits as well. */
static void first_nothing(void) {
    static const uint32_t hertz[] = {20000, 0};
    for (int i = 0; i < COUNT_OF(outputs); i++)
        for (int k = 0; k < 2; k++) {
            program_start();
            hal_pwm_set(outputs[i].out, hertz[k], 0);
            program_runs(5 * NH_MS);
            nh_time from = bench_now(b);
            CHECK(!bench_level(b, outputs[i].pin) && edge_after(outputs[i].pin, true, 0) == NH_NEVER);
            hal_pwm_set(outputs[i].out, 20000, 500);
            program_runs(2 * NH_MS);
            CHECK(edge_after(outputs[i].pin, true, from) - from < NH_MS);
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
        shows(PIN_PB4, false, hertz[i], 0.25);
        if (!(i & 1))
            shows(PIN_PB5, false, hertz[i], 0.6);
    }
}

/* Whenever the duty changes, every pulse has one of the two lengths and every period its own. */
static void no_broken_pulse(void) {
    program_start();
    hal_pwm out = HAL_PWM(PB5, TIM3, 2, 0);
    hal_pwm_set(out, 20000, 300);
    uint32_t seed = 4;
    program_runs(110 * NH_US);
    for (int i = 0; i < 300; i++) {
        hal_pwm_set(out, 20000, i & 1 ? 300 : 600);
        program_runs(random_below(&seed, 120000000));
    }
    nh_time rise = edge_after(PIN_PB5, true, 0);
    for (int n = 0;; n++) {
        nh_time fall = edge_after(PIN_PB5, false, rise), next = edge_after(PIN_PB5, true, fall);
        if (next == NH_NEVER) {
            CHECK(n > 300);
            break;
        }
        CHECK_NEAR((double)(next - rise), 50e6, 10); /* cycles are whole femtoseconds */
        double length = (double)(fall - rise);
        CHECK(fabs(length - 15e6) < 2 * STEP || fabs(length - 30e6) < 2 * STEP);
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
    } inputs[] = {INPUT(PA0, 0),  INPUT(PA1, 1),  INPUT(PA2, 2),  INPUT(PA3, 3), INPUT(PA4, 4),  INPUT(PA5, 5),
                  INPUT(PA6, 6),  INPUT(PA7, 7),  INPUT(PB0, 8),  INPUT(PB1, 9), INPUT(PC0, 10), INPUT(PC1, 11),
                  INPUT(PC2, 12), INPUT(PC3, 13), INPUT(PC4, 14), INPUT(PC5, 15)};
    program_start();
    for (int i = 0; i < 16; i++)
        bench_volts(b, inputs[i].pin, 0.1 + 0.19 * i);
    for (int i = 0; i < 16; i++)
        CHECK_NEAR(hal_adc_read(inputs[i].in), round((0.1 + 0.19 * i) / 3.3 * 4096) * 65535 / 4095, 1);
    bench_volts(b, PIN_PA0, 3.3);
    CHECK(hal_adc_read(inputs[0].in) == 65535);
    bench_volts(b, PIN_PA0, 0);
    CHECK(hal_adc_read(inputs[0].in) == 0);
}

static void supply(void) {
    static const double volts[] = {3.3, 3.0, 2.7, 3.6};
    for (int i = 0; i < 4; i++) {
        program_start();
        static const int supplies[] = {PIN_VDD_19, PIN_VDDA, PIN_VBAT};
        for (int k = 0; k < 3; k++)
            bench_volts(b, supplies[k], volts[i]);
        CHECK_NEAR(hal_supply_mv(), volts[i] * 1000, 3);
        rig_end();
    }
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
    } some[] = {{HAL_ENCODER(PA0, PA1, TIM2), PIN_PA0, PIN_PA1},
                {HAL_ENCODER(PA6, PA7, TIM3), PIN_PA6, PIN_PA7},
                {HAL_ENCODER(PB6, PB7, TIM4), PIN_PB6, PIN_PB7},
                {HAL_ENCODER(PC6, PC7, TIM8), PIN_PC6, PIN_PC7}};
    for (int i = 0; i < 4; i++) {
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
    RUN(clocks_of_two);
    RUN(pins);
    RUN(reset_reasons);
    RUN(serial_ports);
    RUN(full_ring);
    RUN(pulse_outputs);
    RUN(first_nothing);
    RUN(shared_timer);
    RUN(no_broken_pulse);
    RUN(converters);
    RUN(supply);
    RUN(encoders);
    return verdict();
}
