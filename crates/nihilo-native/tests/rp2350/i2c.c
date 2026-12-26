/* i2c.c - I2C as a controller, on a bus with a target and an instrument that know nothing of it (bus.h). DS 12.2. */
#include "rig.h"

#include "bus.h"

#include <string.h>

#define I2C0_ 0x40090000u
enum { CON = 0, TAR = 4, DATA_CMD = 0x10, SS_HCNT = 0x14, SS_LCNT = 0x18, FS_HCNT = 0x1c, FS_LCNT = 0x20 };
enum { INTR_STAT = 0x2c, MASK = 0x30, RAW = 0x34, RX_TL = 0x38, TX_TL = 0x3c, CLR_ABRT = 0x54, CLR_ACTIVITY = 0x5c };
enum { CLR_STOP = 0x60, CLR_START = 0x64, EN = 0x6c, STATUS = 0x70, TXFLR = 0x74, RXFLR = 0x78, HOLD = 0x7c };
enum { SOURCE_ = 0x80, EN_STATUS = 0x9c, SPKLEN = 0xa0 };
enum { STANDARD = 1 << 1, FAST = 2 << 1, MASTER = 0x61, TX_EMPTY_CTRL = 1 << 8, HOLD_FULL = 1 << 9 };
enum { READ = 1 << 8, STOP = 1 << 9, RESTART = 1 << 10, FIRST = 1 << 11 };
enum { RX_OVER = 2, RX_FULL = 4, TX_EMPTY = 16, ABRT = 64, ACTIVITY = 256, STOP_DET = 512, START_DET = 1024 };
enum { IRQ_I2C0 = 36, F_I2C = 3, IE_UP = 0x48 };

static uint32_t reg(uint32_t offset) {
    return get(I2C0_ + offset);
}
static void put(uint32_t offset, uint32_t value) {
    set(I2C0_ + offset, value);
}

/* Counts as the SDK sets them for a frequency: 3/5 of a period low */
static void speed(uint32_t hertz) {
    uint32_t period = 150000000 / hertz, low = period * 3 / 5;
    put(FS_HCNT, period - low);
    put(FS_LCNT, low);
    put(SPKLEN, low / 16);
    put(HOLD, 46);
}
static void ready(uint32_t con) {
    rig_start();
    rig_fast();
    unreset(BIT(4) | BIT(6) | BIT(9));
    bus_connect(PIN_GPIO5, PIN_GPIO4, 100 * NH_NS);
    bus_target_at(0x44);
    put(EN, 0);
    put(CON, MASTER | FAST | con);
    speed(400000);
    put(TAR, 0x44);
    CHECK(reg(MASK) == 0x8ff);
    put(MASK, 0);
    for (uint32_t n = 4; n < 6; n++) {
        set(PADS_GPIO(n), IE_UP);
        set(IO_CTRL(n), F_I2C);
    }
    put(EN, 1);
    CHECK(reg(EN_STATUS) == 1);
    run_for(2 * NH_US); /* until the bus counts as free */
}
static bool rests(void) {
    return !(reg(STATUS) & BIT(5)) && bus_level(BUS_SDA);
}
static void send(const char *bytes, int n, uint32_t last) {
    for (int i = 0; i < n; i++)
        put(DATA_CMD, (uint8_t)bytes[i] | (i == n - 1 ? last : 0));
}

TEST(writes) {
    ready(0);
    nh_time from = bench_now(b);
    send("\x12\x34\x56", 3, STOP);
    CHECK(reg(STATUS) & BIT(5) && reg(TXFLR) == 2);
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 88+ 12+ 34+ 56+ P");
    CHECK(target.count == 3 && !memcmp(target.taken, "\x12\x34\x56", 3));
    CHECK(reg(RAW) == (TX_EMPTY | ACTIVITY | STOP_DET | START_DET));
    reg(CLR_START), reg(CLR_ACTIVITY), reg(CLR_STOP);
    CHECK(reg(RAW) == TX_EMPTY);
    /* DS 12.2.14.1. The wires take 100 ns to rise, which the high time does not include. */
    bus_times m = bus_measure(from);
    CHECK_NEAR(m.low, 226 / 0.15 + 100, 0.01);
    CHECK_NEAR(m.high, (150 + 14 + 7) / 0.15, 0.01);
    CHECK_NEAR(m.start_hold, 150 / 0.15, 6.7); /* the program writes somewhere in a cycle */
    CHECK_NEAR(m.stop, 150 / 0.15 + 100, 0.01);
    /* The next one comes no sooner than table 1105 says. */
    send("\x01", 1, STOP);
    send("\x02", 1, STOP);
    run_for(200 * NH_US);
    bus_saw(from, "S 88+ 12+ 34+ 56+ P S 88+ 01+ P S 88+ 02+ P");
    m = bus_measure(from);
    CHECK_NEAR(m.gap, 225 / 0.15, 0.01);
    bus_check(from, 400);
}

