/* i2c.c - the I2C controller on real wires, as master and as slave. RM chapter 13, with the
 * sequences of its figures 13-4 to 13-7; the times are those of the I2C specification. */
#include "bus.h"

#include <stdio.h>
#include <string.h>

enum { SB = 1, ADDR = 2, BTF = 4, ADD10 = 8, STOPF = 16, RXNE = 64, TXE = 128 };
enum { BERR = 256, ARLO = 512, AF = 1024, OVR = 2048, PECERR = 4096 };
enum { MSL = 1, BUSY = 2, TRA = 4, GENCALL = 16, DUALF = 128 };
enum { PE = 1, ENPEC = 32, ENGC = 64, NOSTRETCH = 128, START = 256, STOP = 512, ACK = 1024, POS = 2048, PEC = 4096 };
enum { SCL = PIN_PC2, SDA = PIN_PC1, SWRST = 1 << 15 };

static void pins_and_clocks(void) {
    set(RCC_APB2PCENR, ON_PORT_C | ON_AFIO);
    set(RCC_APB1PCENR, ON_I2C);
    set(PORT_C + CFGLR, 0x44444ff4); /* open drain, for the peripheral */
}

static void fast_clock(void) {
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, 1 | 16 << 3 | 1 << 24);
    run_for(NH_MS);
    set(RCC_CFGR0, 2);
    run_for(NH_MS);
}

/* The controller at 8 MHz and 100 kHz, a target at 0x44 */
static void start(void) {
    rig_play(0);
    bus_connect(SCL, SDA, 0);
    bus_target_at(0x44);
    pins_and_clocks();
    set16(I2C_CTLR2, 8);
    set16(I2C_CKCFGR, 40);
    set16(I2C_CTLR1, PE);
}

static uint32_t flags(void) {
    return get16(I2C_STAR1);
}

static void one(uint32_t on, uint32_t off) {
    set16(I2C_CTLR1, (get16(I2C_CTLR1) & ~off) | on);
}

/* Reads STAR1 until a flag is there. */
static void await(uint32_t flag) {
    nh_time limit = bench_now(b) + 5 * NH_MS;
    while (!(flags() & flag)) {
        CHECK(bench_now(b) < limit);
        run_for(100 * NH_NS);
    }
}

static bool bus_is_free(void) {
    return !(get16(I2C_STAR2) & BUSY);
}
static void await_free(void) {
    for (int i = 0; !bus_is_free(); i++) {
        CHECK(i < 10000);
        run_for(NH_US);
    }
}

/* Events 5 and 6 of figure 13-4, up to the point where ADDR is still set */
static void address(uint32_t byte) {
    one(START, 0);
    await(SB);
    CHECK((get16(I2C_STAR2) & (MSL | BUSY)) == (MSL | BUSY));
    set16(I2C_DATAR, byte);
    CHECK(!(flags() & SB));
    await(ADDR | AF);
}

static void master_sends(uint32_t to, const uint8_t *bytes, int n, bool stop) {
    address(to << 1);
    CHECK((flags() & (ADDR | TXE | AF)) == (ADDR | TXE));
    CHECK(get16(I2C_STAR2) & TRA);
    CHECK(!(flags() & ADDR));
    for (int i = 0; i < n; i++) {
        await(TXE);
        set16(I2C_DATAR, bytes[i]);
    }
    await(BTF);
    if (stop) {
        one(STOP, 0);
        await_free();
        CHECK(!(flags() & (TXE | BTF)) && !(get16(I2C_CTLR1) & STOP));
        CHECK(!(get16(I2C_STAR2) & (MSL | TRA)));
    }
}

/* Figure 13-5 with the notes on ACK and POS in 13.11.1, for each length of its own */
static void master_receives(uint32_t from, uint8_t *bytes, int n) {
    one(ACK | (n == 2 ? POS : 0), n == 2 ? 0 : POS);
    address(from << 1 | 1);
    CHECK((flags() & (ADDR | AF)) == ADDR);
    if (n == 1)
        one(0, ACK);
    CHECK(!(get16(I2C_STAR2) & TRA));
    if (n == 1) {
        one(STOP, 0);
    } else if (n == 2) {
        one(0, ACK);
        await(BTF);
        one(STOP, 0);
    }
    for (int i = 0; i < n; i++) {
        if (n > 2 && i == n - 3) { /* one waits in DATAR, one in the shift register */
            await(BTF);
            one(0, ACK);
        } else if (n > 2 && i == n - 2) {
            await(BTF);
            one(STOP, 0);
        }
        await(RXNE);
        bytes[i] = (uint8_t)get16(I2C_DATAR);
    }
    await_free();
}

