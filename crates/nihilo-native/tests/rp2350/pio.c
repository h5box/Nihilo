/* pio.c - the state machines of PIO. DS 11. The programs named after the manual's are its examples, put into machine
 * code by hand; how long they take there is what is expected here. */
#include "rig.h"

#include <string.h>

/* DS 11.4 */
enum { ALWAYS, NOT_X, X_DEC, NOT_Y, Y_DEC, X_NE_Y, IF_PIN, NOT_OSRE };
enum { PADS, X, Y, NUL, PADDIRS, PC = 5, ISR = 6, OSR = 7, EXEC = 7 };
enum { MOV_DIRS = 3, MOV_EXEC = 4, STATUS = 5, INVERT = 1 << 3, REVERSE = 2 << 3 };
#define DELAY(n) ((n) << 8)
#define JMP(condition, to) ((condition) << 5 | (to))
#define WAIT_GPIO(level, n) (0x2000 | (level) << 7 | (n))
#define WAIT_PIN(level, n) (0x2020 | (level) << 7 | (n))
#define WAIT_IRQ(level, n) (0x2040 | (level) << 7 | (n))
#define WAIT_JMPPIN(level, n) (0x2060 | (level) << 7 | (n))
#define IN(source, n) (0x4000 | (source) << 5 | ((n) & 31))
#define OUT(to, n) (0x6000 | (to) << 5 | ((n) & 31))
#define PUSH 0x8020
#define PUSH_NOBLOCK 0x8000
#define PUSH_IFFULL 0x8060
#define PULL 0x80a0
#define PULL_NOBLOCK 0x8080
#define PULL_IFEMPTY 0x80e0
#define PUT_Y 0x8010 /* mov rxfifo[y], isr */
#define PUT(n) (0x8018 | (n))
#define GET_Y 0x8090
#define GET(n) (0x8098 | (n))
#define MOV(to, from) (0xa000 | (to) << 5 | (from))
#define NOP MOV(Y, Y)
#define IRQ_SET(n) (0xc000 | (n))
#define IRQ_WAIT(n) (0xc020 | (n))
#define IRQ_CLEAR(n) (0xc040 | (n))
#define PREV(n) (0x08 | (n))
#define REL(n) (0x10 | (n))
#define NEXT(n) (0x18 | (n))
#define SETS(to, n) (0xe000 | (to) << 5 | (n))
#define SIDE1(level) ((level) << 12)           /* .side_set 1 */
#define SIDE1_OPT(level) ((2 | (level)) << 11) /* .side_set 1 opt */

#define WRAP(from, to) ((uint32_t)(to) << 7 | (uint32_t)(from) << 12)
#define SIDE_EN BIT(30)
#define SIDE_DIRS BIT(29)
#define JMP_PIN(n) ((uint32_t)(n) << 24)
#define STICKY BIT(17)
#define INLINE_EN(bit) (BIT(18) | (uint32_t)(bit) << 19)
#define FJOIN_RX BIT(31)
#define FJOIN_TX BIT(30)
#define PULL_AT(n) ((uint32_t)((n) & 31) << 25)
#define PUSH_AT(n) ((uint32_t)((n) & 31) << 20)
#define OUT_RIGHT BIT(19)
#define IN_RIGHT BIT(18)
#define AUTOPULL BIT(17)
#define AUTOPUSH BIT(16)
#define RX_PUT BIT(15)
#define RX_GET BIT(14)
#define P_SIDES(n, base) ((uint32_t)(n) << 29 | (uint32_t)(base) << 10)
#define P_SETS(n, base) ((uint32_t)(n) << 26 | (uint32_t)(base) << 5)
#define P_OUTS(n, base) ((uint32_t)(n) << 20 | (uint32_t)(base))
#define P_IN(base) ((uint32_t)(base) << 15)

#define SM(b, i, reg) (PIO(b) + (reg) + SM_STRIDE * (uint32_t)(i))
#define TXF(b, i) (PIO(b) + PIO_TXF + 4 * (uint32_t)(i))
#define RXF(b, i) (PIO(b) + PIO_RXF + 4 * (uint32_t)(i))
enum { IRQ_PIO0_0 = 15, IRQ_PIO0_1 = 16, IRQ_PIO1_0 = 17, F_PIO0 = 6, R_PIO0 = 11 };
#define CYCLES(n) ((nh_time)((n) * (NH_S / 150e6)))
#define RIGHT (OUT_RIGHT | IN_RIGHT)

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(BIT(6) | BIT(9) | 7u << R_PIO0);
}
static void pad(int n, int block) {
    set(PADS_GPIO((uint32_t)n), 0x40);
    set(IO_CTRL((uint32_t)n), F_PIO0 + (uint32_t)block);
}
static void load(int block, const uint16_t *code, int n) {
    for (int i = 0; i < n; i++)
        set(PIO(block) + PIO_CODE + 4 * (uint32_t)i, code[i]);
}
#define LOAD(block, code) load(block, code, sizeof(code) / sizeof *(code))
static void run(int block, uint32_t machines) {
    on(PIO(block) + PIO_CTRL, machines);
}
static void does(int block, int i, uint32_t instr) {
    set(SM(block, i, SM_INSTR), instr);
}

/* The last edges of a pin, the newest first, in cycles before now */
static int last_edges(int pin, double *ago, int most) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges), found = 0;
    for (int i = n - 1; i >= 0 && found < most; i--)
        if (edges[i].pin == pin)
            ago[found++] = (double)(bench_now(b) - edges[i].at) * 150e-6;
    return found;
}

/* DS table 1053 and on */
TEST(starts) {
    ready();
    for (int n = 0; n < 3; n++) {
        CHECK(!get(PIO(n) + PIO_CTRL) && get(PIO(n) + PIO_FSTAT) == 0x0f000f00 && !get(PIO(n) + PIO_FLEVEL));
        CHECK(get(PIO(n) + PIO_CFGINFO) == 0x10200404);
        CHECK(get(PIO(n) + PIO_INTR) == 0xf0);
        for (int i = 0; i < 4; i++) {
            CHECK(get(SM(n, i, SM_CLKDIV)) == 0x10000 && get(SM(n, i, SM_EXECCTRL)) == 0x1f000);
            CHECK(get(SM(n, i, SM_SHIFTCTRL)) == RIGHT && get(SM(n, i, SM_PINCTRL)) == 5u << 26);
        }
    }
}

