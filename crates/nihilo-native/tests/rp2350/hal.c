/* hal.c - hal.h and hal_timer.h against what they promise. */
#include "program.h"

#include "hal_timer.h"

#include <string.h>

static void clocks(void) {
    program_start();
    CHECK_NEAR(rig_hertz(), RIG_HERTZ, ROUNDED);
    CHECK(hal_reset_reason() == HAL_RESET_POWER);
    uint32_t ms = hal_millis(), us = hal_micros(), seed = 1;
    nh_time from = bench_now(b);
    for (int i = 0; i < 300; i++) {
        program_runs(random_below(&seed, 100000000)); /* up to 0.1 ms */
        double gone = (double)(bench_now(b) - from) * 1e-12;
        CHECK_NEAR((double)(hal_micros() - us), gone * 1e6, 1.5);
        CHECK_NEAR((double)(hal_millis() - ms), gone * 1e3, 1.01);
    }
}

static void waits(void) {
    program_start();
    static const uint32_t us[] = {0, 1, 10, 777, 5000};
    for (int i = 0; i < 5; i++) {
        nh_time from = bench_now(b);
        hal_delay_us(us[i]);
        double took = (double)(bench_now(b) - from) * 1e-6;
        CHECK(took >= us[i] && took <= us[i] + 1.2);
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
    static const uint32_t hertz[] = {10, 100, 997, 1000, 10000, 48000, RIG_HERTZ / 1000};
    for (int i = 0; i < 7; i++) {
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
    beat_works = RIG_HERTZ / 10000 * 7 / 2; /* 3.5 periods of 0.1 ms */
    CHECK(hal_every(10000, beat, &beats) == HAL_OK);
    program_runs(4 * NH_MS);
    CHECK(beats == 10); /* every fourth */
    for (int i = 1; i < 10; i++)
        CHECK_NEAR((double)(beat_at[i] - beat_at[i - 1]), 0.4e9, 0.1e6);
}

/* What a program reads some cycles later: a level needs two to get from the pad to the core (rises_ in
 * examples/truth/records/rp2040-pins-silicon-b2.txt), and calls of the driver take no time here. */
static bool reads(hal_pin pin) {
    run_for(100 * NH_NS);
    return hal_pin_read(pin);
}

static void pins(void) {
    static const struct {
        hal_pin pin;
        int at;
    } some[] = {{HAL_GPIO0, PIN_GPIO0}, {HAL_GPIO14, PIN_GPIO14}, {HAL_GPIO25, PIN_GPIO25}, {HAL_GPIO29, PIN_GPIO29}};
    for (int i = 0; i < 4; i++) {
        program_start();
        hal_pin pin = some[i].pin;
        int at = some[i].at;
        hal_pin_mode(pin, HAL_IN_PULLUP);
        CHECK(reads(pin));
        bench_wire(b, at, NH_LOW);
        CHECK(!reads(pin));
        bench_wire(b, at, NH_Z);
        hal_pin_mode(pin, HAL_IN_PULLDOWN);
        CHECK(!reads(pin));
        bench_wire(b, at, NH_HIGH);
        CHECK(reads(pin));
        bench_wire(b, at, NH_Z);
        hal_pin_mode(pin, HAL_IN);
        CHECK(bench_pulls(b, at) == NH_Z && bench_drives(b, at) == NH_Z);
        hal_pin_mode(pin, HAL_OUT);
        hal_pin_write(pin, true);
        CHECK(bench_drives(b, at) == NH_HIGH && reads(pin));
        hal_pin_write(pin, false);
        CHECK(bench_drives(b, at) == NH_LOW && !reads(pin));
        hal_pin_write(pin, true);
        hal_pin_mode(pin, HAL_OUT_OPEN_DRAIN);
        hal_pin_write(pin, true);
        CHECK(bench_drives(b, at) == NH_Z);
        hal_pin_write(pin, false);
        CHECK(bench_drives(b, at) == NH_LOW);
        hal_pin_mode(pin, HAL_ANALOG);
        CHECK(bench_drives(b, at) == NH_Z && bench_pulls(b, at) == NH_Z);
    }
}

/* What was written before a mode is chosen does not come out in between. */
static void no_glitch(void) {
    program_start();
    hal_pin_write(HAL_GPIO5, true);
    const bench_edge *edges;
    int before = bench_edges(b, &edges);
    hal_pin_mode(HAL_GPIO5, HAL_OUT);
    int after = bench_edges(b, &edges);
    CHECK(after - before == 1 && edges[before].high);
}

/* UART0 on GPIO0 and 1, UART1 on other pins, wired across */
static void crossed(int pin, bool high) {
    if (pin == PIN_GPIO0 || pin == RIG_UART1_TX)
        bench_wire(b, pin == PIN_GPIO0 ? RIG_UART1_RX : PIN_GPIO1, high ? NH_HIGH : NH_LOW);
}
static void serial(void) {
    static const uint32_t bauds[] = {2400, 9600, 115200, 1000000};
    static const hal_uart left = HAL_UART(GPIO0, GPIO1, UART0), right = RIG_UART1;
    for (int i = 0; i < 4; i++) {
        program_start();
        watch(crossed);
        bench_wire(b, PIN_GPIO1, NH_HIGH);
        bench_wire(b, RIG_UART1_RX, NH_HIGH);
        hal_uart_init(left, bauds[i]);
        hal_uart_init(right, bauds[i]);
        program_runs(NH_MS);
        char text[101], got[101] = {0};
        for (int k = 0; k < 100; k++)
            text[k] = (char)(' ' + (k * 7 + i) % 90);
        text[100] = 0;
        nh_time from = bench_now(b);
        hal_uart_puts(left, text);
        hal_uart_puts(right, "back");
        program_runs(NH_S * 1100 / bauds[i] + NH_MS);
        for (int k = 0; k < 100; k++)
            got[k] = (char)hal_uart_get(right);
        CHECK(!strcmp(text, got) && hal_uart_get(right) == -1);
        for (int k = 0; k < 4; k++)
            CHECK(hal_uart_get(left) == "back"[k]);
        CHECK(bench_now(b) - from < NH_S * 2200 / bauds[i] + 2 * NH_MS);
        rig_end();
    }
}

/* What the other end does not expect is dropped and counted, and a frame is as long as its bits are. */
static void frames(void) {
    static const hal_uart left = HAL_UART(GPIO0, GPIO1, UART0), right = RIG_UART1;
    program_start();
    watch(crossed);
    bench_wire(b, PIN_GPIO1, NH_HIGH);
    bench_wire(b, RIG_UART1_RX, NH_HIGH);
    CHECK(hal_uart_format(left, 'E', 1) == HAL_ERANGE);
    hal_uart_init(left, 100000);
    hal_uart_init(right, 100000);
    CHECK(hal_uart_format(left, 'e', 1) == HAL_ERANGE && hal_uart_format(left, 'E', 3) == HAL_ERANGE);
    static const struct {
        char parity;
        int stop_bits, bits;
    } formats[] = {{'E', 1, 11}, {'O', 1, 11}, {'N', 2, 11}, {'E', 2, 12}, {'O', 2, 12}, {'N', 1, 10}};
    for (int i = 0; i < 6; i++) {
        CHECK(hal_uart_format(left, formats[i].parity, formats[i].stop_bits) == HAL_OK);
        CHECK(hal_uart_format(right, formats[i].parity, formats[i].stop_bits) == HAL_OK);
        nh_time from = bench_now(b);
        hal_uart_puts(left, "0123456789");
        CHECK(hal_uart_format(left, formats[i].parity, formats[i].stop_bits) == HAL_OK); /* waits for the end */
        CHECK_NEAR((double)(bench_now(b) - from) * 1e-6, 100.0 * formats[i].bits, 15);
        program_runs(NH_MS);
        for (int k = 0; k < 10; k++)
            CHECK(hal_uart_get(right) == '0' + k);
        CHECK(hal_uart_get(right) == -1 && hal_uart_damaged(right) == 0);
    }
    CHECK(hal_uart_format(right, 'E', 1) == HAL_OK);
    hal_uart_puts(left, "f"); /* four ones, and the stop bit stands where a 0 belongs */
    program_runs(NH_MS);
    CHECK(hal_uart_format(left, 'O', 1) == HAL_OK);
    hal_uart_puts(left, "x");
    program_runs(NH_MS);
    CHECK(hal_uart_get(right) == -1 && hal_uart_damaged(right) == 2);
    CHECK(hal_uart_format(left, 'E', 1) == HAL_OK);
    hal_uart_puts(left, "y");
    program_runs(NH_MS);
    CHECK(hal_uart_get(right) == 'y' && hal_uart_damaged(right) == 2);
    hal_uart_init(right, 100000);
    CHECK(hal_uart_damaged(right) == 0);
    rig_end();
}

static void waves(int pin, double hertz, double part, double error) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges);
    nh_time last[3] = {0};
    bool level[3];
    int found = 0;
    for (int i = n - 1; i >= 0 && found < 3; i--)
        if (edges[i].pin == pin) {
            last[found] = edges[i].at;
            level[found++] = edges[i].high;
        }
    CHECK(found == 3);
    double period = (double)(last[0] - last[2]), high = (double)(level[0] ? last[1] - last[2] : last[0] - last[1]);
    CHECK_NEAR(1e12 / period, hertz, hertz * error);
    CHECK_NEAR(high / period, part, error + 7e3 / period);
}
static void pwm(void) {
    static const uint32_t hertz[] = {9, 200, 1000, 20000, 100000, 1000000};
    for (int i = 0; i < 6; i++) {
        program_start();
        hal_pwm_set((hal_pwm){HAL_GPIO16}, hertz[i], 250);
        hal_pwm_set((hal_pwm){HAL_GPIO17}, hertz[i], 700);
        program_runs(4 * NH_S / hertz[i] + 10 * NH_US);
        waves(PIN_GPIO16, hertz[i], 0.25, 0.001);
        waves(PIN_GPIO17, hertz[i], 0.7, 0.001);
        hal_pwm_set((hal_pwm){HAL_GPIO16}, hertz[i], 0);
        hal_pwm_set((hal_pwm){HAL_GPIO17}, hertz[i], 1000);
        program_runs(2 * NH_S / hertz[i]);
        CHECK(bench_drives(b, PIN_GPIO16) == NH_LOW && bench_drives(b, PIN_GPIO17) == NH_HIGH);
        rig_end();
    }
}

