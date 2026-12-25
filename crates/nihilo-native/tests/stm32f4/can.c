/* can.c - CAN1 and CAN2. The other nodes are played here: they see the frames as messages and decide what
 * becomes of them. RM chapter 32. */
#include "rig.h"

#include <string.h>

#define CAN1_ 0x40006400u
#define CAN2_ 0x40006800u
enum { MCR = 0, MSR = 4, TSR = 8, RF0R = 0xc, RF1R = 0x10, IER = 0x14, ESR = 0x18, BTR = 0x1c };
enum { FMR = 0x200, FM1R = 0x204, FS1R = 0x20c, FFA1R = 0x214, FA1R = 0x21c };
#define TX(box, word) (0x180 + 16 * (uint32_t)(box) + 4 * (word))
#define RX(fifo, word) (0x1b0 + 16 * (uint32_t)(fifo) + 4 * (word))
#define BANK(i, word) (0x240 + 8 * (uint32_t)(i) + 4 * (word))
enum { INRQ = 1, SLEEP = 2, TXFP = 4, RFLM = 8, NART = 16, AWUM = 32, ABOM = 64 };
enum { INAK = 1, SLAK = 2, ERRI = 4, WKUI = 8, SLAKI = 16, FULL = 8, FOVR = 16, RFOM = 32 };
enum { RQCP = 1, TXOK = 2, TERR = 8, ABRQ = 128 };
#define ALL_FREE (7u << 26)
enum { IRQ_TX = 19, IRQ_RX0 = 20, IRQ_RX1 = 21, IRQ_SCE = 22, IRQ_CAN2_RX0 = 64 };
enum { PORT = NH_CHIP_PORT + 9, PORT2 = PORT + 1 };
#define SILM (1u << 31)
#define LBKM (1u << 30)
/* 42 MHz / 3 / 14 is 1 Mbit/s, read at 86 % */
#define ONE_MEGABIT (2u | 10u << 16 | 1u << 20)
#define BIT_1M (1 * NH_US)

static uint32_t reg(uint32_t offset) {
    return get(CAN1_ + offset);
}
static void put(uint32_t offset, uint32_t value) {
    set(CAN1_ + offset, value);
}

/* Pins, clocks, rate; in the initialization mode, and every identifier goes to the FIFO 0 */
static void prepare(uint32_t mcr, uint32_t btr) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 3);
    set_bits(RCC_APB1ENR, BIT(25) | BIT(26));
    bench_wire(b, PIN_PA11, NH_HIGH);
    bench_wire(b, PIN_PB5, NH_HIGH);
    pin_function(A, 11, 9);
    pin_function(A, 12, 9);
    pin_function(B, 5, 9);
    pin_function(B, 6, 9);
    CHECK(reg(MCR) == (BIT(16) | SLEEP) && (reg(MSR) & 0xff) == SLAK);
    put(MCR, INRQ | mcr);
    CHECK((reg(MSR) & 3) == INAK);
    put(BTR, ONE_MEGABIT | btr);
    put(FS1R, 1);
    put(BANK(0, 0), 0);
    put(BANK(0, 1), 0);
    put(FA1R, 1);
    put(FMR, reg(FMR) & ~1u);
}
static void join(void) {
    put(MCR, reg(MCR) & ~(uint32_t)INRQ);
    run_for(12 * BIT_1M);
    CHECK(!(reg(MSR) & 3));
}
static void open(uint32_t mcr) {
    prepare(mcr, 0);
    join();
}