/* DS 11.5.2: four cycles in each round, two of them high; the same without the jump; and with a divider */
TEST(squarewave) {
    static const uint16_t code[] = {SETS(PADDIRS, 1), SETS(PADS, 1) | DELAY(1), SETS(PADS, 0), JMP(ALWAYS, 1)};
    static const uint16_t wrapped[] = {SETS(PADDIRS, 1), SETS(PADS, 1) | DELAY(1), SETS(PADS, 0) | DELAY(1)};
    double ago[8];
    ready();
    pad(4, 0);
    LOAD(0, code);
    set(SM(0, 0, SM_PINCTRL), P_SETS(1, 4));
    run(0, 1);
    run_for(NH_US);
    CHECK(last_edges(PIN_GPIO4, ago, 8) == 8);
    for (int i = 0; i < 6; i++)
        CHECK_NEAR(ago[i + 2] - ago[i], 4, 0.01);
    CHECK_NEAR(ago[1] - ago[0], 2, 0.01);
    /* The second machine of the last block, from the middle of its memory */
    pad(5, 2);
    for (uint32_t i = 0; i < 3; i++)
        set(PIO(2) + PIO_CODE + 4 * (20 + i), wrapped[i]);
    set(SM(2, 1, SM_PINCTRL), P_SETS(1, 5));
    set(SM(2, 1, SM_EXECCTRL), WRAP(22, 21));
    set(SM(2, 1, SM_CLKDIV), 2 << 16 | 128 << 8);
    does(2, 1, JMP(ALWAYS, 20));
    run(2, 2);
    run_for(NH_US);
    CHECK(last_edges(PIN_GPIO5, ago, 8) == 8);
    /* DS 11.5.5: 2.5 is 2 and 3 in turns. */
    CHECK_NEAR(ago[2] - ago[0], 10, 0.01);
    CHECK_NEAR(ago[1] - ago[0], 5, 0.01);
    /* A machine that is stopped leaves its pads as they are. */
    off(PIO(2) + PIO_CTRL, 2);
    int n = last_edges(PIN_GPIO5, ago, 8);
    double then = ago[0];
    run_for(NH_US);
    CHECK(n == 8 && last_edges(PIN_GPIO5, ago, 8) == 8);
    CHECK_NEAR(ago[0] - then, 150, 0.1);
}

/* DS 11.5.4, figure 53: a word in two cycles, through both FIFOs */
TEST(auto_push_pull) {
    static const uint16_t code[] = {OUT(X, 32), IN(X, 32)};
    ready();
    LOAD(0, code);
    set(SM(0, 0, SM_SHIFTCTRL), RIGHT | AUTOPULL | AUTOPUSH);
    set(SM(0, 0, SM_EXECCTRL), WRAP(1, 0));
    for (uint32_t i = 0; i < 4; i++)
        set(TXF(0, 0), 100 + i);
    CHECK((get(PIO(0) + PIO_FLEVEL) & 15) == 4 && get(PIO(0) + PIO_FSTAT) >> 16 & 1);
    set(TXF(0, 0), 999);
    CHECK(get(PIO(0) + PIO_FDEBUG) == BIT(16)); /* TXOVER */
    set(PIO(0) + PIO_FDEBUG, BIT(16));
    run(0, 1);
    run_for(CYCLES(1 + 2 * 4 + 1));
    CHECK((get(PIO(0) + PIO_FLEVEL) & 0xff) == 0x40);
    CHECK(get(PIO(0) + PIO_FSTAT) & 1);
    for (uint32_t i = 0; i < 4; i++)
        CHECK(get(RXF(0, 0)) == 100 + i);
    CHECK(get(PIO(0) + PIO_FDEBUG) == BIT(24)); /* TXSTALL: OUT finds nothing */
    /* It comes again while the machine waits: cyw43_bus_pio_spi.c of the SDK clears it and waits for it, however
     * long the last word is out. */
    set(PIO(0) + PIO_FDEBUG, BIT(24));
    run_for(CYCLES(3));
    CHECK(get(PIO(0) + PIO_FDEBUG) == BIT(24));
    get(RXF(0, 0));
    CHECK(get(PIO(0) + PIO_FDEBUG) & BIT(8)); /* RXUNDER */
    /* A full RX FIFO holds IN up. */
    set(PIO(0) + PIO_FDEBUG, ~0u);
    for (uint32_t i = 0; i < 6; i++) {
        set(TXF(0, 0), i);
        run_for(CYCLES(4));
    }
    CHECK(get(PIO(0) + PIO_FDEBUG) & 1 && (get(PIO(0) + PIO_FLEVEL) >> 4 & 15) == 4);
    for (uint32_t i = 0; i < 6; i++) {
        CHECK(get(RXF(0, 0)) == i);
        run_for(CYCLES(4));
    }
}

/* DS 11.5.7 */
TEST(exec_example) {
    static const uint16_t code[] = {JMP(ALWAYS, 0), OUT(EXEC, 32), JMP(ALWAYS, 1)};
    ready();
    LOAD(0, code);
    set(SM(0, 0, SM_SHIFTCTRL), RIGHT | AUTOPULL);
    run(0, 1);
    run_for(NH_US);
    CHECK(!get(SM(0, 0, SM_ADDR)));
    does(0, 0, JMP(ALWAYS, 1));
    set(TXF(0, 0), OUT(X, 32));
    set(TXF(0, 0), 12345678);
    set(TXF(0, 0), IN(X, 32));
    set(TXF(0, 0), PUSH);
    run_for(NH_US);
    CHECK(get(RXF(0, 0)) == 12345678);
    CHECK(get(SM(0, 0, SM_ADDR)) == 1);
}