/* Whenever a new value comes, no period has another length and no pulse a third one. */
static nh_time rose, fell;
static int pulses, odd;
static void check_pulse(int pin, bool high) {
    if (pin != PIN_GPIO2)
        return;
    nh_time now = bench_now(b);
    if (high) {
        double period = rose ? (double)(now - rose) * 1e-6 : 50;
        odd += period < 49.9 || period > 50.1;
        rose = now;
    } else if (rose) {
        double part = (double)(now - rose) * 1e-6 / 50;
        pulses++;
        odd += !((part > 0.299 && part < 0.301) || (part > 0.799 && part < 0.801));
    }
    fell = now;
}
static void pwm_changes_between_periods(void) {
    program_start();
    rose = fell = 0;
    pulses = odd = 0;
    watch(check_pulse);
    uint32_t seed = 3;
    for (int i = 0; i < 300; i++) {
        hal_pwm_set((hal_pwm){HAL_GPIO2}, 20000, i % 2 ? 300 : 800);
        program_runs(random_below(&seed, 90) * NH_US);
    }
    CHECK(pulses > 200 && !odd);
}

static void adc(void) {
    program_start();
    static const double volts[] = {0, 0.5, 1.65, 3, 3.3};
    static const int at[] = {PIN_GPIO26, PIN_GPIO27, PIN_GPIO28, PIN_GPIO29};
    for (int n = 0; n < 4; n++)
        for (int i = 0; i < 5; i++) {
            bench_volts(b, at[n], volts[i]);
            CHECK_NEAR(hal_adc_read((hal_adc){(hal_pin)(HAL_GPIO26 + n)}), volts[i] / 3.3 * 65535, 17);
        }
}