/* ---------------------------------------------------------------- master */

TEST(sends) {
    start();
    static const uint8_t bytes[] = {0x00, 0xff, 0x5a, 0x81};
    nh_time from = bench_now(b);
    master_sends(0x44, bytes, 4, true);
    bus_saw(from, "S 88+ 00+ ff+ 5a+ 81+ P");
    CHECK(target.count == 4 && !memcmp(target.taken, bytes, 4));
    bus_check(from, 100);
    CHECK(bus_measure(from).hold >= 300);
}

TEST(receives) {
    start();
    for (int i = 0; i < 256; i++)
        target.gives[i] = (uint8_t)(i * 37 + 129);
    for (int n = 1; n <= 9; n++) {
        uint8_t got[16] = {0};
        nh_time from = bench_now(b);
        master_receives(0x44, got, n);
        CHECK(!memcmp(got, target.gives, (size_t)n));
        char want[80] = "S 89+";
        for (int i = 0; i < n; i++)
            snprintf(want + strlen(want), 8, " %02x%c", got[i], i == n - 1 ? '-' : '+');
        strcat(want, " P");
        bus_saw(from, want);
        bus_check(from, 100);
        run_for(100 * NH_US);
        CHECK(flags() == 0);
    }
}

/* Setting a register and reading it back, without letting go of the bus */
TEST(repeated_start) {
    start();
    target.gives[0] = 0x3c;
    target.gives[1] = 0xc3;
    uint8_t reg = 0xe0, got[2];
    nh_time from = bench_now(b);
    master_sends(0x44, &reg, 1, false);
    master_receives(0x44, got, 2);
    bus_saw(from, "S 88+ e0+ S 89+ 3c+ c3- P");
    bus_check(from, 100);
}

/* CCR as RM 13.11.8 gives it, for the fastest clock the chip may have. SCL is `cycles` of HCLK
 * long, and one more until the controller sees it high. */
TEST(speeds) {
    static const struct {
        bool pll;
        uint32_t ckcfgr;
        int khz, cycles;
    } list[] = {{false, 41, 100, 82},
                {false, 0x8000 | 7, 400, 21},
                {true, 246, 100, 492},
                {true, 0x8000 | 43, 400, 129},
                {true, 0xc000 | 5, 400, 125}};
    static const double errors[] = {0, -0.022, 0.022};
    for (int i = 0; i < 5; i++)
        for (int e = 0; e < 3; e++)
            for (int slow = 0; slow < 2; slow++) {
                rig_play(0);
                bench_stimulus(b, STIM_CLOCK_ERROR, errors[e]);
                if (list[i].pll)
                    fast_clock();
                bus_connect(SCL, SDA, slow ? 250 * NH_NS : 0);
                bus_target_at(0x44);
                pins_and_clocks();
                set16(I2C_CTLR2, list[i].pll ? 48 : 8);
                set16(I2C_CKCFGR, list[i].ckcfgr);
                set16(I2C_CTLR1, PE);
                nh_time from = bench_now(b);
                uint8_t bytes[] = {0x55, 0x0f}, got[3];
                master_sends(0x44, bytes, 2, true);
                master_receives(0x44, got, 3);
                bus_check(from, list[i].khz);
                bus_times m = bus_measure(from);
                CHECK(m.hold >= 290);
                /* A slow rise makes each pulse longer by just that, because the high time counts
                 * from the moment SCL is high. */
                double cycle = 1e3 / (list[i].pll ? 48 : 8) / (1 + errors[e]);
                CHECK_NEAR(m.period, (list[i].cycles + 1) * cycle + (slow ? 250 : 0), slow ? cycle : 0.01);
                rig_end();
            }
}