#define STANDARD(id) ((uint32_t)(id) << 21)
#define EXTENDED(id) ((uint32_t)(id) << 3 | 4)
static void ask(int box, uint32_t first, const char *data) {
    uint32_t words[2] = {0};
    memcpy(words, data, strlen(data));
    put(TX(box, 1), (uint32_t)strlen(data));
    put(TX(box, 2), words[0]);
    put(TX(box, 3), words[1]);
    put(TX(box, 0), first | 1);
}
static void tell_to(int port, uint32_t id, uint8_t flags, const char *data) {
    nh_msg m = {.id = id, .bit_ps = 1000000, .flags = flags, .length = (uint8_t)strlen(data)};
    memcpy(m.data, data, m.length);
    bench_tell(b, port, &m);
}
static void tell(uint32_t id, uint8_t flags, const char *data) {
    tell_to(PORT, id, flags, data);
}
enum { NOTHING = -1 };
static int sends(void) {
    const nh_msg *m = bench_sending(b, PORT);
    return m ? (int)m->id : NOTHING;
}

/* RM 32.4 and figure 336: nothing before eleven recessive bits, and never on a bus that is held low */
TEST(modes) {
    prepare(0, 0);
    CHECK(bench_drives(b, PIN_PA12) == NH_HIGH && !bench_listens(b, PORT));
    put(MCR, 0);
    ask(0, STANDARD(0x123), "abc");
    run_for(109 * BIT_1M / 10);
    CHECK((reg(MSR) & 3) == INAK && sends() == NOTHING);
    run_for(2 * BIT_1M / 10);
    CHECK((reg(MSR) & 0x103) == 0x100 && sends() == 0x123);
    const nh_msg *m = bench_sending(b, PORT);
    CHECK(m->bit_ps == 1000000 && m->length == 3 && !memcmp(m->data, "abc", 3) && !m->flags);
    CHECK(bench_listens(b, PORT)->bit_ps == 1000000);
    /* The frame goes to its end before the mode changes. */
    put(MCR, INRQ);
    CHECK((reg(MSR) & 3) == 0);
    bench_over(b, PORT, true);
    CHECK((reg(MSR) & 3) == INAK && !bench_listens(b, PORT));
    put(MCR, 0);
    run_for(5 * BIT_1M);
    put(MCR, INRQ); /* changes its mind */
    run_for(20 * BIT_1M);
    CHECK((reg(MSR) & 3) == INAK);

    put(MCR, 0);
    bench_wire(b, PIN_PA11, NH_LOW);
    run_for(NH_MS);
    CHECK((reg(MSR) & 0xc03) == INAK);
    bench_wire(b, PIN_PA11, NH_HIGH);
    run_for(12 * BIT_1M);
    CHECK((reg(MSR) & 0xc03) == 0xc00);

    /* Sleep, which somebody's frame ends: that frame is lost. */
    put(IER, 3u << 16);
    enable(IRQ_SCE);
    put(MCR, SLEEP | AWUM);
    CHECK((reg(MSR) & 0xff) == (SLAK | SLAKI) && entered() == IRQ_SCE);
    put(MSR, SLAKI);
    leave();
    CHECK(entered() == NO_HANDLER && bench_listens(b, PORT)->flags == NH_SILENT);
    tell(5, 0, "x");
    CHECK((reg(MSR) & 0xff) == (SLAK | WKUI) && entered() == IRQ_SCE && !(reg(MCR) & SLEEP));
    put(MSR, WKUI);
    leave();
    run_for(12 * BIT_1M);
    CHECK((reg(MSR) & 0xff) == 0 && !(reg(RF0R) & 3));
    tell(5, 0, "x");
    CHECK((reg(RF0R) & 3) == 1);
    /* RESET in MCR */
    put(MCR, BIT(15));
    CHECK(reg(MCR) == (BIT(16) | SLEEP) && (reg(MSR) & 3) == SLAK && !reg(RF0R) && reg(BTR) == ONE_MEGABIT);
}

