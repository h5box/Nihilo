/* can.c - CAN1, RM chapter 22. The other nodes are played here: they see the frames as messages and decide what becomes
 * of them. */
#include "rig.h"

#include <string.h>

enum { ACTIME = 0x04, FDTIME = 0x08, LBTCFG = 0x10, STS = 0x14, TSTAT = 0x1c, CTRLSTAT = 0x28, ERRS = 0x2c };
enum { TTCFG = 0x34, ACFCTRL = 0x44, FCID = 0x48, FCFMT = 0x4c, FMID = 0x58, FMFMT = 0x5c, RBUF = 0x70, TBUF = 0xcc };
enum { LLCFORMAT = 0x124, LLCSIZE = 0x128, INTEN = 0x140 };
/* CTRLSTAT */
enum { BUSOFF = 1, LBMI = BIT(5), LBME = BIT(6), RESET = BIT(7), TSA = BIT(8), TSALL = BIT(9), TSONE = BIT(10) };
enum { TPA = BIT(11), TPE = BIT(12), STBY = BIT(13), LOM = BIT(14), TBSEL = BIT(15), TSMODE = BIT(21) };
enum { TSNEXT = BIT(22), RREL = BIT(28), ROV = BIT(29), ROM_ = BIT(30) };
#define SACK (1u << 31)
/* STS */
enum { AIF = 1, EIF = 2, TSIF = 4, TPIF = 8, RAFIF = 16, RFIF = 32, ROIF = 64, RIF = 128, BEIF = 256, EPIF = 1024 };
/* the second word of a frame */
enum { IDE = BIT(16), FDF = BIT(17), BRS = BIT(18), RMF = BIT(20), LBF = BIT(28) };
enum { IRQ_TX = 19, IRQ_RX = 20, IRQ_ERR = 22, PORT = NH_CHIP_PORT + 4 };
/* What Artery's example communication_mode sets for 1 Mbit/s at 180 MHz: 135 and 45 quanta */
#define ONE_MEGABIT (133u | 44u << 16 | 44u << 24)
#define BIT_1M (1 * NH_US)

static uint32_t reg(uint32_t offset) {
    return get(CAN1 + offset);
}
static void put(uint32_t offset, uint32_t value) {
    set(CAN1 + offset, value);
}
/* As a program does with a bit field: what it does not mean to change it writes back. */
static void add(uint32_t bits) {
    put(CTRLSTAT, reg(CTRLSTAT) | bits);
}

/* Pins, clocks, rate, and still in reset */
static void prepare(void) {
    rig_start();
    rig_fast();
    set_bits(CRM_APB1EN, BIT(25));
    set(CRM_PICLKS, 2 << 24);
    bench_wire(b, PIN_PB8, NH_HIGH);
    pin_function(B, 8, 9);
    pin_function(B, 9, 9);
    CHECK(reg(CTRLSTAT) == 0x00900080);
    put(ACTIME, ONE_MEGABIT);
}
static void join(void) {
    put(CTRLSTAT, reg(CTRLSTAT) & ~(uint32_t)RESET);
    run_for(12 * BIT_1M);
}
static void start(void) {
    prepare();
    join();
}

#define STANDARD(id) ((uint32_t)(id) << 18)
static void fill(uint32_t id, uint32_t format, uint32_t handle, const char *data) {
    uint32_t words[2] = {0};
    memcpy(words, data, strlen(data));
    put(TBUF, id);
    put(TBUF + 4, format | (uint32_t)strlen(data));
    put(TBUF + 8, handle << 24);
    put(TBUF + 16, words[0]);
    put(TBUF + 20, words[1]);
}
/* Into the next of the three that wait */
static void queue(uint32_t id, uint32_t handle) {
    add(TBSEL);
    fill(STANDARD(id), 0, handle, "");
    add(TSNEXT);
}
static void tell(uint32_t id, uint8_t flags, const char *data) {
    nh_msg m = {.id = id, .bit_ps = 1000000, .flags = flags, .length = (uint8_t)strlen(data)};
    memcpy(m.data, data, m.length);
    bench_tell(b, PORT, &m);
}
enum { NOTHING = -1 };
static int sends(void) {
    const nh_msg *m = bench_sending(b, PORT);
    return m ? (int)m->id : NOTHING;
}