TEST(nobody_answers) {
    start();
    enable(V_I2C_ERROR);
    set16(I2C_CTLR2, 8 | 1 << 8);
    nh_time from = bench_now(b);
    address(0x45 << 1);
    CHECK((flags() & (AF | ADDR)) == AF && entered() == V_I2C_ERROR);
    set16(I2C_STAR1, 0);
    mret();
    CHECK(entered() < 0 && !(flags() & AF));
    /* SCL stays low until the program decides (RM 13.5.2). */
    run_for(NH_MS);
    CHECK(!bus_level(BUS_SCL));
    one(STOP, 0);
    await_free();
    bus_saw(from, "S 8a- P");
    /* Refused data */
    target.accepts = 1;
    from = bench_now(b);
    address(0x44 << 1);
    get16(I2C_STAR2);
    set16(I2C_DATAR, 1);
    await(TXE);
    set16(I2C_DATAR, 2);
    await(AF);
    set16(I2C_STAR1, 0);
    one(STOP, 0);
    await_free();
    bus_saw(from, "S 88+ 01+ 02- P");
    bus_check(from, 100);
}

TEST(target_stretches) {
    start();
    target.stretch = 70 * NH_US;
    nh_time from = bench_now(b);
    uint8_t bytes[] = {1, 2, 3}, got[3];
    master_sends(0x44, bytes, 3, true);
    bus_saw(from, "S 88+ 01+ 02+ 03+ P");
    CHECK(bench_now(b) - from > 4 * 160 * NH_US);
    master_receives(0x44, got, 3);
    bus_check(from, 100);
}

/* RM 13.3: the master itself holds SCL low while the program is late. */
TEST(program_is_late) {
    start();
    nh_time begin = bench_now(b), from = begin;
    one(START, 0);
    run_for(500 * NH_US);
    bus_saw(from, "S");
    CHECK(!bus_level(BUS_SCL));
    await(SB);
    set16(I2C_DATAR, 0x88);
    run_for(500 * NH_US);
    bus_saw(from, "S 88+");
    CHECK(!bus_level(BUS_SCL));
    await(ADDR);
    get16(I2C_STAR2);
    run_for(500 * NH_US);
    bus_saw(from, "S 88+");
    CHECK(!(flags() & BTF));
    set16(I2C_DATAR, 0x11);
    run_for(500 * NH_US);
    bus_saw(from, "S 88+ 11+");
    CHECK((flags() & (TXE | BTF)) == (TXE | BTF));
    set16(I2C_DATAR, 0x22);
    CHECK(!(flags() & BTF));
    run_for(500 * NH_US);
    /* STOP while a byte is still on its way comes after it. */
    set16(I2C_DATAR, 0x33);
    one(STOP, 0);
    run_for(500 * NH_US);
    bus_saw(from, "S 88+ 11+ 22+ 33+ P");
    /* A byte that the master has refused is the last one, however late the STOP comes. */
    from = bench_now(b);
    target.gives[0] = 0x4b;
    address(0x89);
    get16(I2C_STAR2);
    run_for(500 * NH_US);
    CHECK(get16(I2C_DATAR) == 0x4b);
    run_for(500 * NH_US);
    bus_saw(from, "S 89+ 4b-");
    CHECK(!bus_level(BUS_SCL) && !(flags() & RXNE));
    one(STOP, 0);
    await_free();
    bus_saw(from, "S 89+ 4b- P");
    bus_check(begin, 100);
}

/* ------------------------------------------------------- errors on the bus */

static void hold_sda(void *low) {
    bus_pull(0, BUS_SDA, low != NULL);
}

/* RM 13.5.3 */
TEST(loses_the_arbitration) {
    start();
    enable(V_I2C_ERROR);
    set16(I2C_CTLR2, 8 | 1 << 8);
    one(START, 0);
    await(SB);
    nh_time begin = bench_now(b);
    /* The bits of 0x88 are high from 10 µs on, every 10. The second one is a zero, so that nothing
     * is seen there, but the fifth is a one. */
    at(begin + 17 * NH_US, hold_sda, &begin);
    set16(I2C_DATAR, 0x88);
    await(ARLO);
    CHECK(entered() == V_I2C_ERROR);
    CHECK_NEAR((double)(bench_now(b) - begin) / NH_US, 50, 1.1);
    CHECK(!(get16(I2C_STAR2) & (MSL | TRA)) && !bus_is_free());
    CHECK(bench_drives(b, SDA) == NH_Z && bench_drives(b, SCL) == NH_Z);
    set16(I2C_STAR1, 0);
    mret();
    /* The other master ends its transfer; a START that waits goes out after that. */
    one(START, 0);
    run_for(100 * NH_US);
    CHECK(!(flags() & SB));
    bus_pull(0, BUS_SDA, false);
    nh_time from = bench_now(b);
    await(SB);
    CHECK_NEAR(bus_measure(from).gap, 5000, 200);
    set16(I2C_DATAR, 0x88);
    await(ADDR);
}

