/* hal_i2c_init(), hal_i2c_write() and hal_i2c_read() on a bus as UM10204 describes it, with
 * targets that misbehave. */
#include "bus.h"
#include "calls.h"

#include <stdio.h>
#include <string.h>

enum { OK = 0, ENACK = -1, ETIMEOUT = -2, EBUS = -3 }; /* hal.h */

static uint32_t sda, scl; /* the pins for the firmware */
static int lines[2];      /* and for the bench */
static double clock_error;

static void board_with_bus(int scl_pin, int sda_pin, uint32_t hertz, nh_time rise) {
    rig_new(firmware[0]);
    bench_stimulus(b, STIM_CLOCK_ERROR, clock_error);
    bench_power(b, true);
    reaches("main");
    run_for(5 * NH_MS);
    bus_connect(scl_pin, sda_pin, rise);
    bus_target_at(0x44);
    lines[BUS_SCL] = scl_pin;
    lines[BUS_SDA] = sda_pin;
    sda = pin_code(sda_pin);
    scl = pin_code(scl_pin);
    call(CALL_I2C_INIT, sda, scl, hertz, 0);
}
static void board(void) {
    board_with_bus(PIN_PC2, PIN_PC1, 400000, 100 * NH_NS);
}

static int transfer(int function, uint32_t address, uint32_t n) {
    return (int32_t)call(function, sda, scl, address, n);
}
static int send(uint32_t address, const char *text) {
    put_data(text, (int)strlen(text));
    return transfer(CALL_I2C_WRITE, address, (uint32_t)strlen(text));
}
static int ask(uint32_t address, uint32_t n) {
    return transfer(CALL_I2C_READ, address, n);
}

/* The bus is free, and the chip holds nothing. */
static void is_free(void) {
    CHECK(bus_level(BUS_SCL) && bus_level(BUS_SDA));
    CHECK(bench_drives(b, lines[BUS_SDA]) != NH_LOW && bench_drives(b, lines[BUS_SCL]) != NH_LOW);
}

/* It works again after whatever was before. That a target must first be freed is allowed. */
static void works(void) {
    nh_time from = bench_now(b);
    target.gives[0] = 0x5a, target.gives[1] = 0x00, target.gives[2] = 0xff;
    CHECK(ask(0x44, 3) == OK);
    const char *seen = strstr(bus_text(from), "S 89");
    CHECK(seen && !strcmp(seen, "S 89+ 5a+ 00+ ff- P"));
    from = bench_now(b);
    CHECK(send(0x44, "\x2c\x06") == OK);
    bus_saw(from, "S 88+ 2c+ 06+ P");
    is_free();
}

/* ------------------------------------------------------------------ timing */

/* Every bit pattern goes over the bus, at the edges of the oscillator and of the wires. The
 * display demands 300 ns of hold time besides (facts/oled-096-i2c.json). */
TEST(timing) {
    static const struct {
        uint32_t hertz;
        int khz;
        nh_time rise;
        double least; /* kHz that it must reach nevertheless */
    } list[] = {
        {400000, 400, 0, 265},    {400000, 400, 300 * NH_NS, 250}, {100000, 100, 0, 85},
        {100000, 100, NH_US, 77}, {1000000, 400, 0, 265},          {50000, 100, 0, 45},
        {330000, 400, 0, 250},
    };
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++)
        for (int e = -1; e <= 1; e++) {
            clock_error = 0.022 * e;
            board_with_bus(PIN_PC2, PIN_PC1, list[i].hertz, list[i].rise);
            target.delay = list[i].khz == 400 ? 900 * NH_NS : 3450 * NH_NS; /* tVD;DAT */
            nh_time from = bench_now(b);
            uint8_t bytes[24], back[24];
            uint32_t seed = i + 1;
            for (int k = 0; k < 24; k++)
                bytes[k] = target.gives[k] = (uint8_t)random_below(&seed, 256);
            put_data(bytes, 24);
            CHECK(transfer(CALL_I2C_WRITE, 0x44, 24) == OK);
            CHECK(target.count == 24 && !memcmp(target.taken, bytes, 24));
            CHECK(ask(0x44, 24) == OK);
            get_data(back, 24);
            CHECK(!memcmp(target.gives, back, 24));
            bus_check(from, list[i].khz);
            bus_times m = bus_measure(from);
            CHECK(m.hold >= 300 && m.period >= 1e9 / list[i].hertz);
            /* These wires jump, but the standard counts from 30 and 70 % of the supply. The
             * pin may take 0.19 * (VDD - 2.7) + 0.65 V for a high level already. From there to
             * 70 % a wire that rises as slowly as allowed takes 1.14 of its rise time. */
            double slowest = list[i].khz == 400 ? 300 : 1000;
            CHECK(m.high - 1.14 * slowest >= (list[i].khz == 400 ? 600 : 4000));
            CHECK(m.setup - slowest >= (list[i].khz == 400 ? 100 : 250));
            /* The mean of a byte in the middle of a transfer */
            nh_time first = 0, last = 0;
            for (int n = 0; n < 100; n++) {
                nh_time t = edge_of(PIN_PC2, true, from, 20 + n);
                first = n ? first : t;
                last = t;
            }
            double khz = 99 / ((double)(last - first) / 1e9);
            CHECK(khz > list[i].least);
        }
    clock_error = 0;
}