/* RM 32.7.1: by identifier as on the bus, or in the order of the requests */
TEST(sending) {
    open(0);
    CHECK(reg(TSR) == ALL_FREE);
    ask(0, STANDARD(0x300), "");
    CHECK(reg(TSR) == (6u << 26 | 1u << 24) && sends() == 0x300);
    ask(1, EXTENDED(0x200 << 18), "");
    CHECK(reg(TSR) == (4u << 26 | 2u << 24 | 1u << 29)); /* LOW0 */
    ask(2, STANDARD(0x200) | 2, "");
    CHECK(reg(TSR) == (0u << 24 | 1u << 29));
    put(TX(1, 0), 0);
    expect_fault("mailbox 1 of CAN1 is written while it waits");
    bench_over(b, PORT, true); /* one that is on its way is not overtaken */
    CHECK(reg(TSR) == (1u << 26 | 1u << 30 | RQCP | TXOK));
    CHECK(sends() == 0x200 && bench_sending(b, PORT)->flags == NH_REMOTE);
    ask(0, STANDARD(0x200), "12345678");
    CHECK(!(reg(TSR) & 15)); /* a new request clears what was */
    bench_over(b, PORT, true);
    CHECK(sends() == 0x200 && !bench_sending(b, PORT)->flags && bench_sending(b, PORT)->length == 8);
    bench_over(b, PORT, true);
    CHECK(sends() == 0x200 << 18 && bench_sending(b, PORT)->flags == NH_EXTENDED);
    bench_over(b, PORT, true);
    CHECK(sends() == NOTHING && reg(TSR) == (ALL_FREE | 0x30303));
    put(TSR, RQCP << 8);
    CHECK(reg(TSR) == (ALL_FREE | 0x30003));

    open(TXFP);
    ask(2, STANDARD(30), "");
    ask(0, STANDARD(20), "");
    ask(1, STANDARD(10), "");
    CHECK(reg(TSR) == (1u << 30 | 1u << 24));
    for (int id = 30; id; id -= 10) {
        CHECK(sends() == id);
        bench_over(b, PORT, true);
    }
}

/* "Abort" and "Nonautomatic retransmission mode" */
TEST(giving_up) {
    open(0);
    for (int i = 0; i < 3; i++)
        ask(i, STANDARD(i + 1), "");
    put(TSR, ABRQ << 8);
    CHECK((reg(TSR) & 0xffffff) == RQCP << 8);
    put(TSR, ABRQ); /* it has begun */
    CHECK((reg(TSR) & 0xff) == ABRQ);
    bench_over(b, PORT, false);
    CHECK((reg(TSR) & 0xff) == (RQCP | TERR) && sends() == 3);
    put(TSR, ABRQ << 16);
    bench_over(b, PORT, true);
    CHECK((reg(TSR) >> 16 & 0xff) == (RQCP | TXOK) && sends() == NOTHING);
    ask(0, STANDARD(9), "");
    bench_over(b, PORT, false);
    CHECK((reg(TSR) & 0xff) == TERR && sends() == 9); /* once more */
    open(NART);
    ask(0, STANDARD(9), "");
    bench_over(b, PORT, false);
    CHECK((reg(TSR) & 0xff) == (RQCP | TERR) && sends() == NOTHING);
}

/* RM 32.7.4, figures 342 and 343. The numbers of the filters are those of figure 343, whose banks 0 to 13
 * are set up here with as many filters each; which of them match is worked out by hand. */