/* RM 13.5.1: as master the transfer goes on. */
TEST(bus_error_as_master) {
    start();
    one(START, 0);
    await(SB);
    nh_time begin = bench_now(b);
    set16(I2C_DATAR, 0x88);
    /* 0x88 begins with a one: SCL is high from 10 to 15 µs. */
    at(begin + 12 * NH_US, hold_sda, &begin);
    at(begin + 13 * NH_US, hold_sda, NULL);
    await(BERR);
    CHECK(get16(I2C_STAR2) & MSL);
    set16(I2C_STAR1, 0);
    run_for(NH_MS);
    CHECK(!bus_level(BUS_SCL)); /* the target is confused and has not answered, the master waits */
    CHECK(flags() & AF);
}

/* RM 13.11.1: SWRST for a bus that seems busy without being it */
TEST(software_reset) {
    start();
    bus_pull(0, BUS_SCL, true);
    CHECK(!bus_is_free());
    bus_pull(0, BUS_SCL, false);
    CHECK(!bus_is_free()); /* only a STOP would tell */
    set16(I2C_CTLR1, SWRST);
    CHECK(get16(I2C_CTLR1) == SWRST && get16(I2C_CTLR2) == 0 && get16(I2C_CKCFGR) == 0);
    set16(I2C_CTLR2, 8);
    fault("while SWRST holds it in reset");
    set16(I2C_CTLR1, 0);
    CHECK(bus_is_free());
    set16(I2C_CTLR2, 8);
    set16(I2C_CKCFGR, 40);
    set16(I2C_CTLR1, PE);
    uint8_t byte = 9;
    master_sends(0x44, &byte, 1, true);
}

/* ------------------------------------------------------- more of the master */

/* RM 13.3; the target is at 0x2a5, whose header looks like the address 0x7a. */
TEST(ten_bits) {
    start();
    bus_target_at(0x7a);
    target.gives[0] = 0x77;
    nh_time from = bench_now(b);
    one(START, 0);
    await(SB);
    set16(I2C_DATAR, 0xf4);
    await(ADD10);
    CHECK(!(flags() & ADDR));
    set16(I2C_DATAR, 0xa5);
    CHECK(!(flags() & ADD10));
    await(ADDR);
    CHECK(get16(I2C_STAR2) & TRA);
    set16(I2C_DATAR, 0x12);
    await(BTF);
    one(START, 0);
    await(SB);
    set16(I2C_DATAR, 0xf5);
    await(ADDR);
    one(0, ACK);
    CHECK(!(get16(I2C_STAR2) & TRA));
    one(STOP, 0);
    await(RXNE);
    CHECK(get16(I2C_DATAR) == 0x77);
    await_free();
    bus_saw(from, "S f4+ a5+ 12+ S f5+ 77- P");
}

/* RM 13.10, by long division; n is at most 6 */
static uint32_t checksum(const uint8_t *bytes, int n) {
    uint64_t rest = 0;
    for (int i = 0; i < n; i++)
        rest = rest << 8 | bytes[i];
    rest <<= 8;
    for (int bit = 63; bit >= 8; bit--)
        if (rest >> bit & 1)
            rest ^= 0x107ull << (bit - 8);
    return (uint32_t)rest;
}

TEST(error_checking) {
    static const uint8_t known[] = "123456";
    CHECK(checksum((const uint8_t *)"12345", 5) == 0xcb && known[0] == '1'); /* of CRC-8/SMBUS */
    start();
    one(ENPEC, 0);
    nh_time from = bench_now(b);
    address(0x88);
    get16(I2C_STAR2);
    set16(I2C_DATAR, 0x12);
    await(TXE);
    set16(I2C_DATAR, 0x34);
    await(TXE);
    uint8_t message[] = {0x88, 0x12, 0x34, 0, 0};
    CHECK(get16(I2C_STAR2) >> 8 == checksum(message, 3));
    one(PEC, 0);
    await(BTF);
    CHECK(!(get16(I2C_CTLR1) & PEC));
    one(STOP, 0);
    await_free();
    char want[40];
    snprintf(want, sizeof want, "S 88+ 12+ 34+ %02x+ P", checksum(message, 3));
    bus_saw(from, want);
    for (int wrong = 0; wrong < 2; wrong++) {
        uint8_t answer[] = {0x89, 0xab, 0xcd};
        target.gives[0] = 0xab;
        target.gives[1] = 0xcd;
        target.gives[2] = (uint8_t)(checksum(answer, 3) ^ (uint32_t)wrong << 3);
        one(ACK, POS);
        address(0x89);
        get16(I2C_STAR2);
        await(RXNE);
        CHECK(get16(I2C_DATAR) == 0xab);
        await(RXNE);
        CHECK(get16(I2C_DATAR) == 0xcd);
        one(PEC | STOP, ACK);
        await(RXNE);
        CHECK(((flags() & PECERR) != 0) == (wrong == 1));
        CHECK(get16(I2C_DATAR) == target.gives[2]);
        set16(I2C_STAR1, 0);
        await_free();
    }
}