/* RM 22.3.4: nothing before eleven recessive bits; the primary buffer first, then the others in their order */
TEST(sending) {
    prepare();
    CHECK(bench_drives(b, PIN_PB9) == NH_HIGH && !bench_listens(b, PORT));
    put(CTRLSTAT, reg(CTRLSTAT) & ~(uint32_t)RESET);
    fill(STANDARD(0x123), 0, 7, "abc");
    add(TPE);
    run_for(109 * BIT_1M / 10);
    CHECK(sends() == NOTHING);
    run_for(2 * BIT_1M / 10);
    CHECK(sends() == 0x123 && reg(TSTAT) == (1 << 8 | 7));
    const nh_msg *m = bench_sending(b, PORT);
    CHECK(m->bit_ps == 1000000 && m->length == 3 && !memcmp(m->data, "abc", 3) && !m->flags && !m->fast_ps);
    CHECK(bench_listens(b, PORT)->bit_ps == 1000000);
    put(TBUF, 0);
    expect_fault("CAN_TBUF is written while the primary buffer waits");
    CHECK(reg(CTRLSTAT) & TPE && !reg(STS));
    bench_over(b, PORT, true);
    CHECK(!(reg(CTRLSTAT) & TPE) && reg(STS) == TPIF && reg(TSTAT) == (3 << 24 | 7 << 16 | 7));
    put(STS, TPIF);
    CHECK(!reg(STS));

    queue(0x30, 1);
    CHECK((reg(CTRLSTAT) >> 16 & 7) == 1);
    queue(0x20, 2);
    queue(0x10, 3);
    CHECK((reg(CTRLSTAT) >> 16 & 7) == 7 && reg(CTRLSTAT) & TSNEXT);
    put(TBUF, 0);
    expect_fault("CAN_TBUF is written while none of the secondary buffers is free");
    add(TSALL);
    CHECK(sends() == 0x30);
    put(CTRLSTAT, reg(CTRLSTAT) & ~(uint32_t)TBSEL);
    fill(5, IDE | RMF, 4, "xy");
    add(TPE);
    bench_over(b, PORT, true);
    CHECK(sends() == 5 && bench_sending(b, PORT)->flags == (NH_EXTENDED | NH_REMOTE) && !reg(STS));
    CHECK(!(reg(CTRLSTAT) & TSNEXT) && (reg(CTRLSTAT) >> 16 & 7) == 2);
    bench_over(b, PORT, true);
    CHECK(sends() == 0x20 && reg(STS) == TPIF);
    bench_over(b, PORT, true);
    CHECK(sends() == 0x10 && reg(CTRLSTAT) & TSALL);
    bench_over(b, PORT, true);
    CHECK(sends() == NOTHING && reg(STS) == (TPIF | TSIF) && !(reg(CTRLSTAT) & (TSALL | 7 << 16)));

    /* TSMODE: the lowest identifier first. TSONE: one of them */
    add(TSMODE);
    queue(0x30, 1);
    queue(0x10, 2);
    queue(0x20, 3);
    put(STS, ~0u);
    for (int k = 1; k <= 3; k++) {
        add(TSONE);
        CHECK(sends() == 0x10 * k);
        bench_over(b, PORT, true);
        CHECK(sends() == NOTHING && reg(STS) == TSIF && !(reg(CTRLSTAT) & TSONE));
        put(STS, TSIF);
    }
}