TEST(filters) {
    prepare(0, 0);
    set_bits(CAN1_ + FMR, 1);
    enum { LIST = 1, WIDE = 2, ONE = 4, OFF = 8 };
    static const uint8_t banks[14] = {
        LIST | WIDE, WIDE,      ONE, LIST, ONE | LIST | WIDE, OFF,
        LIST | WIDE, ONE | OFF, ONE, 0,    ONE | OFF | LIST,  ONE | LIST | WIDE,
        ONE | WIDE,  WIDE,
    };
    uint32_t fm = 0, fs = 0, ffa = 0, fa = 0;
    for (int i = 0; i < 14; i++) {
        fm |= (banks[i] & LIST ? 1u : 0) << i;
        fs |= (banks[i] & WIDE ? 1u : 0) << i;
        ffa |= (banks[i] & ONE ? 1u : 0) << i;
        fa |= (banks[i] & OFF ? 0 : 1u) << i;
        put(BANK(i, 0), ~0u);
        put(BANK(i, 1), ~0u);
    }
    put(FM1R, fm);
    put(FS1R, fs);
    put(FFA1R, ffa);
    put(FA1R, fa);
#define HALF(id, more) ((uint32_t)(id) << 5 | (more))
    put(BANK(0, 0), STANDARD(0x100));
    put(BANK(0, 1), EXTENDED(0x1234567));
    put(BANK(1, 0), EXTENDED(0x1234000));
    put(BANK(1, 1), 0x1ffff000u << 3 | 4);
    put(BANK(2, 0), 0xffe0u << 16 | HALF(0x222, 0)); /* a mask over the identifier only */
    put(BANK(3, 1), HALF(0x300, 16) << 16 | HALF(0x301, 0));
    put(BANK(5, 0), 0); /* off, or it would take everything */
    put(BANK(5, 1), 0);
    put(BANK(9, 1), 0xff00u << 16 | HALF(0x400, 0));
    put(BANK(12, 0), STANDARD(0x222));
    put(BANK(12, 1), 0xffe00000u);
    put(BANK(8, 0), 0xffe0u << 16 | HALF(0x410, 0));
    put(FMR, 14u << 8);
    CHECK(reg(FMR) == (0x2a1c0000 | 14u << 8));
    put(BANK(0, 0), 0);
    expect_fault("while it is active");
    put(FM1R, 0);
    expect_fault("while it is active");
    join();
    static const struct {
        uint32_t id;
        uint8_t flags;
        int fifo, index;
    } rows[] = {
        {0x100, 0, 0, 0},
        {0x100, NH_REMOTE, -1, 0},
        {0x1234567, NH_EXTENDED, 0, 1}, /* the list wins over the mask of bank 1 */
        {0x1234568, NH_EXTENDED, 0, 2},
        {0x222, 0, 1, 14}, /* 32 bits win over 16 */
        {0x300, NH_REMOTE, 0, 6},
        {0x300, 0, -1, 0},
        {0x301, 0, 0, 5},
        {0x407, 0, 0, 12},
        {0x410, 0, 1, 6}, /* the lower bank wins */
        {0x101, 0, -1, 0},
    };
    for (uint32_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        tell(rows[i].id, rows[i].flags, rows[i].flags & NH_REMOTE ? "" : "hello");
        CHECK((reg(RF0R) & 3) == (rows[i].fifo == 0) && (reg(RF1R) & 3) == (rows[i].fifo == 1));
        if (rows[i].fifo < 0)
            continue;
        bool remote = rows[i].flags & NH_REMOTE;
        CHECK(reg(RX(rows[i].fifo, 0)) ==
              ((rows[i].flags & NH_EXTENDED ? EXTENDED(rows[i].id) : STANDARD(rows[i].id)) | (remote ? 2 : 0)));
        CHECK(reg(RX(rows[i].fifo, 1)) == ((uint32_t)rows[i].index << 8 | (remote ? 0 : 5)));
        CHECK(remote || (reg(RX(rows[i].fifo, 2)) == 0x6c6c6568 && (reg(RX(rows[i].fifo, 3)) & 0xff) == 'o'));
        put(rows[i].fifo ? RF1R : RF0R, RFOM);
    }
    set_bits(CAN1_ + FMR, 1);
    tell(0x100, 0, "");
    CHECK(!(reg(RF0R) & 3)); /* RM 32.4.1: FINIT = 1 stops receiving */
}

/* RM 32.7.3 */
TEST(receive_fifos) {
    for (int locked = 0; locked < 2; locked++) {
        open(locked ? RFLM : 0);
        enable(IRQ_RX0);
        put(IER, locked ? 4 : 8); /* full, overrun */
        for (uint32_t i = 1; i <= 3; i++) {
            CHECK(entered() == NO_HANDLER);
            tell(i, 0, "");
            CHECK(reg(RF0R) == (i | (i == 3 ? FULL : 0)));
        }
        CHECK(entered() == (locked ? IRQ_RX0 : NO_HANDLER));
        tell(4, 0, "");
        CHECK(reg(RF0R) == (3 | FULL | FOVR) && entered() == IRQ_RX0);
        put(RF0R, FULL | FOVR);
        leave();
        CHECK(entered() == NO_HANDLER);
        for (uint32_t i = 1; i <= 3; i++) {
            CHECK(reg(RX(0, 0)) == STANDARD(i < 3 || locked ? i : 4));
            put(RF0R, RFOM);
            CHECK(reg(RF0R) == 3 - i);
        }
        put(RF0R, RFOM);
        CHECK(reg(RF0R) == 0);
    }
    put(RX(0, 0), 0);
    expect_fault("has received is written");
}