static void watchdog(void) {
    program_start();
    hal_watchdog_start(100);
    for (int i = 0; i < 5; i++) {
        program_runs(90 * NH_MS);
        hal_watchdog_feed();
    }
    CHECK(rig_runs());
    run_for(99 * NH_MS);
    CHECK(rig_runs());
    run_for(2 * NH_MS);
    CHECK(!rig_runs());
    run_for(10 * NH_MS);
    CHECK(rig_runs());
    rig_restarted();
    hal_init();
    CHECK(hal_reset_reason() == HAL_RESET_WATCHDOG);
    CHECK_NEAR(rig_hertz(), RIG_HERTZ, ROUNDED);
}

static void other_reasons(void) {
    program_start();
    bench_wire(b, PIN_RUN, NH_LOW);
    run_for(NH_MS);
    bench_wire(b, PIN_RUN, NH_Z);
    run_for(10 * NH_MS);
    rig_restarted();
    hal_init();
    CHECK(hal_reset_reason() == HAL_RESET_PIN);
    /* The core starts itself anew while all blocks run on. */
    hal_uart_init(HAL_UART(GPIO0, GPIO1, UART0), 115200);
    hal_pwm_set((hal_pwm){HAL_GPIO16}, 1000, 500);
    set(0xe000ed0c, 0x05fa0004);
    run_for(10 * NH_MS);
    CHECK(rig_runs());
    rig_restarted();
    hal_init();
    CHECK(hal_reset_reason() == HAL_RESET_SOFTWARE);
    CHECK_NEAR(rig_hertz(), RIG_HERTZ, ROUNDED);
    CHECK(bench_drives(b, PIN_GPIO16) == NH_Z);
}

int main(void) {
    RUN(clocks);
    RUN(waits);
    RUN(every);
    RUN(late_beats_are_left_out);
    RUN(pins);
    RUN(no_glitch);
    RUN(serial);
    RUN(frames);
    RUN(pwm);
    RUN(pwm_changes_between_periods);
    RUN(adc);
    RUN(watchdog);
    RUN(other_reasons);
    return verdict();
}