/* ----------------------------------------------------------------- slave */

/* What the program does as slave, with every chance it gets. */
static struct {
    uint8_t taken[64], gives[64];
    int count, given, stops, addressed, refused;
    uint32_t two; /* STAR2 with the last ADDR */
    bool lazy;    /* leaves data where it is */
} slave;

static void serve(void) {
    uint32_t f = flags();
    if (f & ADDR) {
        slave.two = get16(I2C_STAR2);
        slave.addressed++;
    }
    if (f & AF) {
        set16(I2C_STAR1, ~(uint32_t)AF & 0xffff);
        slave.refused++;
    }
    if (f & STOPF) {
        one(0, 0);
        slave.stops++;
    }
    if (slave.lazy)
        return;
    if (f & RXNE)
        slave.taken[slave.count++] = (uint8_t)get16(I2C_DATAR);
    else if ((f & TXE) && (get16(I2C_STAR2) & TRA) && !(f & AF))
        set16(I2C_DATAR, slave.gives[slave.given++]);
}

/* The other master is device 0. It lets the program run while it waits. */
static void waits(nh_time t) {
    for (nh_time end = bench_now(b) + t; bench_now(b) < end; serve())
        run_for(500 * NH_NS);
}
static void clock_up(void) {
    bus_pull(0, BUS_SCL, false);
    for (int i = 0; !bus_level(BUS_SCL); i++) {
        CHECK(i < 1000);
        waits(NH_US);
    }
    waits(5 * NH_US);
}
static void other_starts(void) {
    bus_pull(0, BUS_SDA, false);
    waits(5 * NH_US);
    clock_up();
    bus_pull(0, BUS_SDA, true);
    waits(5 * NH_US);
    bus_pull(0, BUS_SCL, true);
    waits(NH_US);
}
static void other_stops(void) {
    bus_pull(0, BUS_SDA, true);
    waits(5 * NH_US);
    clock_up();
    bus_pull(0, BUS_SDA, false);
    waits(5 * NH_US);
}
static bool other_bit(bool high) {
    bus_pull(0, BUS_SDA, !high);
    waits(4 * NH_US);
    clock_up();
    bool level = bus_level(BUS_SDA);
    bus_pull(0, BUS_SCL, true);
    waits(NH_US);
    return level;
}
static bool other_sends(uint32_t byte) {
    for (int i = 7; i >= 0; i--)
        other_bit(byte >> i & 1);
    return !other_bit(true);
}
static uint32_t other_reads(bool ack) {
    uint32_t byte = 0;
    for (int i = 0; i < 8; i++)
        byte = byte << 1 | other_bit(true);
    other_bit(!ack);
    return byte;
}

static void start_slave(uint32_t ctlr1) {
    start();
    target.gone = true;
    memset(&slave, 0, sizeof slave);
    for (int i = 0; i < 64; i++)
        slave.gives[i] = (uint8_t)(0xa1 + 7 * i);
    set16(I2C_OADDR1, 0x31 << 1);
    set16(I2C_CTLR1, PE | ACK | ctlr1);
    waits(20 * NH_US);
}

/* Figure 13-7 */
TEST(slave_takes) {
    start_slave(0);
    other_starts();
    CHECK(!other_sends(0x32 << 1)); /* for somebody else */
    other_stops();
    CHECK(slave.addressed == 0 && slave.stops == 0);
    other_starts();
    CHECK(other_sends(0x31 << 1));
    for (uint32_t i = 0; i < 5; i++)
        CHECK(other_sends(0x10 + i));
    other_stops();
    CHECK(slave.addressed == 1 && slave.stops == 1 && slave.count == 5);
    CHECK((slave.two & (TRA | MSL | GENCALL | DUALF | BUSY)) == BUSY);
    for (int i = 0; i < 5; i++)
        CHECK(slave.taken[i] == 0x10 + i);
    CHECK(flags() == 0 && bus_is_free());
    bus_check(0, 100);
}