/* A stream of bytes comes in meanwhile, and its interrupts fall into every phase. */
TEST(interrupts) {
    uint32_t seed = 5;
    for (int i = 0; i < 12; i++) {
        int khz = i % 4 ? 400 : 100;
        board_with_bus(PIN_PC2, PIN_PC1, (uint32_t)khz * 1000, khz == 400 ? 300 * NH_NS : NH_US);
        call(CALL_UART_INIT, pin_code(PIN_PD5), pin_code(PIN_PD6), 115200, 0);
        uint8_t noise[60], bytes[24], back[24];
        for (int k = 0; k < 60; k++)
            noise[k] = (uint8_t)random_below(&seed, 256);
        for (int k = 0; k < 24; k++)
            bytes[k] = target.gives[k] = (uint8_t)random_below(&seed, 256);
        put_data(bytes, 24);
        nh_time from = bench_now(b);
        line_sends(PIN_PD6, 1e12 / 115200, noise, 60);
        CHECK(transfer(CALL_I2C_WRITE, 0x44, 24) == OK && !memcmp(target.taken, bytes, 24));
        CHECK(ask(0x44, 24) == OK);
        get_data(back, 24);
        CHECK(!memcmp(target.gives, back, 24));
        bus_check(from, khz);
        CHECK(bus_measure(from).hold >= 300);
        CHECK(run_until(line_is_idle, 10 * NH_MS));
    }
}

/* An interrupt at every cycle of a bit, where SDA rises as slowly as it may and SCL at once. */
TEST(interrupt_at_any_cycle) {
    board();
    bus_rises(BUS_SDA, 300 * NH_NS);
    bus_rises(BUS_SCL, 0);
    for (uint32_t cycle = 0; cycle < 360; cycle++) {
        put_data("\xaa", 1);
        order(CALL_I2C_WRITE, sda, scl, 0x44, 1);
        nh_time from = reaches("hal_i2c_write");
        set(STK_CMPLR, get(STK_CNTL) + 2000 + cycle);
        CHECK(run_until(is_done, 2 * NH_MS));
        run_for(NH_US);
        CHECK(word_of("result", 0) == OK && target.taken[0] == 0xaa);
        bus_check(from, 400);
        CHECK(bus_measure(from).hold >= 300);
    }
}

/* The other pins of the hardware unit, and any others, on one port or on two */
TEST(any_two_pins) {
    static const int pairs[][2] = {{PIN_PC5, PIN_PC6}, {PIN_PD3, PIN_PD2}, {PIN_PD3, PIN_PC4}, {PIN_PA1, PIN_PD6}};
    for (int i = 0; i < 4; i++) {
        board_with_bus(pairs[i][0], pairs[i][1], 400000, 100 * NH_NS);
        works();
        rig_end();
    }
}

/* -------------------------------------------------------------- acknowledge */

TEST(nobody_answers) {
    board();
    nh_time from = bench_now(b);
    CHECK(send(0x45, "\x01\x02") == ENACK);
    bus_saw(from, "S 8a- P");
    from = bench_now(b);
    CHECK(ask(0x45, 2) == ENACK);
    bus_saw(from, "S 8b- P");
    works();
}

TEST(a_byte_is_refused) {
    board();
    target.accepts = 2;
    nh_time from = bench_now(b);
    CHECK(send(0x44, "\x01\x02\x03\x04") == ENACK);
    bus_saw(from, "S 88+ 01+ 02+ 03- P");
    target.accepts = -1;
    works();
}

/* Is somebody there? A target that has answered to a read sends its first byte unasked. */
TEST(no_bytes_at_all) {
    board();
    nh_time from = bench_now(b);
    CHECK(transfer(CALL_I2C_WRITE, 0x44, 0) == OK);
    bus_saw(from, "S 88+ P");
    static const uint8_t first[] = {0xff, 0x00, 0x7f, 0x01};
    for (unsigned i = 0; i < sizeof first; i++) {
        target.gives[0] = first[i];
        CHECK(ask(0x44, 0) == OK);
        is_free();
    }
    works();
}