/* RM 22.3.5 and 22.3.11.1 */
TEST(giving_up) {
    start();
    queue(1, 1);
    queue(2, 2);
    put(CTRLSTAT, reg(CTRLSTAT) & ~(uint32_t)TBSEL);
    fill(STANDARD(9), 0, 9, "");
    add(TSALL);
    add(TPE);
    CHECK(sends() == 1);
    add(TPA); /* has not begun */
    CHECK(reg(STS) == AIF && !(reg(CTRLSTAT) & (TPE | TPA)));
    put(STS, AIF);
    add(TSA); /* the first has */
    CHECK(!reg(STS));
    bench_over(b, PORT, true);
    CHECK(reg(STS) == AIF && sends() == NOTHING && !(reg(CTRLSTAT) & (TSALL | TSA | 7 << 16)));

    /* Nobody acknowledges: once more, until RETLIM says no. */
    start();
    fill(STANDARD(9), 0, 9, "");
    add(TPE);
    for (int i = 0; i < 9; i++)
        bench_over(b, PORT, false);
    CHECK(sends() == 9 && reg(ERRS) >> 24 == 72 && (reg(ERRS) >> 13 & 7) == 4 && reg(STS) == BEIF);
    add(TPA);
    bench_over(b, PORT, false);
    CHECK(sends() == NOTHING && reg(STS) == (BEIF | AIF) && reg(TSTAT) >> 24 == 4);
    put(LBTCFG, (reg(LBTCFG) & ~(7u << 28)) | 2u << 28);
    put(STS, ~0u);
    add(TPE);
    bench_over(b, PORT, false);
    bench_over(b, PORT, false);
    CHECK(sends() == 9 && (reg(TSTAT) >> 8 & 7) == 1); /* already again */
    bench_over(b, PORT, false);
    CHECK(sends() == NOTHING && reg(STS) & TPIF && reg(TSTAT) >> 24 == 5);
}

/* RM 22.3.2 and 22.3.3 */
TEST(receiving) {
    for (int keeps = 0; keeps < 2; keeps++) {
        start();
        enable(IRQ_RX);
        put(INTEN, RAFIF | RFIF);
        put(ERRS, 3 << 4 | 11);
        if (keeps)
            add(ROM_);
        for (uint32_t i = 1; i <= 6; i++) {
            tell(i, 0, "hello");
            CHECK((reg(CTRLSTAT) >> 24 & 3) == (i < 3 ? 1u : i < 6 ? 2u : 3u));
            CHECK(reg(STS) == (RIF | (i >= 3 ? RAFIF : 0) | (i == 6 ? RFIF : 0)));
            CHECK(entered() == (i >= 3 ? IRQ_RX : NO_HANDLER));
        }
        put(STS, ~0u);
        leave();
        CHECK(entered() == NO_HANDLER);
        tell(7, 0, "hello");
        CHECK(reg(CTRLSTAT) & ROV && reg(STS) & ROIF);
        for (uint32_t i = 1; i <= 6; i++) {
            CHECK(reg(RBUF) == STANDARD(keeps ? i : i + 1) && reg(RBUF + 4) == 5);
            CHECK(reg(RBUF + 16) == 0x6c6c6568 && (reg(RBUF + 20) & 0xff) == 'o');
            add(RREL);
            CHECK(!(reg(CTRLSTAT) & ROV));
        }
        CHECK(!(reg(CTRLSTAT) >> 24 & 3));
    }
    tell(0x1234567, NH_EXTENDED | NH_REMOTE, "");
    CHECK(reg(RBUF) == 0x1234567 && reg(RBUF + 4) == (IDE | RMF));
    add(RREL);

    /* Two filters as Artery's library writes them: one identifier, and extended ones that begin alike */
    prepare();
    put(FCID, STANDARD(0x100));
    put(FMID, ~STANDARD(0x7ff));
    put(FMFMT, ~(uint32_t)IDE);
    put(ACFCTRL, reg(ACFCTRL) | 5);
    put(FCID, 0x1234000);
    put(FMID, ~0x1ffff000u);
    put(FCFMT, IDE);
    put(FMFMT, ~(uint32_t)IDE);
    put(0x60, ~0u);
    put(ACFCTRL, (1u | 1 << 5) << 16);
    join();
    static const struct {
        uint32_t id;
        uint8_t flags, passes;
    } rows[] = {{0x100, 0, 1},
                {0x101, 0, 0},
                {0x100, NH_EXTENDED, 0},
                {0x1234567, NH_EXTENDED, 1},
                {0x1235567, NH_EXTENDED, 0}};
    for (uint32_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        tell(rows[i].id, rows[i].flags, "");
        CHECK(!!(reg(CTRLSTAT) >> 24 & 3) == rows[i].passes);
        add(RREL);
    }
    put(FCID, 1);
    expect_fault("filters of CAN1 can only be written while RESET = 1");
    put(ACTIME, 0);
    expect_fault("bit times and filters of CAN1 can only be written while RESET = 1");
}