/* Forced instructions work without the machine, and may stall. */
TEST(forced) {
    ready();
    does(0, 3, SETS(X, 21));
    does(0, 3, IN(X, 5));
    does(0, 3, PUSH);
    CHECK(get(RXF(0, 3)) == 21u << 27); /* it comes in from the left */
    does(0, 3, PULL);
    CHECK(get(SM(0, 3, SM_EXECCTRL)) >> 31);
    set(TXF(0, 3), 0xabcd1234);
    run_for(CYCLES(3));
    CHECK(!(get(SM(0, 3, SM_EXECCTRL)) >> 31));
    does(0, 3, MOV(ISR, REVERSE | OSR));
    does(0, 3, PUSH);
    CHECK(get(RXF(0, 3)) == 0x2c48b3d5);
    does(0, 3, MOV(ISR, INVERT | OSR));
    does(0, 3, PUSH);
    CHECK(get(RXF(0, 3)) == ~0xabcd1234u);
    /* DS 11.4.7: without data and without waiting, X comes */
    does(0, 3, PULL_NOBLOCK);
    does(0, 3, MOV(ISR, OSR));
    does(0, 3, PUSH);
    CHECK(get(RXF(0, 3)) == 21);
    /* A jump in the place of what waits */
    does(0, 3, PULL);
    does(0, 3, JMP(ALWAYS, 7));
    CHECK(!(get(SM(0, 3, SM_EXECCTRL)) >> 31) && get(SM(0, 3, SM_ADDR)) == 7);
}

/* What leaves X and Y by way of the ISR */
static uint32_t shows(int i, uint32_t source) {
    does(0, i, MOV(ISR, source));
    does(0, i, PUSH);
    return get(RXF(0, i));
}

TEST(jumps) {
    ready();
    static const struct {
        uint32_t condition, x, y, x_after, y_after;
        bool taken;
    } cases[] = {
        {ALWAYS, 1, 1, 1, 1, true}, {NOT_X, 0, 1, 0, 1, true},    {NOT_X, 1, 0, 1, 0, false},
        {X_DEC, 2, 5, 1, 5, true},  {X_DEC, 0, 5, ~0u, 5, false}, {NOT_Y, 1, 0, 1, 0, true},
        {NOT_Y, 0, 3, 0, 3, false}, {Y_DEC, 5, 1, 5, 0, true},    {Y_DEC, 5, 0, 5, ~0u, false},
        {X_NE_Y, 3, 4, 3, 4, true}, {X_NE_Y, 4, 4, 4, 4, false},
    };
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; i++) {
        does(0, 1, JMP(ALWAYS, 3));
        does(0, 1, SETS(X, cases[i].x));
        does(0, 1, SETS(Y, cases[i].y));
        does(0, 1, JMP(cases[i].condition, 17));
        CHECK(get(SM(0, 1, SM_ADDR)) == (cases[i].taken ? 17u : 3u));
        CHECK(shows(1, X) == cases[i].x_after && shows(1, Y) == cases[i].y_after);
    }
    /* !OSRE looks at the threshold. */
    set(SM(0, 1, SM_SHIFTCTRL), RIGHT | PULL_AT(8));
    does(0, 1, MOV(OSR, X));
    does(0, 1, OUT(NUL, 7));
    does(0, 1, JMP(NOT_OSRE, 5));
    CHECK(get(SM(0, 1, SM_ADDR)) == 5);
    does(0, 1, OUT(NUL, 1));
    does(0, 1, JMP(NOT_OSRE, 6));
    CHECK(get(SM(0, 1, SM_ADDR)) == 5);
    /* JMP PIN takes the pad by its own number. */
    set(PADS_GPIO(9), 0x40);
    set(SM(0, 1, SM_EXECCTRL), JMP_PIN(9));
    does(0, 1, JMP(IF_PIN, 8));
    CHECK(get(SM(0, 1, SM_ADDR)) == 5);
    bench_wire(b, PIN_GPIO9, NH_HIGH);
    run_for(CYCLES(4));
    does(0, 1, JMP(IF_PIN, 8));
    CHECK(get(SM(0, 1, SM_ADDR)) == 8);
}

TEST(shifts) {
    ready();
    /* To the left: what comes first ends up on top. */
    set(SM(0, 0, SM_SHIFTCTRL), 0);
    does(0, 0, SETS(X, 5));
    does(0, 0, SETS(Y, 2));
    does(0, 0, IN(X, 4));
    does(0, 0, IN(Y, 3));
    does(0, 0, PUSH);
    CHECK(get(RXF(0, 0)) == (5 << 3 | 2));
    set(TXF(0, 0), 0xc0000001);
    does(0, 0, PULL);
    does(0, 0, OUT(X, 3));
    CHECK(shows(0, X) == 6 && shows(0, OSR) == 8);
    /* OUT ISR sets the counter, MOV ISR clears it: seen by PUSH IFFULL. */
    set(SM(0, 0, SM_SHIFTCTRL), RIGHT | PUSH_AT(12));
    does(0, 0, MOV(OSR, INVERT | NUL));
    does(0, 0, OUT(ISR, 11));
    does(0, 0, PUSH_IFFULL);
    CHECK(!(get(PIO(0) + PIO_FLEVEL) & 0xf0));
    does(0, 0, OUT(ISR, 12));
    does(0, 0, PUSH_IFFULL);
    CHECK(get(RXF(0, 0)) == 0xfff);
    /* PULL IFEMPTY waits for the threshold. */
    set(SM(0, 0, SM_SHIFTCTRL), RIGHT | PULL_AT(16));
    set(TXF(0, 0), 0x55);
    does(0, 0, MOV(OSR, NUL));
    does(0, 0, OUT(NUL, 15));
    does(0, 0, PULL_IFEMPTY);
    CHECK(shows(0, OSR) == 0);
    does(0, 0, OUT(NUL, 1));
    does(0, 0, PULL_IFEMPTY);
    CHECK(shows(0, OSR) == 0x55);
    /* PUSH that does not wait loses the word and says so. */
    for (int i = 0; i < 5; i++)
        does(0, 0, PUSH_NOBLOCK);
    CHECK(get(PIO(0) + PIO_FDEBUG) == 1 && (get(PIO(0) + PIO_FLEVEL) & 0xff) == 0x40);
    /* SM_RESTART: DS table 1053 */
    does(0, 0, SETS(X, 9));
    does(0, 0, MOV(ISR, X));
    on(PIO(0) + PIO_CTRL, 1 << 4);
    set(PIO(0) + PIO_FDEBUG, ~0u);
    for (int i = 0; i < 4; i++)
        get(RXF(0, 0));
    does(0, 0, PUSH);
    CHECK(!get(RXF(0, 0)) && shows(0, X) == 9);
    CHECK(!get(PIO(0) + PIO_CTRL));
}