/* ISO 11898-1, 12.1.4, and RM 32.7.6 */
TEST(errors) {
    open(0);
    ask(0, STANDARD(1), "");
    /* Alone on the bus: it tries again and again, becomes passive and never goes off. */
    for (uint32_t i = 1; i <= 40; i++) {
        CHECK(sends() == 1);
        bench_over(b, PORT, false);
        CHECK(reg(ESR) == ((i < 16 ? 8 * i : 128) << 16 | 3 << 4 | (i < 12 ? 0 : i < 16 ? 1 : 3)));
        CHECK(bench_listens(b, PORT)->flags == (i < 16 ? 0 : NH_PASSIVE));
    }
    bench_over(b, PORT, true);
    CHECK(reg(ESR) == (127 << 16 | 1) && !bench_listens(b, PORT)->flags);
    /* Somebody destroys what it sends: off after 32 times from zero. */
    for (int automatic = 0; automatic < 2; automatic++) {
        open(automatic ? ABOM : 0);
        enable(IRQ_SCE);
        put(IER, 1 << 15 | 1 << 10);
        ask(0, STANDARD(1), "");
        for (uint32_t i = 0; i < 32; i++) {
            CHECK(entered() == NO_HANDLER && !(reg(ESR) & 4));
            bench_spoil(b, PORT);
            CHECK((reg(ESR) >> 4 & 7) == 4);
        }
        CHECK(entered() == IRQ_SCE && (reg(ESR) & 0xff0007) == 7 && (reg(MSR) & ERRI));
        CHECK(sends() == NOTHING && !bench_listens(b, PORT));
        put(MSR, ERRI);
        leave();
        CHECK(entered() == NO_HANDLER);
        if (!automatic) { /* only once INRQ was set and cleared */
            run_for(10 * NH_MS);
            CHECK(reg(ESR) & 4);
            put(MCR, INRQ);
            CHECK(reg(MSR) & INAK);
            put(MCR, 0);
            run_for(12 * BIT_1M);
            CHECK(!(reg(MSR) & INAK) && (reg(ESR) & 4));
            run_for(1395 * BIT_1M);
        } else {
            run_for(1407 * BIT_1M);
        }
        CHECK(reg(ESR) & 4);
        run_for(2 * BIT_1M); /* 128 times 11 bits */
        CHECK((reg(ESR) & ~0x70u) == 0 && sends() == 1);
    }
    /* While receiving */
    open(0);
    put(IER, 1 << 15 | 1 << 11);
    for (uint32_t i = 1; i <= 130; i++)
        tell(1, NH_BAD, "");
    CHECK(reg(ESR) == (128u << 24 | 1 << 4 | 3) && (reg(MSR) & ERRI));
    tell(1, 0, "");
    CHECK(reg(ESR) == (120u << 24 | 1));
    put(ESR, 7 << 4);
    CHECK((reg(ESR) >> 4 & 7) == 7);
}

