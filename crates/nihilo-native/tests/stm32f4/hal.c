/* hal.h against what it promises. */
#include "program.h"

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

int main(void) {
    RUN(clocks);
    RUN(time_goes_on);
    RUN(late_ticks);
    RUN(waits);
    RUN(pins);
    RUN(reset_reasons);
    RUN(serial_ports);
    RUN(full_ring);
    return verdict();
}