/* DS 11.5.3 and table 1064 */
TEST(fifos) {
    ready();
    set(SM(0, 2, SM_SHIFTCTRL), RIGHT | FJOIN_TX);
    for (uint32_t i = 0; i < 8; i++)
        set(TXF(0, 2), i + 1);
    CHECK(get(PIO(0) + PIO_FLEVEL) == 8 << 16 && !get(PIO(0) + PIO_FDEBUG));
    CHECK((get(PIO(0) + PIO_FSTAT) & 0x04040404) == (4u << 16 | 4 << 8 | 4)); /* RX both full and empty */
    for (uint32_t i = 0; i < 3; i++)
        does(0, 2, PULL);
    does(0, 2, OUT(PC, 32));
    CHECK(get(SM(0, 2, SM_ADDR)) == 3);
    set(SM(0, 2, SM_SHIFTCTRL), RIGHT | FJOIN_RX);
    CHECK(!get(PIO(0) + PIO_FLEVEL)); /* "discards any data" */
    for (uint32_t i = 0; i < 8; i++) {
        does(0, 2, SETS(Y, i + 10));
        does(0, 2, MOV(ISR, Y));
        does(0, 2, PUSH);
    }
    CHECK(get(PIO(0) + PIO_FLEVEL) == 8 << 20);
    set(TXF(0, 2), 0);
    CHECK(get(PIO(0) + PIO_FDEBUG) == BIT(18));
    for (uint32_t i = 0; i < 8; i++)
        CHECK(get(RXF(0, 2)) == i + 10);
    /* As registers that the machine writes, DS 11.4.8 */
    set(SM(0, 2, SM_SHIFTCTRL), RIGHT | RX_PUT);
    does(0, 2, SETS(Y, 3));
    does(0, 2, MOV(ISR, INVERT | Y));
    does(0, 2, PUT_Y);
    does(0, 2, PUT(1));
    CHECK(get(PIO(0) + PIO_PUTGET + 0x2c) == ~3u && get(PIO(0) + PIO_PUTGET + 0x24) == ~3u);
    no_fault();
    set(PIO(0) + PIO_PUTGET + 0x20, 1);
    expect_fault("FJOIN_RX_PUT");
    /* and that it reads */
    set(SM(0, 2, SM_SHIFTCTRL), RIGHT | RX_GET);
    set(PIO(0) + PIO_PUTGET + 0x28, 12);
    set(PIO(0) + PIO_PUTGET + 0x2c, 13);
    does(0, 2, GET(2));
    does(0, 2, OUT(PC, 5));
    CHECK(get(SM(0, 2, SM_ADDR)) == 12);
    does(0, 2, GET_Y);
    does(0, 2, OUT(PC, 5));
    CHECK(get(SM(0, 2, SM_ADDR)) == 13);
    /* STATUS */
    set(SM(0, 1, SM_EXECCTRL), 2);
    CHECK(shows(1, STATUS) == ~0u);
    set(TXF(0, 1), 0);
    set(TXF(0, 1), 0);
    CHECK(shows(1, STATUS) == 0);
    set(SM(0, 1, SM_EXECCTRL), 1 << 5 | 1);
    CHECK(shows(1, STATUS) == ~0u);
    set(SM(0, 1, SM_EXECCTRL), 2 << 5 | 16 | 6); /* flag 6 of the next block */
    CHECK(shows(1, STATUS) == 0);
    set(PIO(1) + PIO_IRQ_FORCE, BIT(6));
    CHECK(shows(1, STATUS) == ~0u);
}

static int from, to;
static void joined(void) {
    bench_wire(b, to, bench_level(b, from) ? NH_HIGH : NH_LOW);
}
static void joins(int out, int in) {
    from = out, to = in;
    rig_wires(joined);
    joined();
}

/* DS 11.5.6.3: the synchroniser costs two cycles, and may be left out. */
TEST(synchronisers) {
    static const uint16_t code[] = {SETS(PADDIRS, 1), SETS(PADS, 1), WAIT_PIN(1, 0), SETS(PADS, 0), WAIT_PIN(0, 0)};
    double ago[8], high[2];
    ready();
    pad(4, 0);
    set(PADS_GPIO(12), 0x40);
    joins(PIN_GPIO4, PIN_GPIO12);
    LOAD(0, code);
    set(SM(0, 0, SM_PINCTRL), P_SETS(1, 4) | P_IN(12));
    set(SM(0, 0, SM_EXECCTRL), WRAP(4, 1));
    run(0, 1);
    for (int i = 0; i < 2; i++) {
        run_for(NH_US);
        CHECK(last_edges(PIN_GPIO4, ago, 8) == 8);
        high[i] = ago[1] - ago[0];
        CHECK_NEAR(ago[3] - ago[1], 2 * high[i], 0.01);
        set(PIO(0) + PIO_BYPASS, BIT(12));
    }
    CHECK_NEAR(high[0], 4, 0.01);
    CHECK_NEAR(high[1], 2, 0.01);
}