/* Figure 13-6, and a change of direction with a repeated START */
TEST(slave_gives) {
    start_slave(0);
    other_starts();
    CHECK(other_sends(0x62));
    CHECK(other_sends(0x99));
    other_starts();
    CHECK(other_sends(0x63));
    for (int i = 0; i < 4; i++)
        CHECK(other_reads(i < 3) == slave.gives[i]);
    other_stops();
    CHECK(slave.addressed == 2 && slave.count == 1 && slave.taken[0] == 0x99 && slave.refused == 1);
    CHECK((slave.two & (TRA | MSL)) == TRA);
    CHECK(flags() == 0 || flags() == TXE);
}

static void works_again(void *arg) {
    (void)arg;
    CHECK(!bus_level(BUS_SCL) && (flags() & (RXNE | BTF)) == (RXNE | BTF));
    slave.lazy = false;
}

/* The slave holds SCL while the program is late (RM 13.6). */
TEST(slave_stretches) {
    start_slave(0);
    slave.lazy = true;
    other_starts();
    CHECK(other_sends(0x62));
    CHECK(other_sends(1));
    CHECK(other_sends(2));
    nh_time begin = bench_now(b);
    at(begin + 100 * NH_US, works_again, NULL);
    CHECK(other_sends(3));
    other_stops();
    CHECK(edge_of(SCL, true, begin, 0) >= begin + 100 * NH_US);
    CHECK(slave.count == 3 && slave.taken[0] == 1 && slave.taken[1] == 2 && slave.taken[2] == 3);
}

/* RM 13.5.4 */
TEST(slave_may_not_stretch) {
    start_slave(NOSTRETCH);
    slave.lazy = true;
    other_starts();
    CHECK(other_sends(0x62));
    for (uint32_t i = 1; i <= 3; i++)
        CHECK(other_sends(i));
    CHECK(flags() & OVR);
    CHECK(get16(I2C_DATAR) == 1);
    other_stops();
    set16(I2C_STAR1, 0);
    slave.lazy = false;
    other_starts();
    CHECK(other_sends(0x63));
    /* The program writes the first byte while SCL is low before its first pulse, the second one
     * while the first is on its way, and then no more. */
    for (int i = 0; i < 8; i++) {
        slave.lazy = slave.given == 2;
        CHECK(other_bit(true) == (slave.gives[0] >> (7 - i) & 1));
    }
    other_bit(false);
    CHECK(slave.given == 2 && !(flags() & OVR));
    CHECK(other_reads(true) == slave.gives[1] && !(flags() & OVR));
    CHECK(other_reads(false) == slave.gives[1] && (flags() & OVR));
    other_stops();
}

TEST(slave_addresses) {
    start_slave(ENGC);
    set16(I2C_OADDR2, 0x52 << 1 | 1);
    static const struct {
        uint32_t byte, two;
    } list[] = {{0x62, 0}, {0xa4, DUALF}, {0x00, GENCALL}};
    for (int i = 0; i < 3; i++) {
        other_starts();
        CHECK(other_sends(list[i].byte));
        CHECK((slave.two & (DUALF | GENCALL)) == list[i].two);
        other_stops();
        CHECK(!(get16(I2C_STAR2) & (DUALF | GENCALL)));
    }
    /* RM 13.11.3: ten bits, 0x1c3 */
    set16(I2C_OADDR1, 1 << 15 | 0x1c3);
    set16(I2C_OADDR2, 0);
    slave.addressed = 0;
    other_starts();
    CHECK(!other_sends(0x62));
    other_stops();
    other_starts();
    CHECK(other_sends(0xf2) && slave.addressed == 0);
    CHECK(other_sends(0xc3) && slave.addressed == 1);
    CHECK(other_sends(0x5e));
    other_starts();
    CHECK(other_sends(0xf3) && slave.addressed == 2 && (slave.two & TRA));
    CHECK(other_reads(false) == slave.gives[0]);
    other_stops();
    CHECK(slave.count == 1 && slave.taken[0] == 0x5e);
    other_starts();
    CHECK(other_sends(0xf2));
    CHECK(!other_sends(0xc4)); /* its lower part belongs to another */
    other_stops();
    CHECK(slave.addressed == 2);
    /* RM 13.11.1: without ACK nobody is at home. */
    set16(I2C_OADDR1, 0x62);
    one(0, ACK);
    other_starts();
    CHECK(!other_sends(0x62));
    other_stops();
}