TEST(interrupts) {
    open(0);
    enable(IRQ_TX);
    enable(IRQ_RX0);
    enable(IRQ_RX1);
    put(IER, 1 | 2);
    ask(1, STANDARD(1), "");
    CHECK(entered() == NO_HANDLER);
    bench_over(b, PORT, true);
    CHECK(entered() == IRQ_TX);
    put(TSR, RQCP << 8);
    leave();
    tell(1, 0, "");
    CHECK(entered() == IRQ_RX0);
    put(RF0R, RFOM);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RM 32.5 */
TEST(test_modes) {
    prepare(0, SILM);
    join();
    CHECK(bench_listens(b, PORT)->flags == NH_SILENT);
    ask(0, STANDARD(1), "");
    CHECK(sends() == NOTHING);
    tell(1, 0, "");
    CHECK((reg(RF0R) & 3) == 1);

    prepare(0, LBKM);
    join();
    CHECK(!bench_listens(b, PORT));
    ask(0, STANDARD(0x155), "loop");
    CHECK(sends() == 0x155);
    bench_over(b, PORT, false); /* nobody acknowledges */
    CHECK((reg(TSR) & 15) == (RQCP | TXOK) && reg(ESR) == 0);
    CHECK((reg(RF0R) & 3) == 1 && reg(RX(0, 0)) == STANDARD(0x155) && reg(RX(0, 2)) == 0x706f6f6c);

    /* Nothing leaves the chip. Without stuffed bits a frame of n bytes has 44 + 8 n bits and three behind it
     * (figure 347). With the identifier 0x555 and the bytes 0x55, which alternate, the only runs are the four
     * dominant bits RTR, IDE, r0 and the first of the length, and what the CRC brings. */
    prepare(0, LBKM | SILM);
    join();
    ask(0, STANDARD(0x555), "\x55\x55\x55\x55\x55\x55\x55\x55");
    CHECK(sends() == NOTHING);
    run_for(110 * BIT_1M);
    CHECK((reg(TSR) & 15) == 0);
    run_for(4 * BIT_1M);
    CHECK((reg(TSR) & 15) == (RQCP | TXOK) && (reg(RF0R) & 3) == 1);
}

/* RM 32.7.4 and CAN2SB: the filters from there on are those of CAN2. */
TEST(second) {
    prepare(0, 0);
    set_bits(CAN1_ + FMR, 1);
    put(FMR, 1 << 8 | 1);
    put(FS1R, 3);
    put(BANK(1, 0), STANDARD(0x22));
    put(BANK(1, 1), ~0u);
    put(FA1R, 3);
    clear_bits(CAN1_ + FMR, 1);
    join();
    set(CAN2_ + MCR, INRQ);
    set(CAN2_ + BTR, ONE_MEGABIT);
    set(CAN2_ + MCR, 0);
    run_for(12 * BIT_1M);
    enable(IRQ_CAN2_RX0);
    set(CAN2_ + IER, 2);
    tell_to(PORT2, 0x23, 0, "");
    CHECK(entered() == NO_HANDLER);
    tell_to(PORT2, 0x22, 0, "");
    CHECK(entered() == IRQ_CAN2_RX0 && !(reg(RF0R) & 3) && get(CAN2_ + RX(0, 0)) == STANDARD(0x22));
    set(CAN2_ + RF0R, RFOM);
    leave();
    tell(0x23, 0, "");
    CHECK((reg(RF0R) & 3) == 1);
    get(CAN2_ + FMR);
    expect_fault("CAN2 has no such register");
}

TEST(misuse) {
    open(0);
    put(BTR, ONE_MEGABIT);
    expect_fault("outside the initialization mode");
    set16(CAN1_ + MCR, 1);
    expect_fault("in parts");
    put(MCR, BIT(7));
    expect_fault("time triggered");
    put(MCR, INRQ);
    put(BTR, 1u | 10u << 16 | 1u << 20);
    put(MCR, 0);
    run_for(NH_MS); /* so far nobody has sent anything */
    CHECK(!(reg(MSR) & (INAK | SLAK)));
    put(TX(0, 0), 5u << 21 | 1);
    expect_fault("1.50 Mbit/s, but 1 Mbit/s");
}

int main(void) {
    RUN(modes);
    RUN(sending);
    RUN(giving_up);
    RUN(filters);
    RUN(receive_fifos);
    RUN(errors);
    RUN(interrupts);
    RUN(test_modes);
    RUN(second);
    RUN(misuse);
    return verdict();
}