/* DS 11.5.6: groups that wrap, who wins, and OUT_STICKY */
TEST(pads) {
    static const uint16_t both[] = {SETS(PADS, 1), SETS(PADS, 2), JMP(ALWAYS, 2)};
    ready();
    set(SM(0, 0, SM_PINCTRL), P_OUTS(6, 29) | P_SETS(3, 30));
    does(0, 0, MOV(OSR, INVERT | NUL));
    does(0, 0, OUT(PADDIRS, 5));
    CHECK(get(PIO(0) + PIO_PADOE) == (7u << 29 | 3));
    does(0, 0, MOV(PADS, INVERT | NUL));
    CHECK(get(PIO(0) + PIO_PADOUT) == (7u << 29 | 7));
    does(0, 0, SETS(PADS, 2));
    CHECK(get(PIO(0) + PIO_PADOUT) == (5u << 29 | 6));
    does(0, 0, MOV(MOV_DIRS, NUL));
    CHECK(!get(PIO(0) + PIO_PADOE));
    /* Side-set wins over the same machine's SET, and may be the directions. */
    set(SM(0, 0, SM_PINCTRL), P_SETS(5, 8) | P_SIDES(3, 9));
    does(0, 0, SETS(PADS, 31) | 5 << 10);
    CHECK((get(PIO(0) + PIO_PADOUT) >> 8 & 31) == (1 | 5 << 1 | 16));
    set(SM(0, 0, SM_EXECCTRL), SIDE_DIRS | SIDE_EN);
    does(0, 0, NOP | 2 << 10);
    CHECK(!get(PIO(0) + PIO_PADOE));
    does(0, 0, NOP | 6 << 10);
    CHECK(get(PIO(0) + PIO_PADOE) == 2 << 9);

    /* The highest number wins where two write at once. */
    LOAD(1, both);
    for (int i = 1; i < 3; i++)
        set(SM(1, i, SM_PINCTRL), P_SETS(2, i));
    run(1, 6 | 6 << 4 | 6 << 8);
    run_for(CYCLES(8));
    CHECK(get(PIO(1) + PIO_PADOUT) == 4 << 1); /* 2 << 1 of one is overruled by 2 << 2 of the other */
    /* A lower one shows only while the upper one lets go, DS table 1064: INLINE_OUT_EN with OUT_STICKY */
    set(SM(1, 3, SM_EXECCTRL), STICKY | INLINE_EN(1));
    set(SM(1, 3, SM_PINCTRL), P_OUTS(1, 20));
    set(SM(1, 0, SM_PINCTRL), P_SETS(1, 20));
    does(1, 3, SETS(X, 3));
    does(1, 3, MOV(PADS, X));
    does(1, 0, SETS(PADS, 0));
    CHECK(get(PIO(1) + PIO_PADOUT) >> 20 & 1);
    does(1, 3, MOV(PADS, NUL));
    does(1, 0, SETS(PADS, 0));
    CHECK(!(get(PIO(1) + PIO_PADOUT) >> 20 & 1));
    /* IN_COUNT masks, and the group turns with IN_BASE. */
    for (uint32_t n = 0; n < 30; n++)
        set(PADS_GPIO(n), 0x40);
    bench_wire(b, PIN_GPIO29, NH_HIGH);
    bench_wire(b, PIN_GPIO2, NH_HIGH);
    bench_wire(b, PIN_GPIO3, NH_HIGH);
    run_for(CYCLES(5));
    set(SM(0, 1, SM_PINCTRL), P_IN(29));
    CHECK(shows(1, PADS) == (1 | 1 << 5 | 1 << 6));
    set(SM(0, 1, SM_SHIFTCTRL), RIGHT | 6);
    CHECK(shows(1, PADS) == (1 | 1 << 5));
    /* DS 9.11.1: INOVER lies before the machines, and GPIOBASE moves their view. */
    set(IO_CTRL(29), 31 | 1 << 16);
    run_for(CYCLES(5));
    CHECK(shows(1, PADS) == 1 << 5);
    set(IO_CTRL(29), 31);
    set(PIO(0) + PIO_GPIOBASE, 16);
    run_for(CYCLES(5));
    set(SM(0, 1, SM_PINCTRL), P_IN(13));
    CHECK(shows(1, PADS) == 1);
    set(IO_CTRL(17), F_PIO0);
    set(SM(0, 1, SM_PINCTRL), P_SETS(1, 1));
    does(0, 1, SETS(PADS, 1));
    does(0, 1, SETS(PADDIRS, 1));
    CHECK(bench_drives(b, PIN_GPIO17) == NH_HIGH);
}

/* DS 11.4.11 and 11.4.3 */
TEST(flags) {
    static const uint16_t code[] = {
        IRQ_WAIT(REL(1)),     JMP(ALWAYS, 1),                     /* 0 */
        WAIT_IRQ(1, 2),       IRQ_SET(5),         JMP(ALWAYS, 4), /* 2 */
        WAIT_IRQ(1, PREV(3)), IRQ_CLEAR(NEXT(4)), JMP(ALWAYS, 7), /* 5 */
    };
    ready();
    enable(IRQ_PIO0_1);
    LOAD(0, code);
    LOAD(1, code);
    set(PIO(0) + PIO_INTE1, BIT(8 + 5));
    does(0, 2, JMP(ALWAYS, 0));
    does(0, 1, JMP(ALWAYS, 2));
    run(0, 4); /* machine 2: 1 + 2 is flag 3 */
    run_for(NH_US);
    CHECK(get(PIO(0) + PIO_IRQ) == BIT(3) && !get(SM(0, 2, SM_ADDR)));
    /* The next block waits for that one, takes it down, and so lets machine 2 go on. */
    set(PIO(2) + PIO_IRQ_FORCE, BIT(4) | BIT(0));
    does(1, 0, JMP(ALWAYS, 5));
    run(1, 1);
    run_for(NH_US);
    CHECK(!get(PIO(0) + PIO_IRQ) && get(SM(0, 2, SM_ADDR)) == 1 && get(SM(1, 0, SM_ADDR)) == 7);
    CHECK(get(PIO(2) + PIO_IRQ) == BIT(0));
    /* A flag for the core */
    run(0, 2);
    run_for(NH_US);
    CHECK(entered() == NO_HANDLER);
    set(PIO(0) + PIO_IRQ_FORCE, BIT(2));
    run_for(CYCLES(5));
    CHECK(entered() == IRQ_PIO0_1);
    CHECK(get(PIO(0) + PIO_IRQ) == BIT(5));
    set(PIO(0) + PIO_IRQ, BIT(5));
    leave();
    CHECK(entered() == NO_HANDLER);
    /* The levels of the FIFOs, and INTF */
    enable(IRQ_PIO1_0);
    set(PIO(1) + PIO_INTE0, BIT(3));
    does(1, 3, PUSH);
    CHECK(entered() == IRQ_PIO1_0 && get(PIO(1) + PIO_INTS0) == BIT(3));
    get(RXF(1, 3));
    leave();
    CHECK(entered() == NO_HANDLER);
    set(PIO(1) + PIO_INTF0, BIT(9));
    CHECK(entered() == IRQ_PIO1_0 && !(get(PIO(1) + PIO_INTR) & BIT(9)));
    set(PIO(1) + PIO_INTF0, 0);
    leave();
    /* Machines of both neighbours start with one write. */
    set(PIO(1) + PIO_CTRL, 1 | BIT(24) | 2 << 20 | 8 << 16);
    CHECK(get(PIO(2) + PIO_CTRL) == 2 && get(PIO(0) + PIO_CTRL) == (4 | 2 | 8));
    set(PIO(1) + PIO_CTRL, 1 | BIT(25) | 2 << 20 | 15 << 16);
    CHECK(!get(PIO(2) + PIO_CTRL) && !get(PIO(0) + PIO_CTRL));
}