/* A transfer as long as the buffer. */
TEST(long_transfers) {
    board();
    uint8_t bytes[DATA];
    for (int i = 0; i < DATA; i++)
        bytes[i] = (uint8_t)(i * 7 + (i >> 8));
    put_data(bytes, DATA);
    CHECK(transfer(CALL_I2C_WRITE, 0x44, DATA) == OK);
    CHECK(target.count == DATA);
    for (int i = 0; i < 256; i++)
        CHECK(target.taken[i] == bytes[256 + i]);
    works();
}

/* ------------------------------------------------------------------- clock */

TEST(a_target_stretches_the_clock) {
    board();
    static const nh_time list[] = {NH_US, 10 * NH_US, 45 * NH_US, 120 * NH_US, 900 * NH_US, 4500 * NH_US};
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        target.stretch = list[i];
        nh_time from = bench_now(b);
        works();
        bus_check(from, 400);
        CHECK(bench_now(b) - from < 10 * list[i] + 12 * NH_MS);
    }
}

static void stuck(int line) {
    bus_pull(1, line, true);
}
static void loose(int line) {
    bus_pull(1, line, false);
}
static void stick_later(void *line) {
    stuck((int)(intptr_t)line);
}

/* SCL short to ground, before a transfer and at any moment of one. It is given up after a
 * few milliseconds, and the core sleeps meanwhile. */
TEST(clock_is_stuck) {
    board();
    uint32_t seed = 3;
    for (int n = 0; n < 40; n++) {
        put_data("\x01\x02\x03", 3);
        order(n & 1 ? CALL_I2C_WRITE : CALL_I2C_READ, sda, scl, 0x44, 3);
        reaches(n & 1 ? "hal_i2c_write" : "hal_i2c_read");
        nh_time when = n < 2 ? 0 : random_below(&seed, 90000) * NH_NS, from = bench_now(b);
        at(from + when, stick_later, (void *)BUS_SCL);
        uint64_t before = instructions();
        CHECK(run_until(is_done, 20 * NH_MS));
        CHECK((int32_t)word_of("result", 0) == ETIMEOUT);
        CHECK(bench_now(b) - from < 8 * NH_MS && instructions() - before < 12000);
        CHECK(bench_drives(b, PIN_PC1) == NH_Z && bench_drives(b, PIN_PC2) == NH_Z);
        loose(BUS_SCL);
        run_for(10 * NH_US);
        works();
    }
}

/* SCL is still held when a transfer is asked for. After it has risen, START has to wait for
 * the set-up time. */
TEST(clock_is_held_before_a_start) {
    board_with_bus(PIN_PC2, PIN_PC1, 100000, NH_US);
    for (int us = 1; us < 3000; us = us * 5 / 2) {
        stuck(BUS_SCL);
        order(CALL_I2C_READ, sda, scl, 0x44, 1);
        nh_time from = reaches("hal_i2c_read");
        CHECK(from > 0);
        run_for((nh_time)us * NH_US);
        loose(BUS_SCL);
        CHECK(run_until(is_done, 5 * NH_MS) && (int32_t)word_of("result", 0) == OK);
        nh_time start = edge_of(lines[BUS_SDA], false, from, 0);
        CHECK(start - edge_of(lines[BUS_SCL], true, from, 0) >= 4700 * NH_NS);
    }
}

/* -------------------------------------------------------------------- data */

/* SDA short to ground. */
TEST(data_is_stuck) {
    board();
    uint32_t seed = 4;
    for (int n = 0; n < 40; n++) {
        put_data("\x81\xfe\x03", 3);
        order(n & 1 ? CALL_I2C_WRITE : CALL_I2C_READ, sda, scl, 0x44, 3);
        reaches(n & 1 ? "hal_i2c_write" : "hal_i2c_read");
        nh_time when = n < 2 ? 0 : random_below(&seed, 90000) * NH_NS, from = bench_now(b);
        target.gives[0] = target.gives[1] = target.gives[2] = 0;
        at(from + when, stick_later, (void *)BUS_SDA);
        CHECK(run_until(is_done, 20 * NH_MS));
        CHECK((int32_t)word_of("result", 0) == EBUS && bench_now(b) - from < 2 * NH_MS);
        CHECK(bench_drives(b, PIN_PC1) == NH_Z && bench_drives(b, PIN_PC2) == NH_Z);
        loose(BUS_SDA);
        run_for(10 * NH_US);
        works();
    }
}

static void press(void *arg) {
    (void)arg;
    bench_wire(b, PIN_PD7, NH_LOW);
}
static void let_go(void *arg) {
    (void)arg;
    bench_wire(b, PIN_PD7, NH_Z);
}

/* The chip is reset in the middle of a transfer, and the target still waits for clocks. If it
 * is giving zeros it holds SDA. The next program must get by with that. */