TEST(standard_speed) {
    ready(0);
    put(EN, 0);
    put(CON, MASTER | STANDARD);
    put(SS_HCNT, 601); /* 4 us and one cycle, as this program writes somewhere in a cycle */
    put(SS_LCNT, 900);
    put(SPKLEN, 7);
    put(EN, 1);
    nh_time from = bench_now(b);
    send("\x05", 1, 0);
    put(DATA_CMD, READ | STOP);
    run_for(NH_MS);
    bus_saw(from, "S 88+ 05+ S 89+ 00- P");
    bus_times m = bus_measure(from);
    CHECK_NEAR(m.period, (901 + 615) / 0.15 + 100, 0.01);
    CHECK_NEAR(m.start_setup, 900 / 0.15, 0.01);
    bus_check(from, 100);
}

TEST(reads) {
    ready(0);
    memcpy(target.gives, "\xa5\x5a\x81\x7e", 4);
    nh_time from = bench_now(b);
    send("\x07", 1, 0);
    put(DATA_CMD, READ);
    put(DATA_CMD, READ);
    put(DATA_CMD, READ | STOP);
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 88+ 07+ S 89+ a5+ 5a+ 81- P");
    CHECK(reg(RXFLR) == 3 && reg(STATUS) & BIT(3));
    CHECK(reg(DATA_CMD) == (FIRST | 0xa5) && reg(DATA_CMD) == 0x5a && reg(DATA_CMD) == 0x81);
    CHECK(!(reg(STATUS) & BIT(3)));
}

/* DS figures 82 and 88: with nothing to do SCL stays low, for a read before the acknowledge. */
TEST(waits_for_the_program) {
    ready(TX_EMPTY_CTRL);
    memcpy(target.gives, "\xa5\x5a", 2);
    nh_time from = bench_now(b);
    put(DATA_CMD, 0x12);
    CHECK(!(reg(RAW) & TX_EMPTY));
    run_for(200 * NH_US);
    CHECK(reg(RAW) & TX_EMPTY && !bus_level(BUS_SCL) && reg(STATUS) & BIT(5));
    bus_saw(from, "S 88+ 12+");
    put(DATA_CMD, 0x34);
    run_for(100 * NH_US);
    bus_saw(from, "S 88+ 12+ 34+");
    put(DATA_CMD, READ);
    run_for(100 * NH_US);
    bus_saw(from, "S 88+ 12+ 34+ S 89+");
    CHECK(reg(DATA_CMD) == (FIRST | 0xa5) && !bus_level(BUS_SCL));
    put(DATA_CMD, READ);
    run_for(100 * NH_US);
    bus_saw(from, "S 88+ 12+ 34+ S 89+ a5+");
    CHECK(reg(DATA_CMD) == 0x5a);
    /* Another target needs IC_ENABLE = 0, which does not end the transfer. */
    put(EN, 0);
    CHECK(reg(EN_STATUS) == 1);
    put(TAR, 0x45);
    put(EN, 1);
    put(DATA_CMD, 0x66 | RESTART | STOP);
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 88+ 12+ 34+ S 89+ a5+ 5a- S 8a- P");
    bus_check(from, 400);
}

TEST(without_restart) {
    ready(0);
    put(EN, 0);
    put(CON, 0x41 | FAST);
    put(EN, 1);
    nh_time from = bench_now(b);
    send("\x07", 1, 0);
    put(DATA_CMD, READ | STOP);
    run_for(200 * NH_US);
    bus_saw(from, "S 88+ 07+ P S 89+ 00- P");
}