/* DS 11.6.3 and 11.6.4 at 1 Mbaud against UART0, which is tested against the wire elsewhere */
#define UART0_BASE 0x40070000u
static void uart0(void) {
    unreset(BIT(26));
    set(UART0_BASE + 0x24, 9); /* 150 MHz / 16 / 1 MHz = 9.375 */
    set(UART0_BASE + 0x28, 24);
    set(UART0_BASE + 0x2c, 3 << 5 | 16);
    set(UART0_BASE + 0x30, 1 | 1 << 8 | 1 << 9);
}
static const char text[] = "nihilo";

TEST(uart_tx) {
    static const uint16_t code[] = {PULL | SIDE1_OPT(1) | DELAY(7), SETS(X, 7) | SIDE1_OPT(0) | DELAY(7), OUT(PADS, 1),
                                    JMP(X_DEC, 2) | DELAY(6)};
    ready();
    LOAD(0, code);
    set(SM(0, 1, SM_PINCTRL), P_SIDES(2, 8) | P_OUTS(1, 8) | P_SETS(1, 8));
    set(SM(0, 1, SM_EXECCTRL), SIDE_EN | WRAP(3, 0));
    set(SM(0, 1, SM_SHIFTCTRL), RIGHT | FJOIN_TX);
    set(SM(0, 1, SM_CLKDIV), 18 << 16 | 192 << 8); /* 150 MHz / 8 MHz = 18.75 */
    does(0, 1, SETS(PADS, 1));
    does(0, 1, SETS(PADDIRS, 1));
    pad(8, 0);
    set(PADS_GPIO(1), 0x40);
    joins(PIN_GPIO8, PIN_GPIO1);
    set(IO_CTRL(1), 2);
    uart0();
    run(0, 2);
    run_for(5 * NH_US);
    for (int i = 0; text[i]; i++)
        set(TXF(0, 1), (uint32_t)text[i]);
    run_for(70 * NH_US);
    for (int i = 0; text[i]; i++)
        CHECK(get(UART0_BASE) == (uint32_t)text[i]);
    CHECK(get(UART0_BASE + 0x18) & 16);
    /* Without data the line rests, and nobody has to wake up. */
    int wakes = rig_wakes();
    run_for(NH_MS);
    int with = rig_wakes() - wakes;
    off(PIO(0) + PIO_CTRL, 2);
    wakes = rig_wakes();
    run_for(NH_MS);
    CHECK_NEAR(with, rig_wakes() - wakes, 1);
}

TEST(uart_rx_mini) {
    static const uint16_t code[] = {WAIT_PIN(0, 0), SETS(X, 7) | DELAY(10), IN(PADS, 1), JMP(X_DEC, 2) | DELAY(6)};
    ready();
    LOAD(1, code);
    set(PADS_GPIO(0), 0x40);
    set(PADS_GPIO(9), 0x40);
    joins(PIN_GPIO0, PIN_GPIO9);
    uart0();
    set(IO_CTRL(0), 2);
    set(SM(1, 0, SM_PINCTRL), P_IN(9));
    set(SM(1, 0, SM_EXECCTRL), WRAP(3, 0));
    set(SM(1, 0, SM_SHIFTCTRL), RIGHT | AUTOPUSH | PUSH_AT(8) | FJOIN_RX);
    set(SM(1, 0, SM_CLKDIV), 18 << 16 | 192 << 8);
    run_for(NH_US);
    run(1, 1);
    run_for(20 * NH_US);
    CHECK(get(SM(1, 0, SM_ADDR)) == 0);
    for (int i = 0; text[i]; i++)
        set(UART0_BASE, (uint32_t)text[i]);
    run_for(70 * NH_US);
    CHECK(get(PIO(1) + PIO_FLEVEL) == 6 << 4);
    for (int i = 0; text[i]; i++)
        CHECK(get8(RXF(1, 0) + 3) == (uint32_t)text[i]); /* DS 11.6.4: the bits end up on top */
}

/* DS 11.6.1, with the output joined to the input: two cycles for each half of a bit */
TEST(spi_cpha0) {
    static const uint16_t code[] = {OUT(PADS, 1) | SIDE1(0) | DELAY(1), IN(PADS, 1) | SIDE1(1) | DELAY(1)};
    ready();
    LOAD(0, code);
    pad(2, 0);
    pad(3, 0);
    set(PADS_GPIO(4), 0x40);
    joins(PIN_GPIO3, PIN_GPIO4);
    set(PIO(0) + PIO_BYPASS, BIT(4));
    set(SM(0, 0, SM_PINCTRL), P_SETS(2, 2));
    does(0, 0, SETS(PADDIRS, 3));
    set(SM(0, 0, SM_PINCTRL), P_SIDES(1, 2) | P_OUTS(1, 3) | P_IN(4));
    set(SM(0, 0, SM_EXECCTRL), WRAP(1, 0));
    set(SM(0, 0, SM_SHIFTCTRL), AUTOPULL | AUTOPUSH | PULL_AT(8) | PUSH_AT(8));
    run(0, 1);
    for (uint32_t i = 0; i < 4; i++)
        set8(TXF(0, 0), 0x3a + 51 * i);
    run_for(CYCLES(4 * 32 + 6));
    double ago[70];
    CHECK(last_edges(PIN_GPIO2, ago, 70) == 64);
    CHECK_NEAR(ago[63] - ago[0], 126, 0.1);
    for (uint32_t i = 0; i < 4; i++)
        CHECK(get(RXF(0, 0)) == ((0x3a + 51 * i) & 0xff));
}