/* ISO 11898-1, 12.1.4, and RM 22.3.7 to 22.3.9 */
TEST(errors) {
    start();
    fill(STANDARD(1), 0, 0, "");
    add(TPE);
    /* Alone on the bus: it tries again and again, becomes passive and never goes off. */
    for (uint32_t i = 1; i <= 40; i++) {
        bench_over(b, PORT, false);
        CHECK(reg(ERRS) >> 24 == (i < 16 ? 8 * i : 128));
        CHECK(reg(STS) >> 30 == (i < 12 ? 0 : i < 16 ? 2 : 3));
        CHECK((reg(STS) & (EIF | EPIF)) == (i < 12 ? 0 : i < 16 ? EIF : EIF | EPIF));
        CHECK(bench_listens(b, PORT)->flags == (i < 16 ? 0 : NH_PASSIVE));
    }
    bench_over(b, PORT, true);
    CHECK(reg(ERRS) >> 24 == 127 && !bench_listens(b, PORT)->flags);
    /* Somebody destroys what it sends: off after 32 times from zero, for 128 x 11 bits. */
    for (int hurried = 0; hurried < 2; hurried++) {
        start();
        enable(IRQ_ERR);
        fill(STANDARD(1), 0, 0, "");
        add(TPE);
        for (int i = 0; i < 31; i++)
            bench_spoil(b, PORT);
        put(STS, ~0u);
        put(INTEN, EIF);
        CHECK(entered() == NO_HANDLER && !(reg(CTRLSTAT) & BUSOFF));
        bench_spoil(b, PORT);
        CHECK(entered() == IRQ_ERR && reg(CTRLSTAT) & BUSOFF && sends() == NOTHING);
        CHECK(strstr(bench_log(b), "has left the bus"));
        put(STS, ~0u);
        leave();
        if (hurried) { /* a program that writes back what it has read brings it back at once */
            add(TSMODE);
            CHECK(!(reg(CTRLSTAT) & BUSOFF) && reg(ERRS) >> 24 == 0);
            run_for(12 * BIT_1M);
        } else {
            run_for(1400 * BIT_1M);
            CHECK(reg(CTRLSTAT) & BUSOFF);
            run_for(9 * BIT_1M);
        }
        CHECK(!(reg(CTRLSTAT) & BUSOFF) && !(reg(STS) >> 30) && sends() == 1); /* what waited goes on */
    }
    start();
    tell(1, NH_BAD, "");
    CHECK((reg(ERRS) >> 16 & 0xff) == 1 && reg(STS) == BEIF);
    tell(1, 0, "");
    CHECK((reg(ERRS) >> 16 & 0xff) == 0);
}