TEST(a_target_stretches) {
    ready(0);
    target.stretch = 20 * NH_US;
    nh_time from = bench_now(b);
    send("\x12\x34", 2, STOP);
    run_for(50 * NH_US);
    CHECK(!bus_level(BUS_SCL));
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 88+ 12+ 34+ P");
    CHECK(bench_now(b) - from > 3 * 20 * NH_US);
    bus_check(from, 400);
}

TEST(nobody_answers) {
    ready(0);
    put(EN, 0);
    put(TAR, 0x23);
    put(EN, 1);
    nh_time from = bench_now(b);
    send("\x12\x34\x56", 3, STOP);
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 46- P");
    CHECK(reg(RAW) & ABRT && reg(SOURCE_) == (2u << 23 | 1) && reg(TXFLR) == 0);
    /* Until that is read nothing enters the FIFO. */
    send("\x12", 1, STOP);
    CHECK(reg(TXFLR) == 0 && !(reg(STATUS) & BIT(5)));
    reg(CLR_ABRT);
    CHECK(!(reg(RAW) & ABRT) && reg(SOURCE_) == 0);
    run_for(2 * NH_US);
    send("\x12", 1, STOP);
    CHECK(reg(STATUS) & BIT(5));
    run_for(100 * NH_US);
}

/* With its pins kept off the wires (DS 9.11.1, INOVER and OEOVER of GPIOn_CTRL) it sees both of them high all the time:
 * nobody answers, and nothing hangs. */
TEST(hears_no_wires) {
    ready(0);
    put(EN, 0);
    for (uint32_t n = 4; n < 6; n++)
        set(IO_CTRL(n), 3u << 16 | 2u << 14 | F_I2C);
    put(EN, 1);
    run_for(2 * NH_US);
    nh_time from = bench_now(b);
    send("\x12", 1, STOP);
    run_for(100 * NH_US);
    CHECK(reg(RAW) & ABRT && reg(SOURCE_) & 1 && !(reg(STATUS) & BIT(5)));
    bus_saw(from, "");
}

TEST(a_byte_is_refused) {
    ready(0);
    target.accepts = 1;
    nh_time from = bench_now(b);
    send("\x12\x34\x56\x78", 4, STOP);
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 88+ 12+ 34- P");
    CHECK(reg(SOURCE_) == (2u << 23 | 8));
}

TEST(more_than_the_fifo_holds) {
    for (int holds = 0; holds < 2; holds++) {
        ready(holds ? HOLD_FULL : 0);
        for (int i = 0; i < 20; i++)
            target.gives[i] = (uint8_t)(i + 1);
        for (int i = 0; i < 15; i++)
            put(DATA_CMD, READ);
        run_for(NH_US);
        for (int i = 0; i < 2; i++)
            put(DATA_CMD, READ);
        run_for(100 * NH_US);
        put(DATA_CMD, READ | STOP);
        run_for(NH_MS);
        CHECK(reg(RXFLR) == 16 && reg(STATUS) & BIT(4));
        CHECK((reg(RAW) & RX_OVER) == (holds ? 0 : RX_OVER));
        CHECK((reg(STATUS) & BIT(5)) == (holds ? BIT(5) : 0));
        for (uint32_t i = 0; i < 16; i++)
            CHECK((reg(DATA_CMD) & 0xff) == i + 1);
        run_for(100 * NH_US);
        CHECK(reg(RXFLR) == (holds ? 2u : 0u));
        CHECK(!holds || (reg(DATA_CMD) == 17 && reg(DATA_CMD) == 18));
        CHECK(!(reg(STATUS) & BIT(5)));
        rig_end();
    }
}

TEST(aborts) {
    ready(0);
    nh_time from = bench_now(b);
    send("\x12\x34\x56\x78", 4, 0);
    run_for(30 * NH_US);
    put(EN, 3);
    CHECK(reg(EN) == 3);
    CHECK(run_until(rests, NH_MS));
    bus_saw(from, "S 88+ 12+ P");
    CHECK(reg(EN) == 1 && reg(RAW) & ABRT && reg(SOURCE_) == (3u << 23 | BIT(16)));
}

