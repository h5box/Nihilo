/* hal_pin_mode(), hal_pin_write() and hal_pin_read() on every pin. */
#include "calls.h"

#include <stdio.h>

enum { IN, IN_PULLUP, IN_PULLDOWN, OUT, OUT_OPEN_DRAIN, ANALOG }; /* hal_mode */

static const int pins[] = {PIN_PA1, PIN_PA2, PIN_PC0, PIN_PC1, PIN_PC2, PIN_PC3, PIN_PC4, PIN_PC5,
                           PIN_PC6, PIN_PC7, PIN_PD0, PIN_PD2, PIN_PD3, PIN_PD4, PIN_PD5, PIN_PD6};
enum { PINS = sizeof pins / sizeof *pins };

static void mode(int pin, int m) {
    call(CALL_PIN_MODE, pin_code(pin), (uint32_t)m, 0, 0);
}
static void put(int pin, bool high) {
    call(CALL_PIN_WRITE, pin_code(pin), high, 0, 0);
}
static bool seen(int pin) {
    return call(CALL_PIN_READ, pin_code(pin), 0, 0, 0);
}

/* After hal_init() nothing is driven, and only the debug pin is held. */
TEST(after_the_start) {
    board_on(firmware[0]);
    for (int i = 0; i < PINS; i++) {
        CHECK(bench_drives(b, pins[i]) == NH_Z);
        CHECK(bench_pulls(b, pins[i]) == NH_Z);
    }
    CHECK(bench_drives(b, PIN_PD1) == NH_Z && bench_pulls(b, PIN_PD1) == NH_HIGH);
    /* RM 7.3.2.1, SWCFG: with 100b nobody could program the board a second time. */
    CHECK(!(get(AFIO_PCFR1) >> 24 & 7));
}

TEST(every_pin_in_every_mode) {
    board_on(firmware[0]);
    for (int i = 0; i < PINS; i++) {
        int pin = pins[i];
        mode(pin, IN_PULLUP);
        CHECK(bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == NH_HIGH && seen(pin));
        bench_wire(b, pin, NH_LOW);
        CHECK(!seen(pin));
        bench_wire(b, pin, NH_Z);
        mode(pin, IN_PULLDOWN);
        CHECK(bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == NH_LOW && !seen(pin));
        bench_wire(b, pin, NH_HIGH);
        CHECK(seen(pin));
        mode(pin, IN);
        CHECK(bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == NH_Z && seen(pin));
        bench_wire(b, pin, NH_LOW);
        CHECK(!seen(pin));
        bench_wire(b, pin, NH_Z);

        put(pin, true); /* before it is an output: that is how it starts */
        mode(pin, OUT);
        CHECK(bench_drives(b, pin) == NH_HIGH && seen(pin));
        put(pin, false);
        CHECK(bench_drives(b, pin) == NH_LOW && !seen(pin));

        mode(pin, OUT_OPEN_DRAIN);
        CHECK(bench_drives(b, pin) == NH_LOW);
        put(pin, true);
        CHECK(bench_drives(b, pin) == NH_Z);
        bench_wire(b, pin, NH_LOW); /* somebody else */
        CHECK(!seen(pin));
        bench_wire(b, pin, NH_Z);
        mode(pin, ANALOG);
        CHECK(bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == NH_Z);
    }
}

/* The others stay as they are. */
TEST(each_pin_for_itself) {
    board_on(firmware[0]);
    for (int i = 0; i < PINS; i++) {
        put(pins[i], i % 3 == 0);
        mode(pins[i], OUT);
    }
    uint32_t seed = 5;
    bool level[PINS];
    for (int i = 0; i < PINS; i++)
        level[i] = i % 3 == 0;
    for (int n = 0; n < 200; n++) {
        int i = (int)random_below(&seed, PINS);
        level[i] = random_below(&seed, 2);
        put(pins[i], level[i]);
        for (int k = 0; k < PINS; k++)
            CHECK(bench_drives(b, pins[k]) == (level[k] ? NH_HIGH : NH_LOW));
    }
}

static void never_high(void) {
    CHECK(bench_drives(b, PIN_PC3) != NH_HIGH);
}

/* From one mode to another, the pin does nothing that is meant for neither. */
TEST(no_glitch_between_modes) {
    board_on(firmware[0]);
    /* A low output becomes an input with a pull-up. It must not push against somebody who
     * holds the line low. */
    mode(PIN_PC3, OUT);
    rig_wires(never_high);
    nh_time from = bench_now(b);
    mode(PIN_PC3, IN_PULLUP);
    CHECK(edges_of(PIN_PC3, from, NH_NEVER) == 1); /* up, once */
    rig_wires(NULL);
    /* An input with pull-up becomes an output that starts high. */
    from = bench_now(b);
    put(PIN_PC3, true);
    mode(PIN_PC3, OUT);
    CHECK(edges_of(PIN_PC3, from, NH_NEVER) == 0);
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    RUN(after_the_start);
    RUN(every_pin_in_every_mode);
    RUN(each_pin_for_itself);
    RUN(no_glitch_between_modes);
    puts("ok");
}
