/* i2c.c - I2C as controller against a target on two wires. RM chapter 39. */
#include "i2c_target.h"

#define I2C1_ 0x40005400u
#define CR1_ (I2C1_ + 0x00)
#define CR2_ (I2C1_ + 0x04)
#define OAR1_ (I2C1_ + 0x08)
#define TIMINGR_ (I2C1_ + 0x10)
#define ISR_ (I2C1_ + 0x18)
#define ICR_ (I2C1_ + 0x1c)
#define RXDR_ (I2C1_ + 0x24)
#define TXDR_ (I2C1_ + 0x28)
enum { PE = 1, TXIE = 2, RXIE = 4, NACKIE = 16, STOPIE = 32, TCIE = 64, ERRIE = 128 };
enum { RD = 1 << 10, START_ = 1 << 13, STOP_ = 1 << 14, RELOAD = 1 << 24, AUTOEND = 1 << 25 };
enum {
    TXE = 1,
    TXIS = 2,
    RXNE = 4,
    NACKF = 16,
    STOPF = 32,
    TC = 64,
    TCR = 128,
    BERR = 256,
    ARLO = 512,
    BUSY = 1 << 15
};
enum { IRQ_I2C1_EV = 31, IRQ_I2C1_ER = 32 };
enum { SCL = PIN_PB8, SDA = PIN_PB7 };
#define BYTES(n) ((uint32_t)(n) << 16)
#define TO (TARGET_ADDRESS << 1)

/* RM table 360: settings for a clock of 16 MHz, for 10, 100, 400 and 1000 kHz */
enum { KHZ_10 = 0x3042c3c7, KHZ_100 = 0x30420f13, KHZ_400 = 0x10320309, KHZ_1000 = 0x00200204 };

static void ready(uint32_t timing) {
    rig_start();
    rig_fast();
    t_new(SCL, SDA);
    set(RCC_CCIPR, 2 << 12); /* HSI16 */
    set_bits(RCC_APB1ENR, BIT(21));
    set_bits(OTYPER(B), BIT(7) | BIT(8));
    set(AFR(B, 7), 4u << 28);
    set(AFR(B, 8), 4);
    set(MODER(B), (get(MODER(B)) & ~(15u << 14)) | 10u << 14);
    set(TIMINGR_, timing);
    set(CR1_, PE);
    CHECK(get(ISR_) == TXE);
}

static bool comes(uint32_t bits) {
    return wait_bits(ISR_, bits, bits, 5 * NH_MS);
}

static void writes(void) {
    ready(KHZ_100);
    set(CR2_, TO | BYTES(3) | AUTOEND | START_);
    for (uint32_t i = 0; i < 3; i++) {
        CHECK(comes(TXIS | BUSY));
        set(TXDR_, 0x3c + i);
        CHECK(!(get(ISR_) & (TXIS | TC | STOPF)));
    }
    CHECK(comes(STOPF));
    CHECK(get(ISR_) == (STOPF | TXE) && !(get(CR2_) & START_));
    HEARD('S', TO, 0x3c, 0x3d, 0x3e, 'P');
    set(ICR_, STOPF);
    CHECK(get(ISR_) == TXE);
}

static void reads(void) {
    ready(KHZ_400);
    /* The number of a register, then a repeated START */
    set(CR2_, TO | BYTES(1) | START_);
    CHECK(comes(TXIS));
    set(TXDR_, 0x81);
    CHECK(comes(TC));
    run_for(100 * NH_US);
    CHECK(!bench_level(b, SCL) && get(ISR_) == (TC | TXE | BUSY));
    set(CR2_, TO | RD | BYTES(3) | AUTOEND | START_);
    CHECK(!(get(ISR_) & TC));
    for (int i = 0; i < 3; i++) {
        CHECK(comes(RXNE));
        if (i == 1) { /* the program is late: SCL waits before the acknowledge of the next */
            run_for(200 * NH_US);
            CHECK(!bench_level(b, SCL) && t.bit == 8);
        }
        CHECK(get(RXDR_) == t_counts(i));
        CHECK(!(get(ISR_) & RXNE) == (i != 1)); /* then the next one is there already */
    }
    CHECK(comes(STOPF));
    HEARD('S', TO, 0x81, 'S', TO | 1, t_counts(0), t_counts(1), t_counts(2) | REFUSED, 'P');
}