/* RM 22.3.11.2 to 22.3.11.5 */
TEST(modes) {
    start();
    add(LOM);
    CHECK(bench_listens(b, PORT)->flags == NH_SILENT);
    tell(1, NH_BAD, "");
    CHECK(!(reg(ERRS) >> 16) && reg(STS) == BEIF);
    fill(STANDARD(1), 0, 0, "");
    add(TPE);
    CHECK(strstr(bench_log(b), "CAN1 is asked to send while"));
    CHECK(sends() == NOTHING && !(reg(CTRLSTAT) & TPE));

    /* Inside the chip: 47 bits and eight for each byte, and no more than every fifth is stuffed */
    start();
    add(LBMI);
    CHECK(!bench_listens(b, PORT));
    fill(STANDARD(0x400), 0, 0, "01234567");
    add(TPE);
    run_for(110 * BIT_1M);
    CHECK(sends() == NOTHING && reg(CTRLSTAT) & TPE);
    run_for(24 * BIT_1M);
    CHECK(!(reg(CTRLSTAT) & TPE) && reg(STS) == (TPIF | RIF | RAFIF));
    CHECK(reg(RBUF) == STANDARD(0x400) && reg(RBUF + 4) == (LBF | 8) && reg(RBUF + 16) == 0x33323130);

    /* Over the wire: with SACK nobody else is needed. */
    for (int sack = 0; sack < 2; sack++) {
        start();
        add(LBME | (sack ? SACK : 0));
        fill(STANDARD(0x400), 0, 0, "");
        add(TPE);
        CHECK(sends() == 0x400);
        bench_over(b, PORT, false);
        CHECK(!!(reg(STS) & TPIF) == sack && (reg(CTRLSTAT) >> 24 & 3) == (sack ? 2u : 0u));
    }
    add(LBMI | TPE);
    expect_fault("is changed while a frame is sent");

    /* The transceiver asleep, until something is on the bus */
    start();
    pin_function(B, 7, 9);
    CHECK(bench_drives(b, PIN_PB7) == NH_LOW);
    add(STBY);
    CHECK(bench_drives(b, PIN_PB7) == NH_HIGH);
    bench_wire(b, PIN_PB8, NH_LOW);
    CHECK(bench_drives(b, PIN_PB7) == NH_LOW && !(reg(CTRLSTAT) & STBY));
}

/* RM table 22-3 and 22.7.33: the frame of its example, and what an AT32M412 cannot do */
TEST(what_it_has) {
    start();
    put(LLCFORMAT, 1);
    CHECK(reg(LLCSIZE) == (20 << 16 | 1));
    put(LLCFORMAT, FDF | 15);
    CHECK(reg(LLCSIZE) == (80 << 16 | 64));
    put(LLCFORMAT, 15);
    CHECK(reg(LLCSIZE) == (24 << 16 | 8));
    CHECK(get8(CAN1 + LLCSIZE + 2) == 24);
    fill(STANDARD(0x123), 0, 5, "abc"); /* can be read, too */
    CHECK(reg(TBUF) == STANDARD(0x123) && reg(TBUF + 4) == 3 && reg(TBUF + 16) == 0x636261);
    add(TBSEL);
    CHECK(reg(TBUF) != STANDARD(0x123));
    put(CTRLSTAT, reg(CTRLSTAT) & ~(uint32_t)TBSEL);
    put(TTCFG, 1 << 24);
    expect_fault("time triggered CAN");
    /* Artery's library reads the data of a frame in parts when clang translates it. */
    CHECK(get8(CAN1 + RBUF) == 0);
    CHECK(strstr(bench_log(b), "is read in parts"));
    set_bits(CRM_APB1RST, BIT(25));
    clear_bits(CRM_APB1RST, BIT(25));
    CHECK(reg(CTRLSTAT) == 0x00900080);
    no_fault();
    start();
    fill(STANDARD(1), FDF, 6, "a");
    add(TPE);
    if (bench_listens(b, PORT)->flags & NH_FD) { /* an AT32M416 */
        CHECK(sends() == 1 && bench_sending(b, PORT)->flags == NH_FD && !bench_sending(b, PORT)->fast_ps);
        return;
    }
    expect_fault("an AT32M412 rejects a frame of CAN FD");
    CHECK(sends() == NOTHING && reg(TSTAT) >> 24 == 6 && reg(STS) == TPIF);
    /* Without a clock at its source it never joins. */
    prepare();
    set(CRM_PICLKS, 0);
    join();
    CHECK(!bench_listens(b, PORT));
}

int main(void) {
    RUN(sending);
    RUN(giving_up);
    RUN(receiving);
    RUN(errors);
    RUN(modes);
    RUN(what_it_has);
    return verdict();
}