/* DS 11.6.2 at 800 kHz, fed by the DMA with a byte for a colour: the widths of the pulses tell the bits. */
TEST(ws2812) {
    enum { T1 = 3, T2 = 3, T3 = 4, BYTES = 48, CH0 = 0x50000000 };
    static const uint16_t code[] = {OUT(X, 1) | SIDE1(0) | DELAY(T3 - 1), JMP(NOT_X, 3) | SIDE1(1) | DELAY(T1 - 1),
                                    JMP(ALWAYS, 0) | SIDE1(1) | DELAY(T2 - 1), NOP | SIDE1(0) | DELAY(T2 - 1)};
    ready();
    unreset(BIT(2));
    uint8_t *ram = rig_ram();
    for (int i = 0; i < BYTES; i++)
        ram[i] = (uint8_t)(i * 73 + 5);
    LOAD(0, code);
    pad(16, 0);
    set(SM(0, 0, SM_PINCTRL), P_SETS(1, 16));
    does(0, 0, SETS(PADDIRS, 1));
    set(SM(0, 0, SM_PINCTRL), P_SIDES(1, 16));
    set(SM(0, 0, SM_EXECCTRL), WRAP(3, 0));
    set(SM(0, 0, SM_SHIFTCTRL), AUTOPULL | PULL_AT(8) | FJOIN_TX);
    set(SM(0, 0, SM_CLKDIV), 18 << 16 | 192 << 8);
    run(0, 1);
    nh_time start = bench_now(b);
    set(CH0, 0x20000000);
    set(CH0 + 4, TXF(0, 0));
    set(CH0 + 8, BYTES);
    set(CH0 + 0xc, 1 | 1 << 4 | 0 << 17); /* bytes, DREQ_PIO0_TX0 */
    run_for(BYTES * 8 * 1250 * NH_NS + 2 * NH_US);
    CHECK(!(get(CH0 + 0xc) & BIT(26)));
    const bench_edge *edges;
    int n = bench_edges(b, &edges), bits = 0;
    nh_time rise = 0;
    for (int i = 0; i < n; i++) {
        if (edges[i].pin != PIN_GPIO16 || edges[i].at < start)
            continue;
        if (edges[i].high) {
            if (rise)
                CHECK_NEAR((double)(edges[i].at - rise) / NH_NS, 1250, 7);
            rise = edges[i].at;
            continue;
        }
        bool one = ram[bits / 8] >> (7 - bits % 8) & 1;
        CHECK_NEAR((double)(edges[i].at - rise) / NH_NS, one ? 750 : 375, 7);
        bits++;
    }
    CHECK(bits == 8 * BYTES);
}

/* The DMA takes what a machine receives. */
TEST(dma_receives) {
    enum { CH1 = 0x50000040 };
    static const uint16_t code[] = {IN(X, 32), JMP(X_DEC, 0)};
    ready();
    unreset(BIT(2));
    uint32_t *ram = (uint32_t *)(void *)rig_ram();
    LOAD(2, code);
    set(SM(2, 3, SM_SHIFTCTRL), RIGHT | AUTOPUSH);
    does(2, 3, MOV(X, INVERT | NUL));
    set(CH1, RXF(2, 3));
    set(CH1 + 4, 0x20000000);
    set(CH1 + 8, 1000);
    set(CH1 + 0xc, 1 | 2 << 2 | 1 << 6 | 1 << 13 | 23 << 17); /* words, DREQ_PIO2_RX3 */
    run(2, 8);
    CHECK(wait_bits(CH1 + 0xc, BIT(26), 0, 20 * NH_US));
    for (uint32_t i = 0; i < 1000; i++)
        CHECK(ram[i] == ~i);
}

/* Programs by chance, once with somebody who looks after each cycle, once left alone: the same must come of both,
 * so the model may run ahead as it does. */
enum { RANDOM_PINS = 8, RANDOM_CYCLES = 1500 };
static uint16_t random_code[2][32];
static uint32_t random_regs[2][4][4];

static void random_program(uint32_t *seed) {
    for (int n = 0; n < 2; n++) {
        for (int i = 0; i < 32; i++) {
            uint32_t instr = random_below(seed, 0x10000), op = instr >> 13;
            if ((op == 2 && (instr >> 5 & 7) >> 1 == 2) || (op == 5 && ((instr & 0x18) == 0x18 || (instr & 7) == 4)))
                instr = JMP(X_DEC, 3); /* reserved ones */
            if ((op == 3 && (instr >> 5 & 7) == EXEC) || (op == 5 && (instr >> 5 & 7) == MOV_EXEC))
                instr = JMP(Y_DEC, 6); /* what these would bring may be reserved too */
            if (op == 7 && (instr >> 5 & 7) != 4 && (instr >> 5 & 7) > 2)
                instr = SETS(X, 9);
            if (op == 4)
                instr &= ~0x1fu;
            if (op == 6)
                instr &= ~0x80u;
            random_code[n][i] = (uint16_t)instr;
        }
        for (int i = 0; i < 4; i++) {
            uint32_t *r = random_regs[n][i];
            r[0] = random_below(seed, 2) ? 1 << 16 : (1 + random_below(seed, 5)) << 16 | random_below(seed, 256) << 8;
            r[1] = random_below(seed, 0x10000) << 15 | random_below(seed, 0x8000);
            r[1] &= ~(2u << 5 | BIT(31));
            r[2] = random_below(seed, 0x10000) << 16 | random_below(seed, 32);
            r[3] = random_below(seed, 5) << 29 | random_below(seed, 6) << 26 | random_below(seed, 9) << 20 |
                   random_below(seed, 0x8000) | random_below(seed, 32) << 15;
        }
    }
}

typedef struct {
    uint32_t v[2 * (6 + 4 * 4)];
} seen_state;

static int random_from;
static void random_wire(void *arg) {
    static const int pins[RANDOM_PINS] = {PIN_GPIO0, PIN_GPIO1, PIN_GPIO2, PIN_GPIO3,
                                          PIN_GPIO4, PIN_GPIO5, PIN_GPIO6, PIN_GPIO7};
    uintptr_t what = (uintptr_t)arg;
    bench_wire(b, pins[what >> 1], what & 1 ? NH_HIGH : NH_LOW);
}

