/* hal_i2c.c - the I2C of hal.h on a bus with a target and an instrument (bus.h). */
#include "program.h"

#include "bus.h"

#include <string.h>

#define BUS HAL_I2C(GPIO4, GPIO5, I2C0)
static uint8_t in[8];

static void board(uint32_t hertz) {
    program_start();
    bus_connect(PIN_GPIO5, PIN_GPIO4, 100 * NH_NS);
    bus_target_at(0x44);
    hal_i2c_init(BUS, hertz);
    program_runs(10 * NH_US);
}
static void works(void) {
    nh_time from = bench_now(b);
    target.gives[0] = 0x5a;
    CHECK(hal_i2c_write_read(BUS, 0x44, (const uint8_t *)"\x07", 1, in, 1) == HAL_OK && in[0] == 0x5a);
    CHECK(strstr(bus_text(from), "S 88+ 07+ S 89+ 5a- P"));
}

TEST(transfers) {
    for (int slow = 0; slow < 2; slow++) {
        board(slow ? 100000 : 400000);
        /* As slow as UM10204 allows */
        nh_time rise = (slow ? 1000 : 300) * NH_NS;
        bus_rises(BUS_SCL, rise);
        bus_rises(BUS_SDA, rise);
        nh_time from = bench_now(b);
        CHECK(hal_i2c_write(BUS, 0x44, (const uint8_t *)"\x12\xff\x00", 3) == HAL_OK);
        CHECK(target.count == 3 && !memcmp(target.taken, "\x12\xff\x00", 3));
        memcpy(target.gives, "\xa5\x00\xff", 3);
        CHECK(hal_i2c_read(BUS, 0x44, in, 3) == HAL_OK && !memcmp(in, "\xa5\x00\xff", 3));
        CHECK(hal_i2c_write_read(BUS, 0x44, (const uint8_t *)"\x2c\x06", 2, in, 2) == HAL_OK);
        bus_saw(from, "S 88+ 12+ ff+ 00+ P S 89+ a5+ 00+ ff- P S 88+ 2c+ 06+ S 89+ a5+ 00- P");
        bus_check(from, slow ? 100 : 400);
    }
}

TEST(speed) {
    board(400000);
    nh_time from = bench_now(b);
    works();
    double period = bus_measure(from).period;
    CHECK(period >= 2500 && period < 2900);
}

/* Who is there? An address without data */
TEST(nobody_answers) {
    board(400000);
    nh_time from = bench_now(b);
    CHECK(hal_i2c_write(BUS, 0x23, NULL, 0) == HAL_ENACK && hal_i2c_write(BUS, 0x44, NULL, 0) == HAL_OK);
    CHECK(hal_i2c_read(BUS, 0x23, in, 2) == HAL_ENACK);
    target.accepts = 1;
    CHECK(hal_i2c_write(BUS, 0x44, (const uint8_t *)"\x12\x34\x56", 3) == HAL_ENACK);
    bus_saw(from, "S 46- P S 88+ P S 47- P S 88+ 12+ 34- P");
    target.accepts = -1;
    works();
}

static void lets_go(void *arg) {
    bus_pull(2, arg ? BUS_SDA : BUS_SCL, false);
}
TEST(lines_that_are_held) {
    board(400000);
    target.stretch = 100 * NH_US;
    works();
    target.stretch = 0;
    bus_pull(2, BUS_SCL, true);
    nh_time from = bench_now(b);
    CHECK(hal_i2c_write(BUS, 0x44, (const uint8_t *)"\x12", 1) == HAL_ETIMEOUT);
    CHECK(bench_now(b) - from < 11 * NH_MS);
    lets_go(NULL);
    program_runs(10 * NH_US);
    works();
    bus_pull(2, BUS_SDA, true);
    CHECK(hal_i2c_write(BUS, 0x44, (const uint8_t *)"\x12", 1) == HAL_EBUS);
    /* A target that was left in the middle of a byte lets go after some clocks. */
    at(bench_now(b) + 9 * NH_US, lets_go, "");
    works();
}

/* Somebody else sends a 0 where this chip sends a 1. */
static void pulls(void *arg) {
    (void)arg;
    bus_pull(2, BUS_SDA, true);
}
TEST(a_one_becomes_a_zero) {
    board(400000);
    at(bench_now(b) + 40 * NH_US, pulls, NULL);
    at(bench_now(b) + 50 * NH_US, lets_go, "");
    CHECK(hal_i2c_write(BUS, 0x44, (const uint8_t *)"\xff\xff\xff", 3) == HAL_EBUS);
    program_runs(10 * NH_US);
    works();
}

int main(void) {
    RUN(transfers);
    RUN(speed);
    RUN(nobody_answers);
    RUN(lines_that_are_held);
    RUN(a_one_becomes_a_zero);
    return verdict();
}