static void refusals(void) {
    ready(KHZ_400);
    set(CR2_, 0x20 | BYTES(1) | AUTOEND | START_);
    CHECK(comes(STOPF));
    CHECK(get(ISR_) == (NACKF | STOPF | TXE));
    HEARD('S', 0x20 | REFUSED, 'P');
    set(ICR_, NACKF | STOPF);
    /* In the middle of the data, and without AUTOEND: STOP comes by itself. */
    t.refuse = 2;
    set(CR2_, TO | BYTES(5) | START_);
    for (uint32_t i = 0; i < 2; i++) {
        CHECK(comes(TXIS));
        set(TXDR_, i);
    }
    CHECK(comes(STOPF));
    CHECK(get(ISR_) & NACKF);
    HEARD('S', TO, 0, 1 | REFUSED, 'P');
}

/* More than 255 bytes, and an address alone */
static void reloads(void) {
    ready(KHZ_1000);
    set(CR2_, TO | BYTES(255) | RELOAD | START_);
    for (int i = 0; i < 260; i++) {
        if (i == 255) {
            CHECK(comes(TCR));
            CHECK(!(get(ISR_) & TXIS));
            set(CR2_, TO | BYTES(5) | AUTOEND);
            CHECK(!(get(ISR_) & TCR));
        }
        CHECK(comes(TXIS));
        set(TXDR_, (uint32_t)i & 0xff);
    }
    CHECK(comes(STOPF));
    CHECK(t.count == 263 && t.log[256] == 254 && t.log[261] == 3 && t.log[262] == 'P');
    t.count = 0;
    set(ICR_, STOPF);
    set(CR2_, TO | AUTOEND | START_);
    CHECK(comes(STOPF));
    HEARD('S', TO, 'P');
    set(ICR_, STOPF);
    /* Without AUTOEND, ended by STOP */
    set(CR2_, TO | START_);
    CHECK(comes(TC));
    set_bits(CR2_, STOP_);
    CHECK(comes(STOPF));
    CHECK(!(get(CR2_) & STOP_));
    HEARD('S', TO, 'P');
}

/* RM table 360 for the period, and table 10 of UM10204 for what the target wants. The table of the RM
 * adds the time of the edges, which take none here: its period is the longest, and that with four
 * periods of the clock for finding the edges the shortest. */
static void times(void) {
    static const struct {
        uint32_t timing;
        double scll, sclh, longest, low, high, setup, start, stop, restart, idle; /* ns */
    } rows[] = {
        {KHZ_10, 50000, 49000, 100000, 4700, 4000, 250, 4000, 4000, 4700, 4700},
        {KHZ_100, 5000, 4000, 10000, 4700, 4000, 250, 4000, 4000, 4700, 4700},
        {KHZ_400, 1250, 500, 2500, 1300, 600, 100, 600, 600, 600, 1300},
        {KHZ_1000, 312.5, 187.5, 1050, 500, 260, 50, 260, 260, 260, 500},
    };
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        ready(rows[i].timing);
        for (int round = 0; round < 2; round++) {
            set(CR2_, TO | BYTES(1) | START_);
            CHECK(comes(TXIS));
            set(TXDR_, 0x55);
            CHECK(comes(TC));
            set(CR2_, TO | RD | BYTES(1) | AUTOEND | START_);
            CHECK(comes(RXNE));
            get(RXDR_);
            if (!round) /* the next START is asked for before the STOP is over */
                continue;
        }
        CHECK(comes(STOPF));
        double period = (double)t.period / NH_NS, counted = rows[i].scll + rows[i].sclh;
        CHECK(period >= counted + 4 * 62.5 && period <= rows[i].longest);
#define NOT_LESS(what, least) CHECK((double)t.what / NH_NS >= (least))
        NOT_LESS(low, rows[i].low);
        NOT_LESS(high, rows[i].high);
        NOT_LESS(setup, rows[i].setup);
        NOT_LESS(start_hold, rows[i].start);
        NOT_LESS(stop_setup, rows[i].stop);
        NOT_LESS(restart_setup, rows[i].restart);
        NOT_LESS(idle, rows[i].idle);
        CHECK(t.hold > 0);
    }
}

static void stretching(void) {
    ready(KHZ_400);
    t.stretch = 30 * NH_US;
    nh_time began = bench_now(b);
    set(CR2_, TO | RD | BYTES(2) | AUTOEND | START_);
    for (int i = 0; i < 2; i++) {
        CHECK(comes(RXNE));
        CHECK(get(RXDR_) == t_counts(i));
    }
    CHECK(comes(STOPF));
    CHECK(bench_now(b) - began > 90 * NH_US && t.high >= 600 * NH_NS);
    HEARD('S', TO | 1, t_counts(0), t_counts(1) | REFUSED, 'P');
}