/* RM 13.5.1: a START in the middle of a byte. The slave lets go and takes it for a new one. */
TEST(bus_error_as_slave) {
    start_slave(0);
    other_starts();
    CHECK(other_sends(0x62));
    for (int i = 0; i < 3; i++)
        other_bit(true);
    other_starts();
    CHECK(flags() & BERR);
    set16(I2C_STAR1, 0);
    CHECK(other_sends(0x62) && other_sends(0x42));
    other_stops();
    CHECK(slave.count == 1 && slave.taken[0] == 0x42);
}

/* ------------------------------------------------------ rules and the rest */

TEST(interrupts) {
    enum { ITEVTEN = 1 << 9, ITBUFEN = 1 << 10 };
    start();
    enable(V_I2C_EVENT);
    set16(I2C_CTLR2, 8 | ITEVTEN);
    one(START, 0);
    run_for(20 * NH_US);
    CHECK(entered() == V_I2C_EVENT);
    flags();
    set16(I2C_DATAR, 0x88);
    mret();
    CHECK(entered() < 0);
    run_for(100 * NH_US);
    CHECK(entered() == V_I2C_EVENT);
    flags();
    get16(I2C_STAR2);
    mret();
    CHECK(entered() < 0); /* TxE alone needs ITBUFEN */
    set16(I2C_CTLR2, 8 | ITEVTEN | ITBUFEN);
    CHECK(entered() == V_I2C_EVENT);
}

static void complains(uint32_t cfglr, uint32_t freq, uint32_t ccr, const char *text) {
    start();
    rig_wires(NULL); /* they do not like pins that drive high */
    set(PORT_C + CFGLR, cfglr);
    set16(I2C_CTLR2, freq);
    set16(I2C_CKCFGR, ccr);
    one(START, 0);
    run_for(20 * NH_US);
    fault(text);
}

TEST(rules) {
    complains(0x44444bb4, 8, 40, "are not open-drain outputs");
    complains(0x44444ff4, 48, 40, "FREQ in I2C1_CTLR2 is 48, but HCLK is 8.0 MHz");
    complains(0x44444ff4, 8, 1, "CCR in I2C1_CKCFGR is 1, which is too small");
    start();
    one(START, 0);
    run_for(20 * NH_US);
    set16(I2C_DATAR, 0x88);
    fault("I2C1_STAR1 was not read before");
    set(RCC_APB1PCENR, 0);
    fault("is switched off in the middle of a transfer");
    /* RM 13.3: the last byte has to be refused, or the target goes on and may hold SDA. */
    for (uint32_t end = START; end <= STOP; end += STOP - START) {
        start();
        target.gives[0] = target.gives[1] = 0;
        one(ACK, 0);
        address(0x89);
        flags();
        get16(I2C_STAR2);
        await(RXNE);
        one(end, 0);
        run_for(200 * NH_US);
        fault("ends a reception whose last byte it has acknowledged");
    }
}

TEST(wake_ups) {
    start();
    int before = rig_wakes();
    run_for(NH_S);
    CHECK(rig_wakes() == before);
    uint8_t bytes[9] = {0};
    master_sends(0x44, bytes, 9, true);
    CHECK(rig_wakes() - before <= 3 * 9 * 10 + 10);
}

int main(void) {
    RUN(sends);
    RUN(receives);
    RUN(repeated_start);
    RUN(speeds);
    RUN(nobody_answers);
    RUN(target_stretches);
    RUN(program_is_late);
    RUN(loses_the_arbitration);
    RUN(bus_error_as_master);
    RUN(software_reset);
    RUN(ten_bits);
    RUN(error_checking);
    RUN(slave_takes);
    RUN(slave_gives);
    RUN(slave_stretches);
    RUN(slave_may_not_stretch);
    RUN(slave_addresses);
    RUN(bus_error_as_slave);
    RUN(interrupts);
    RUN(rules);
    RUN(wake_ups);
    puts("ok");
}