static seen_state random_run(uint32_t seed, bool watched, nh_time *edges_at, int *edges_of) {
    rig_start();
    rig_ram(); /* so that not all of it moves with each look */
    rig_fast();
    unreset(BIT(6) | BIT(9) | 7u << R_PIO0);
    nh_time zero = bench_now(b);
    for (uint32_t n = 0; n < 30; n++) {
        set(PADS_GPIO(n), n < RANDOM_PINS ? 0x40 : 0x42);
        set(IO_CTRL(n), n < RANDOM_PINS ? 31 : F_PIO0 + n % 2);
    }
    for (int n = 0; n < 2; n++) {
        LOAD(n, random_code[n]);
        for (int i = 0; i < 4; i++) {
            set(SM(n, i, SM_CLKDIV), random_regs[n][i][0]);
            set(SM(n, i, SM_EXECCTRL), random_regs[n][i][1]);
            set(SM(n, i, SM_SHIFTCTRL), random_regs[n][i][2]);
            set(SM(n, i, SM_PINCTRL), random_regs[n][i][3]);
            set(TXF(n, i), seed * 77 + (uint32_t)i);
            set(TXF(n, i), seed * 78901);
        }
    }
    for (int i = 0; i < 40; i++)
        at(zero + NH_US + CYCLES(random_below(&seed, RANDOM_CYCLES) + 0.5), random_wire,
           (void *)(uintptr_t)random_below(&seed, 2 * RANDOM_PINS));
    run_to(zero + NH_US);
    random_from = bench_edges(b, &(const bench_edge *){0});
    set(PIO(0) + PIO_CTRL, 15 | 15 << 8 | BIT(24) | BIT(26) | 15 << 20);
    if (watched)
        for (int i = 0; i < 2 * RANDOM_CYCLES; i++) {
            get(SM(i % 2, 0, SM_ADDR));
            run_for(CYCLES(0.5));
        }
    run_to(zero + NH_US + CYCLES(RANDOM_CYCLES + 3));
    seen_state s = {0};
    uint32_t *v = s.v;
    for (int n = 0; n < 2; n++) {
        *v++ = get(PIO(n) + PIO_FLEVEL);
        *v++ = get(PIO(n) + PIO_FDEBUG);
        *v++ = get(PIO(n) + PIO_IRQ);
        *v++ = get(PIO(n) + PIO_PADOUT);
        *v++ = get(PIO(n) + PIO_PADOE);
        set(PIO(n) + PIO_CTRL, 0);
        for (int i = 0; i < 4; i++) {
            *v++ = get(SM(n, i, SM_ADDR));
            *v++ = get(RXF(n, i));
            *v++ = get(RXF(n, i));
        }
    }
    const bench_edge *edges;
    int all = bench_edges(b, &edges);
    *edges_of = all - random_from;
    *edges_at = 0;
    for (int i = random_from; i < all; i++)
        *edges_at = *edges_at * 31 + (edges[i].at - zero) * 2 + edges[i].high + (nh_time)edges[i].pin * 7;
    return s;
}

TEST(runs_ahead) {
    uint32_t seed = 1;
    int busy = 0;
    for (uint32_t round = 0; round < 60; round++) {
        random_program(&seed);
        nh_time a, c;
        int na, nc;
        seen_state alone = random_run(round, false, &a, &na);
        rig_end();
        seen_state watched = random_run(round, true, &c, &nc);
        CHECK(!memcmp(&alone, &watched, sizeof alone));
        CHECK(a == c && na == nc);
        busy += na > 20;
        if (round < 59)
            rig_end();
    }
    CHECK(busy > 20);
}

/* A machine that waits in a loop costs nothing, and comes out of it in the right cycle. */
TEST(loops) {
    static const uint16_t code[] = {JMP(IF_PIN, 3), NOP | DELAY(2), JMP(ALWAYS, 0), SETS(PADS, 1), JMP(ALWAYS, 4)};
    ready();
    LOAD(0, code);
    pad(4, 0);
    set(PADS_GPIO(5), 0x40);
    set(SM(0, 0, SM_PINCTRL), P_SETS(1, 4));
    set(SM(0, 0, SM_EXECCTRL), JMP_PIN(5));
    set(SM(0, 0, SM_CLKDIV), 3 << 16 | 77 << 8);
    does(0, 0, SETS(PADDIRS, 1));
    run(0, 1);
    run_for(NH_US);
    int wakes = rig_wakes();
    run_for(NH_MS);
    CHECK(rig_wakes() - wakes < 25); /* those of the regulator */
    bench_wire(b, PIN_GPIO5, NH_HIGH);
    run_for(CYCLES(30));
    CHECK(bench_drives(b, PIN_GPIO4) == NH_HIGH);
    /* So does a core that asks again and again. */
    does(0, 1, SETS(X, 31));
    static const uint16_t slow[] = {JMP(X_DEC, 0) | DELAY(31), PUSH};
    LOAD(1, slow);
    does(1, 0, SETS(X, 31));
    run(1, 1);
    CHECK(wait_bits(PIO(1) + PIO_FSTAT, BIT(8), 0, 2 * 33 * 32 * NH_S / 150000000));
}

TEST(complains) {
    ready();
    does(0, 0, SETS(5, 1));
    expect_fault("machine 0 of PIO0 executes 0xe0a1");
    set(SM(2, 1, SM_SHIFTCTRL), RIGHT | RX_PUT);
    does(2, 1, PUSH);
    expect_fault("machine 1 of PIO2 executes 0x8020");
    get(PIO(1) + 0x188);
    expect_fault("no such register");
}

int main(void) {
    RUN(starts);
    RUN(squarewave);
    RUN(auto_push_pull);
    RUN(exec_example);
    RUN(forced);
    RUN(jumps);
    RUN(shifts);
    RUN(fifos);
    RUN(synchronisers);
    RUN(pads);
    RUN(flags);
    RUN(uart_tx);
    RUN(uart_rx_mini);
    RUN(spi_cpha0);
    RUN(ws2812);
    RUN(dma_receives);
    RUN(loops);
    RUN(runs_ahead);
    RUN(complains);
    return verdict();
}