static void others(void) {
    /* Somebody has SDA low while a 1 is sent. */
    ready(KHZ_100);
    t.others = true;
    set(CR2_, TO | BYTES(1) | AUTOEND | START_);
    run_for(12 * NH_US);
    bench_wire(b, SDA, NH_LOW);
    CHECK(comes(ARLO));
    CHECK(!(get(CR2_) & START_) && bench_level(b, SCL));
    bench_wire(b, SDA, NH_Z);
    set(ICR_, ARLO);
    /* START waits until another controller has finished. */
    ready(KHZ_100);
    t.others = true;
    bench_wire(b, SDA, NH_LOW);
    run_for(20 * NH_US);
    CHECK(get(ISR_) & BUSY);
    set(CR2_, TO | AUTOEND | START_);
    run_for(100 * NH_US);
    CHECK(bench_level(b, SCL) && (get(CR2_) & START_));
    bench_wire(b, SDA, NH_Z);
    CHECK(!(get(ISR_) & BUSY));
    CHECK(comes(STOPF));
    CHECK(t.idle >= 4700 * NH_NS);
    HEARD('S', 'P', 'S', TO, 'P');
}

/* An address of its own does no harm as long as nobody else is a controller. */
static void own_address(void) {
    ready(KHZ_100);
    set(OAR1_, 0xffff);
    CHECK(get(OAR1_) == 0x87ff);
    set(OAR1_, 0);
    set(OAR1_, 0x8000);
    set(CR2_, TO | BYTES(1) | AUTOEND | START_);
    CHECK(comes(TXIS));
    set(TXDR_, 7);
    CHECK(comes(STOPF));
    HEARD('S', TO, 7, 'P');
    run_for(20 * NH_US);
    t.others = true;
    bench_wire(b, SDA, NH_LOW);
    run_for(NH_US);
    expect_fault("while others call on the bus");
    /* The same if it loses the bus to them */
    ready(KHZ_100);
    set(OAR1_ + 4, 0x8020);
    t.others = true;
    set(CR2_, TO | BYTES(1) | AUTOEND | START_);
    run_for(12 * NH_US);
    bench_wire(b, SDA, NH_LOW);
    CHECK(comes(ARLO));
    expect_fault("while others call on the bus");
}

static void interrupts(void) {
    ready(KHZ_400);
    enable(IRQ_I2C1_EV);
    enable(IRQ_I2C1_ER);
    set_bits(CR1_, TXIE | RXIE | STOPIE | NACKIE | TCIE | ERRIE);
    set(CR2_, TO | BYTES(1) | START_);
    CHECK(comes(TXIS));
    CHECK(entered() == IRQ_I2C1_EV);
    set(TXDR_, 7);
    leave();
    CHECK(comes(TC));
    CHECK(entered() == IRQ_I2C1_EV);
    set(CR2_, TO | RD | BYTES(1) | AUTOEND | START_);
    leave();
    CHECK(comes(RXNE));
    CHECK(entered() == IRQ_I2C1_EV);
    CHECK(get(RXDR_) == t_counts(0));
    leave();
    CHECK(comes(STOPF));
    CHECK(entered() == IRQ_I2C1_EV);
    set(ICR_, STOPF);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* PE = 0 lets go of everything at once (RM 39.4.6). */
static void switched_off(void) {
    ready(KHZ_100);
    set(CR2_, TO | BYTES(1) | START_);
    CHECK(comes(TXIS));
    CHECK(!bench_level(b, SCL));
    clear_bits(CR1_, PE);
    run_for(NH_US);
    CHECK(bench_level(b, SCL) && get(ISR_) == TXE && !(get(CR2_) & START_));
    CHECK(get(TIMINGR_) == KHZ_100);
}

static void mistakes(void) {
    ready(KHZ_100);
    set(TIMINGR_, KHZ_400);
    expect_fault("I2C1_TIMINGR is written while PE = 1");
    set(OAR1_, 0x8010);
    set(OAR1_, 0x8012);
    expect_fault("I2C1_OAR1 changes while its address is on");
    set(OAR1_, 0);
    set(I2C1_ + 0x14, 0x8000);
    expect_fault("the timeouts of I2C");
    set(CR2_, TO | 1 << 11);
    expect_fault("10 bits of address");
    set(CR2_, TO | BYTES(2) | START_);
    set(CR2_, TO | BYTES(3) | START_);
    expect_fault("change while START = 1");
    CHECK(comes(TXIS));
    set(TXDR_, 1);
    run_for(NH_US);
    set(TXDR_, 2);
    set(TXDR_, 3);
    expect_fault("I2C1_TXDR is written while TXE = 0");
    clear_bits(RCC_APB1ENR, BIT(21));
    expect_fault("the clock of I2C1 is switched off");
}

int main(void) {
    RUN(writes);
    RUN(reads);
    RUN(refusals);
    RUN(reloads);
    RUN(times);
    RUN(stretching);
    RUN(others);
    RUN(own_address);
    RUN(interrupts);
    RUN(switched_off);
    RUN(mistakes);
    return verdict();
}