TEST(reset_in_the_middle) {
    board();
    uint32_t seed = 9;
    int held = 0;
    for (int n = 0; n < 60; n++) {
        target.gives[0] = 0x00, target.gives[1] = 0x80, target.gives[2] = 0x01;
        put_data("\x01\x02\x03", 3);
        order(n % 4 ? CALL_I2C_READ : CALL_I2C_WRITE, sda, scl, 0x44, 3);
        nh_time from = reaches(n % 4 ? "hal_i2c_read" : "hal_i2c_write");
        at(from + random_below(&seed, 100000) * NH_NS, press, NULL);
        at(from + 110 * NH_US, let_go, NULL);
        run_for(111 * NH_US);
        held += !bus_level(BUS_SDA);
        reaches("main");
        run_for(3 * NH_MS);
        call(CALL_I2C_INIT, sda, scl, 400000, 0);
        works();
    }
    CHECK(held > 10);
}

static void vanish(void *arg) {
    (void)arg;
    target.gone = true;
    bus_pull(7, BUS_SDA, false);
    bus_pull(7, BUS_SCL, false);
}

/* The target disappears at any moment: a write notices at the next acknowledge, a read gets
 * ones, for which the drivers have their checksums. */
TEST(target_disappears) {
    board();
    uint32_t seed = 11;
    int noticed = 0;
    for (int n = 0; n < 60; n++) {
        put_data("\x01\x02\x03", 3);
        target.gives[0] = 0x12, target.gives[1] = 0x34, target.gives[2] = 0x56;
        target.stretch = n % 3 ? 0 : 20 * NH_US;
        order(n & 1 ? CALL_I2C_WRITE : CALL_I2C_READ, sda, scl, 0x44, 3);
        nh_time from = reaches(n & 1 ? "hal_i2c_write" : "hal_i2c_read");
        at(from + random_below(&seed, 100000) * NH_NS, vanish, NULL);
        CHECK(run_until(is_done, 2 * NH_MS));
        run_for(NH_US);
        int e = (int32_t)word_of("result", 0);
        CHECK(e == OK || e == ENACK);
        uint8_t got[3];
        get_data(got, 3);
        CHECK(n & 1 || e || got[2] == 0x56 || (got[2] | 0x56) == 0xff || got[2] > 0x56);
        noticed += e == ENACK;
        is_free();
        const char *seen = bus_text(from);
        CHECK(!strcmp(seen + strlen(seen) - 2, " P"));
        CHECK(ask(0x44, 1) == ENACK);
        bus_target_at(0x44);
        works();
    }
    CHECK(noticed > 15);
}

/* Somebody else pulls SDA low while the chip sends a one: a second controller, or a fault. */
TEST(a_one_becomes_a_zero) {
    board();
    order(CALL_I2C_WRITE, sda, scl, 0x44, 3);
    put_data("\xff\xff\xff", 3);
    nh_time from = reaches("hal_i2c_write");
    CHECK(from > 0);
    run_for(40 * NH_US);
    stuck(BUS_SDA);
    run_for(10 * NH_US);
    loose(BUS_SDA);
    CHECK(run_until(is_done, 2 * NH_MS));
    CHECK((int32_t)word_of("result", 0) == EBUS);
    run_for(NH_US);
    is_free();
    works();
}

/* The one is that with which the chip refuses the last byte. */
static nh_time asked;
static bool last_bit_is_next(void) {
    return edges_of(lines[BUS_SCL], asked, NH_NEVER) == 2 * 17 + 1;
}
TEST(a_refusal_is_not_heard) {
    board();
    target.gives[0] = 0xa5;
    order(CALL_I2C_READ, sda, scl, 0x44, 1);
    asked = reaches("hal_i2c_read");
    CHECK(run_until(last_bit_is_next, NH_MS));
    stuck(BUS_SDA);
    run_for(4 * NH_US);
    loose(BUS_SDA);
    CHECK(run_until(is_done, 2 * NH_MS) && (int32_t)word_of("result", 0) == EBUS);
    run_for(NH_US);
    is_free();
    works();
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    RUN(timing);
    RUN(interrupts);
    RUN(interrupt_at_any_cycle);
    RUN(any_two_pins);
    RUN(nobody_answers);
    RUN(a_byte_is_refused);
    RUN(no_bytes_at_all);
    RUN(long_transfers);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(a_target_stretches_the_clock);
        RUN(clock_is_stuck);
        RUN(clock_is_held_before_a_start);
        RUN(data_is_stuck);
        RUN(reset_in_the_middle);
        RUN(target_disappears);
        RUN(a_one_becomes_a_zero);
        RUN(a_refusal_is_not_heard);
    }
    puts("ok");
}