static void other_low(void *arg) {
    bus_pull(3, BUS_SDA, arg != NULL);
}
/* DS 12.2.8: another controller sends a 0 where this one sends a 1. */
TEST(loses_the_bus) {
    ready(0);
    nh_time from = bench_now(b);
    send("\xff\xff", 2, STOP);
    at(from + 40 * NH_US, other_low, "");
    run_for(100 * NH_US);
    CHECK(!(reg(STATUS) & BIT(5)) && reg(RAW) & ABRT && reg(SOURCE_) == (1u << 23 | BIT(12)));
    CHECK(bus_level(BUS_SCL));
    reg(CLR_ABRT);
    send("\x01", 1, STOP);
    run_for(100 * NH_US);
    CHECK(reg(TXFLR) == 1); /* the bus is not free */
    from = bench_now(b);
    other_low(NULL);
    run_for(200 * NH_US);
    CHECK(strstr(bus_text(from), "S 88+ 01+ P"));
}

TEST(interrupts) {
    ready(0);
    enable(IRQ_I2C0);
    run_for(NH_US);
    CHECK(entered() == NO_HANDLER);
    put(MASK, STOP_DET);
    send("\x12", 1, STOP);
    CHECK(run_until(rests, NH_MS));
    run_for(NH_US);
    CHECK(entered() == IRQ_I2C0 && reg(INTR_STAT) == STOP_DET);
    reg(CLR_STOP);
    leave();
    CHECK(entered() == NO_HANDLER);
    put(RX_TL, 1);
    put(MASK, RX_FULL);
    put(DATA_CMD, READ);
    put(DATA_CMD, READ | STOP);
    run_for(60 * NH_US);
    CHECK(reg(RXFLR) == 1 && entered() == NO_HANDLER);
    run_for(100 * NH_US);
    CHECK(entered() == IRQ_I2C0);
    reg(DATA_CMD);
    leave();
    CHECK(entered() == NO_HANDLER);
    put(TX_TL, 1);
    put(MASK, TX_EMPTY);
    run_for(NH_US);
    CHECK(entered() == IRQ_I2C0);
    send("\x12\x34\x56", 3, STOP);
    leave();
    CHECK(entered() == NO_HANDLER);
    run_for(60 * NH_US);
    CHECK(entered() == IRQ_I2C0 && reg(TXFLR) == 1);
    put(MASK, 0);
    leave();
    run_for(200 * NH_US);
}

TEST(says_what_is_wrong) {
    ready(0);
    put(TAR, 0x20);
    expect_fault("offset 0x04) is written while IC_ENABLE is 1");
    CHECK(reg(TAR) == 0x44);
    reg(DATA_CMD);
    expect_fault("nothing has come");
    for (int i = 0; i < 18; i++)
        put(DATA_CMD, 0);
    expect_fault("no room");
    put(EN, 0);
    put(DATA_CMD, 0);
    expect_fault("while IC_ENABLE is 0");
    ready(0);
    put(EN, 0);
    put(CON, 0x20 | FAST);
    put(EN, 1);
    expect_fault("as a target");
    put(EN, 0);
    put(CON, MASTER | FAST | BIT(4));
    put(EN, 1);
    expect_fault("ten bits");
    put(EN, 0);
    put(CON, MASTER | FAST);
    put(HOLD, 1);
    put(FS_LCNT, 0);
    put(FS_HCNT, 0);
    CHECK(reg(FS_LCNT) == 8 && reg(FS_HCNT) == 6);
    put(EN, 1);
    send("\x12", 1, STOP);
    expect_fault("IC_FS_SPKLEN");
    ready(0);
    set(IO_CTRL(5), 31);
    send("\x12", 1, STOP);
    expect_fault("no pin has its SCL");
}

int main(void) {
    RUN(writes);
    RUN(standard_speed);
    RUN(reads);
    RUN(waits_for_the_program);
    RUN(without_restart);
    RUN(a_target_stretches);
    RUN(nobody_answers);
    RUN(hears_no_wires);
    RUN(a_byte_is_refused);
    test("more_than_the_fifo_holds"), more_than_the_fifo_holds();
    RUN(aborts);
    RUN(loses_the_bus);
    RUN(interrupts);
    RUN(says_what_is_wrong);
    return verdict();
}
