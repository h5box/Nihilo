/* can.c - FDCAN, each of those that the chip has. The other nodes are played here: they see the frames as messages and
 * decide what becomes of them. RM chapter 44. */
#include "rig.h"

#include <string.h>

/* The one that is tried: RM table 3 and 44.3.6, its pins with their alternate function (DS table 13) */
static const struct node {
    uint32_t base, ram;
    int irq, port, tx, rx;
    int gpio, tx_bit, rx_bit;
    uint32_t function;
} nodes[] =
    {
        {0x40006400, 0x4000a400, 21, NH_CHIP_PORT + 16, PIN_PA12, PIN_PA11, A, 12, 11, 9},
#ifdef BIG
        {0x40006800, 0x4000a750, 86, NH_CHIP_PORT + 17, PIN_PB13, PIN_PB12, B, 13, 12, 9},
        {0x40006c00, 0x4000aaa0, 88, NH_CHIP_PORT + 18, PIN_PB4, PIN_PB3, B, 4, 3, 11},
#endif
},
  *node = nodes;
#define CAN_ node->base
#define RAM_ node->ram
#define PORT node->port
#define RXD node->rx
#define TXD node->tx
#define IRQ_IT0 node->irq
#define IRQ_IT1 (node->irq + 1)
enum { DBTP = 0x0c, TEST_ = 0x10, CCCR = 0x18, NBTP = 0x1c, TSCC = 0x20, ECR = 0x40, PSR = 0x44, TDCR = 0x48 };
enum { IR = 0x50, IE = 0x54, ILS = 0x58, ILE = 0x5c, RXGFC = 0x80, XIDAM = 0x84, HPMS = 0x88 };
enum { RXF0S = 0x90, RXF0A = 0x94, RXF1S = 0x98, RXF1A = 0x9c, TXBC = 0xc0, TXFQS = 0xc4, TXBRP = 0xc8 };
enum { TXBAR = 0xcc, TXBCR = 0xd0, TXBTO = 0xd4, TXBCF = 0xd8, TXBTIE = 0xdc, TXBCIE = 0xe0, TXEFS = 0xe4 };
enum { TXEFA = 0xe8, CKDIV = 0x100 };
enum { INIT = 1, CCE = 2, MON = 1 << 5, DAR = 1 << 6, TESTS = 1 << 7, FDOE = 1 << 8, BRSE = 1 << 9 };
enum { TXP = 1 << 14 };
enum { TC = 1 << 7, TCF = 1 << 8, TFE = 1 << 9, EP = 1 << 17, EW = 1 << 18, BO = 1 << 19, PEA = 1 << 21 };
#define XTD (1u << 30)
#define RTR (1u << 29)
#define FDF (1u << 21)
#define BRS (1u << 20)
#define EFC (1u << 23)
/* 170 MHz: 1 Mbit/s and 5 Mbit/s, both read at 80 % */
#define SLOW (32 | 135 << 8 | 32u << 25)
#define FAST (6 | 6 << 4 | 25 << 8)
#define BIT_1M (1 * NH_US)

static uint32_t reg(uint32_t offset) {
    return get(CAN_ + offset);
}
static void put(uint32_t offset, uint32_t value) {
    set(CAN_ + offset, value);
}
static uint32_t ram(uint32_t offset) {
    return get(RAM_ + offset);
}

/* Pins, clock and rates; still INIT = CCE = 1 */
static void prepare(uint32_t cccr) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB1ENR, BIT(25));
    set(RCC_CCIPR, 2u << 24);
    bench_wire(b, RXD, NH_HIGH);
    pin_function(node->gpio, node->tx_bit, node->function);
    pin_function(node->gpio, node->rx_bit, node->function);
    CHECK(reg(CCCR) == INIT);
    put(CCCR, INIT | CCE);
    put(CCCR, INIT | CCE | cccr);
    put(NBTP, SLOW);
    put(DBTP, FAST);
    for (uint32_t at = 0; at < 0x350; at += 4)
        set(RAM_ + at, 0);
}
static void join(void) {
    put(CCCR, reg(CCCR) & ~3u);
    run_for(12 * BIT_1M);
}
static void open(uint32_t cccr) {
    prepare(cccr);
    join();
}

static void fill(uint32_t buffer, uint32_t first, uint32_t second, const char *data) {
    uint32_t at = RAM_ + 0x278 + 72 * buffer, words[16] = {0};
    memcpy(words, data, strlen(data));
    set(at, first);
    set(at + 4, second);
    for (uint32_t i = 0; i < 16; i++)
        set(at + 8 + 4 * i, words[i]);
}
#define STANDARD(id) ((uint32_t)(id) << 18)
#define LENGTH(code) ((uint32_t)(code) << 16)

static nh_msg frame(uint32_t id, uint8_t flags, const char *data) {
    nh_msg m = {.id = id, .bit_ps = 1000000, .flags = flags, .length = (uint8_t)strlen(data)};
    memcpy(m.data, data, m.length);
    return m;
}
static void tell(uint32_t id, uint8_t flags, const char *data) {
    nh_msg m = frame(id, flags, data);
    bench_tell(b, PORT, &m);
}
static uint32_t sends(void) {
    const nh_msg *m = bench_sending(b, PORT);
    return m ? m->id : ~0u;
}
enum { NOTHING = -1 };

/* RM 44.3.4: nothing before eleven recessive bits; rates, identifiers, lengths, table 410 */
TEST(sending) {
    prepare(FDOE | BRSE);
    CHECK(bench_drives(b, TXD) == NH_HIGH);
    CHECK(!bench_listens(b, PORT));
    put(CCCR, FDOE | BRSE);
    CHECK((reg(PSR) >> 3 & 3) == 0);
    fill(0, STANDARD(0x123), LENGTH(3), "abc");
    put(TXBAR, 1);
    run_for(109 * BIT_1M / 10);
    CHECK((int)sends() == NOTHING && !bench_listens(b, PORT));
    run_for(2 * BIT_1M / 10);
    CHECK((reg(PSR) >> 3 & 3) == 3);
    const nh_msg *m = bench_sending(b, PORT), *as = bench_listens(b, PORT);
    CHECK(as && as->bit_ps == 1000000 && as->fast_ps == 200000 && as->flags == NH_FD);
    CHECK(m && m->id == 0x123 && m->flags == 0 && m->length == 3 && !memcmp(m->data, "abc", 3));
    CHECK(m->bit_ps == 1000000 && !m->fast_ps);
    bench_over(b, PORT, true);
    CHECK((reg(PSR) & 0x1f) == 1 << 3); /* idle, and no error */
    CHECK((reg(PSR) & 7) == 7);
    static const struct {
        uint32_t first, second;
        uint8_t flags, length;
        bool fast;
    } rows[] = {
        {XTD | 0x1abcdef0, LENGTH(8), NH_EXTENDED, 8, false},
        {STANDARD(5) | RTR, LENGTH(4), NH_REMOTE, 4, false},
        {STANDARD(5), LENGTH(15), 0, 8, false},
        {STANDARD(5), LENGTH(9) | FDF, NH_FD, 12, false},
        {STANDARD(5), LENGTH(15) | FDF | BRS, NH_FD, 64, true},
        {XTD | 5, LENGTH(13) | FDF | BRS, NH_FD | NH_EXTENDED, 32, true},
        {STANDARD(5), LENGTH(2) | BRS, 0, 2, false},
    };
    for (uint32_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        uint32_t at = reg(TXFQS) >> 16 & 3;
        CHECK(at == (i + 1) % 3);
        fill(at, rows[i].first, rows[i].second, "0123456789abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRS");
        put(TXBAR, BIT(at));
        m = bench_sending(b, PORT);
        CHECK(m && m->flags == rows[i].flags && m->length == rows[i].length);
        CHECK(m->fast_ps == (rows[i].fast ? 200000 : 0));
        CHECK(m->id == (rows[i].first & XTD ? rows[i].first & 0x1fffffff : 5));
        CHECK((m->flags & NH_REMOTE) ||
              m->data[m->length - 1] ==
                  "0123456789abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRS"[m->length - 1]);
        bench_over(b, PORT, true);
        CHECK(reg(TXBTO) & BIT(at));
        CHECK(!reg(TXBRP));
    }
    /* Without FDOE and without BRSE */
    open(BRSE);
    fill(0, STANDARD(5), LENGTH(9) | FDF | BRS, "0123456789ab");
    put(TXBAR, 1);
    m = bench_sending(b, PORT);
    CHECK(m && m->flags == 0 && m->length == 8 && !m->fast_ps);
    CHECK(bench_listens(b, PORT)->flags == 0);
    open(FDOE);
    fill(0, STANDARD(5), LENGTH(9) | FDF | BRS, "0123456789ab");
    put(TXBAR, 1);
    m = bench_sending(b, PORT);
    CHECK(m && m->flags == NH_FD && m->length == 12 && !m->fast_ps);
}

/* RM 44.3.6, "Tx FIFO" */
TEST(send_fifo) {
    open(0);
    CHECK(reg(TXFQS) == 3);
    /* The order is that of the FIFO, not that of the identifiers. */
    fill(0, STANDARD(30), 0, "");
    fill(1, STANDARD(20), 0, "");
    fill(2, STANDARD(10), 0, "");
    put(TXBAR, 3);
    CHECK(reg(TXFQS) == (1 | 0 << 8 | 2 << 16));
    put(TXBAR, 4);
    CHECK(reg(TXFQS) == (0 | 0 << 8 | 0 << 16 | 1 << 21));
    CHECK(reg(TXBRP) == 7 && sends() == 30);
    bench_over(b, PORT, true);
    CHECK(reg(TXFQS) == (1 | 1 << 8 | 0 << 16) && sends() == 20);
    CHECK(reg(TXBTO) == 1 && !(reg(IR) & (TFE | TC)));
    put(TXBTIE, 4);
    fill(0, STANDARD(5), 0, "");
    put(TXBAR, 1);
    CHECK(reg(TXBTO) == 0);
    bench_over(b, PORT, true);
    CHECK(sends() == 10 && !(reg(IR) & TC));
    bench_over(b, PORT, true);
    CHECK(sends() == 5 && (reg(IR) & (TFE | TC)) == TC);
    bench_over(b, PORT, true);
    CHECK((int)sends() == NOTHING && (reg(IR) & (TFE | TC)) == (TFE | TC));
    CHECK(reg(TXFQS) == (3 | 1 << 8 | 1 << 16) && reg(TXBTO) == 7);
    fill(0, STANDARD(5), 0, "");
    put(TXBAR, 1);
    expect_fault("put index 1");
    put(TXBAR, 2);
    set(RAM_ + 0x278 + 72, 0);
    expect_fault("buffer 1 of FDCAN");
}

/* RM 44.3.4, "Transmit pause": after one of its own that went well it leaves the bus alone for two bits more than the
 * three that part all frames; nothing else is held up. */
TEST(transmit_pause) {
    open(TXP);
    CHECK(reg(CCCR) == TXP);
    fill(0, STANDARD(30), 0, "");
    fill(1, STANDARD(20), 0, "");
    fill(2, STANDARD(10), 0, "");
    put(TXBAR, 3);
    CHECK(sends() == 30);
    bench_over(b, PORT, true);
    CHECK((int)sends() == NOTHING && reg(TXBTO) == 1 && reg(TXBRP) == 2);
    CHECK((reg(PSR) >> 3 & 3) == 1); /* idle */
    run_for(49 * BIT_1M / 10);
    CHECK((int)sends() == NOTHING);
    run_for(2 * BIT_1M / 10);
    CHECK(sends() == 20);
    /* Not after one that nobody has acknowledged */
    bench_over(b, PORT, false);
    CHECK(sends() == 20);
    bench_over(b, PORT, true);
    /* What is asked for in the pause waits for its end, and one asked for later does not wait. */
    run_for(2 * BIT_1M);
    put(TXBAR, 4);
    CHECK((int)sends() == NOTHING);
    run_for(31 * BIT_1M / 10);
    CHECK(sends() == 10);
    bench_over(b, PORT, true);
    run_for(20 * BIT_1M);
    fill(0, STANDARD(5), 0, "");
    put(TXBAR, 1);
    CHECK(sends() == 5);
    /* INIT ends the pause too; then it waits for eleven bits like everybody. */
    bench_over(b, PORT, true);
    put(CCCR, TXP | INIT);
    fill(1, STANDARD(6), 0, "");
    put(CCCR, TXP);
    put(TXBAR, 2);
    run_for(10 * BIT_1M);
    CHECK((int)sends() == NOTHING);
    run_for(2 * BIT_1M);
    CHECK(sends() == 6);
    /* The bit is protected like the others, and without it there is no pause. */
    put(CCCR, 0);
    expect_fault("TXP");
    CHECK(reg(CCCR) == TXP);
    open(0);
    fill(0, STANDARD(30), 0, "");
    fill(1, STANDARD(20), 0, "");
    put(TXBAR, 3);
    bench_over(b, PORT, true);
    CHECK(sends() == 20);
}

/* RM 44.3.6, "Tx queue": the lowest identifier first, standard before extended, then the lowest buffer.
 * One that is on its way is not overtaken. */
TEST(send_queue) {
    prepare(0);
    put(TXBC, 1 << 24);
    join();
    CHECK(reg(TXFQS) == 0);
    fill(0, STANDARD(0x300), 0, "");
    put(TXBAR, 1);
    CHECK(reg(TXFQS) == 1 << 16);
    fill(1, XTD | STANDARD(0x200), 0, "");
    fill(2, STANDARD(0x200), 0, "");
    put(TXBAR, 6);
    CHECK(reg(TXFQS) >> 21 == 1);
    CHECK(sends() == 0x300);
    bench_over(b, PORT, true);
    CHECK(sends() == 0x200 && reg(TXFQS) == 0);
    fill(0, STANDARD(0x200), 0, "");
    put(TXBAR, 1);
    bench_over(b, PORT, true);
    CHECK(sends() == 0x200 && !(bench_sending(b, PORT)->flags & NH_EXTENDED));
    bench_over(b, PORT, true);
    CHECK(bench_sending(b, PORT)->flags & NH_EXTENDED);
    bench_over(b, PORT, true);
    CHECK(!reg(TXBRP) && reg(TXBTO) == 7);
}

/* RM 44.3.6, "Transmit cancellation", and 44.3.4, DAR; events of table 415 */
TEST(cancelling) {
    prepare(0);
    put(TXBC, 1 << 24);
    join();
    put(TXBCIE, 2);
    for (uint32_t i = 0; i < 3; i++)
        fill(i, STANDARD(i + 1), EFC | (0x40 + i) << 24, "");
    put(TXBAR, 7);
    put(TXBCR, 2);
    CHECK(reg(TXBRP) == 5 && reg(TXBCF) == 2 && (reg(IR) & TCF));
    put(TXBCR, 1); /* it has begun */
    CHECK(reg(TXBRP) == 5 && reg(TXBCF) == 2 && reg(TXBCR) == 1);
    bench_over(b, PORT, true);
    CHECK(reg(TXBRP) == 4 && reg(TXBCF) == 3 && reg(TXBTO) == 1 && reg(TXBCR) == 0);
    put(TXBCR, 4);
    bench_over(b, PORT, false);
    CHECK(reg(TXBRP) == 0 && reg(TXBCF) == 7 && reg(TXBTO) == 1);
    CHECK(reg(TXEFS) == (1 | 1 << 16));
    CHECK(ram(0x260) == STANDARD(1) && ram(0x264) == (0x40u << 24 | 2u << 22));
    put(TXBCR, 2);
    CHECK(reg(TXBCF) == 7);
    /* A FIFO skips what has been cancelled. */
    open(0);
    for (uint32_t i = 0; i < 3; i++)
        fill(i, STANDARD(i + 1), EFC | (0x40 + i) << 24 | LENGTH(i), "xy");
    put(TXBAR, 7);
    put(TXBCR, 2);
    CHECK((reg(TXFQS) & 0x37) == 0);
    bench_over(b, PORT, true);
    CHECK(sends() == 3 && (reg(TXFQS) >> 8 & 3) == 2);
    bench_over(b, PORT, true);
    CHECK(reg(TXEFS) == (2 | 2 << 16));
    CHECK(ram(0x268) == STANDARD(3) && ram(0x26c) == (0x42u << 24 | 1u << 22 | LENGTH(2)));
    put(TXEFA, 1);
    CHECK(reg(TXEFS) == (2 << 8 | 2 << 16));
    put(TXEFA, 2);
    expect_fault("holds nothing");
    /* No second try */
    open(DAR);
    fill(0, STANDARD(9), EFC, "");
    put(TXBAR, 1);
    bench_over(b, PORT, false);
    CHECK((int)sends() == NOTHING && reg(TXBCF) == 1 && !reg(TXBTO) && !reg(TXBRP));
    fill(1, STANDARD(9), EFC, "");
    put(TXBAR, 2);
    bench_over(b, PORT, true);
    CHECK(reg(TXBCF) == 1 && reg(TXBTO) == 2);
    CHECK(reg(TXEFS) == (1 | 1 << 16) && ram(0x264) == 2u << 22);
}

/* Tables 411 and 417 to 420, figures 671 and 672 */
TEST(filters) {
    prepare(FDOE);
    static const uint32_t standard[] = {
        3u << 30 | 1u << 27 | 0x100 << 16 | 0x7ff, /* switched off by its type */
        0u << 30 | 3u << 27 | 0x105 << 16 | 0x106, /* rejects */
        0u << 30 | 1u << 27 | 0x100 << 16 | 0x10f, /* a range to FIFO 0 */
        1u << 30 | 2u << 27 | 0x200 << 16 | 0x300, /* two to FIFO 1 */
        2u << 30 | 2u << 27 | 0x420 << 16 | 0x7f0, /* a mask */
        1u << 30 | 4u << 27 | 0x500 << 16 | 0x501, /* announced only */
        1u << 30 | 6u << 27 | 0x502 << 16 | 0x503, /* announced and stored */
    };
    for (uint32_t i = 0; i < 7; i++)
        set(RAM_ + 4 * i, standard[i]);
    static const uint32_t extended[][2] = {
        {1u << 29 | 0x1000, 0u << 30 | 0x1fff}, /* a range behind XIDAM */
        {2u << 29 | 0x5001000, 3u << 30 | 0x5001fff},
        {2u << 29 | 0x00777, 1u << 30 | 0x00778},
    };
    for (uint32_t i = 0; i < 3; i++) {
        set(RAM_ + 0x70 + 8 * i, extended[i][0]);
        set(RAM_ + 0x74 + 8 * i, extended[i][1]);
    }
    put(XIDAM, 0x00ffffff);
    put(RXGFC, 3u << 24 | 7u << 16 | 2 << 4 | 2 << 2);
    join();
    static const struct {
        uint32_t id;
        uint8_t flags;
        int fifo, filter;
    } rows[] = {
        {0x100, 0, 0, 2},
        {0x10f, 0, 0, 2},
        {0x110, 0, -1, 0},
        {0x105, 0, -1, 0},
        {0x200, 0, 1, 3},
        {0x300, NH_FD, 1, 3},
        {0x201, 0, -1, 0},
        {0x42f, 0, 1, 4},
        {0x430, 0, -1, 0},
        {0x503, 0, 1, 6},
        {0x1000, NH_EXTENDED, 0, 0},
        {0x1b001fff, NH_EXTENDED, 0, 0}, /* the upper bits do not count */
        {0x5001234, NH_EXTENDED, 0, 0},
        {0x778, NH_EXTENDED, 1, 2},
        {0x777, 0, -1, 0},
        {0x2000, NH_EXTENDED, -1, 0},
    };
    for (uint32_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        uint32_t get0 = reg(RXF0S) >> 8 & 3, get1 = reg(RXF1S) >> 8 & 3;
        tell(rows[i].id, rows[i].flags, "hello");
        CHECK((reg(RXF0S) & 15) == (rows[i].fifo == 0) && (reg(RXF1S) & 15) == (rows[i].fifo == 1));
        if (rows[i].fifo < 0)
            continue;
        uint32_t at = rows[i].fifo ? 0x188 + 72 * get1 : 0xb0 + 72 * get0;
        CHECK(ram(at) == (rows[i].flags & NH_EXTENDED ? XTD | rows[i].id : STANDARD(rows[i].id)));
        CHECK(ram(at + 4) == ((uint32_t)rows[i].filter << 24 | (rows[i].flags & NH_FD ? FDF : 0) | LENGTH(5)));
        CHECK(ram(at + 8) == 0x6c6c6568 && (ram(at + 12) & 0xff) == 'o');
        put(rows[i].fifo ? RXF1A : RXF0A, rows[i].fifo ? get1 : get0);
    }
    /* Frames that matter: index, list, where they went */
    CHECK(reg(HPMS) == (6 << 8 | 3 << 6 | 0));
    put(IR, ~0u);
    tell(0x501, 0, "");
    CHECK(reg(IR) == 1 << 6 && reg(HPMS) == 5 << 8);
    /* Those that match nothing, and remote ones */
    prepare(0);
    put(RXGFC, 1 << 4 | 0 << 2 | 1);
    join();
    tell(0x7ff, 0, "x");
    CHECK((reg(RXF1S) & 15) == 1 && (ram(0x188 + 4) >> 31) == 1);
    tell(0x7ff, NH_EXTENDED, "x");
    CHECK((reg(RXF0S) & 15) == 1);
    tell(0x7ff, NH_EXTENDED | NH_REMOTE, "x");
    CHECK((reg(RXF0S) & 15) == 1);
    tell(0x7ff, NH_REMOTE, "x");
    CHECK((reg(RXF1S) & 15) == 2 && ram(0x188 + 72) == (STANDARD(0x7ff) | RTR));
}

/* RM 44.3.6, "Rx FIFO blocking mode" and "overwrite mode", and 44.3.7 */
TEST(receive_fifos) {
    prepare(0);
    put(RXGFC, 1 << 9 | 0 << 4 | 1 << 2); /* FIFO 0 overwrites, FIFO 1 blocks */
    join();
    for (uint32_t i = 1; i <= 3; i++) {
        tell(i, NH_EXTENDED, "");
        CHECK(reg(IR) == (i < 3 ? 8 : 0x18));
        CHECK(reg(RXF1S) == (i | (i % 3) << 16 | (i == 3) << 24));
    }
    tell(4, NH_EXTENDED, "");
    CHECK(reg(IR) == 0x38 && reg(RXF1S) == (3 | 3 << 24) && ram(0x188) == (XTD | 1));
    put(IR, 0x20);
    CHECK(reg(RXF1S) == (3 | 1 << 24));
    put(RXF1A, 1); /* two at once */
    CHECK(reg(RXF1S) == (1 | 2 << 8));
    tell(5, NH_EXTENDED, "");
    CHECK(reg(RXF1S) == (2 | 2 << 8 | 1 << 16) && ram(0x188) == (XTD | 5));
    put(IR, ~0u);
    for (uint32_t i = 1; i <= 4; i++)
        tell(i, 0, "");
    CHECK(reg(IR) == 3 && reg(RXF0S) == (3 | 1 << 8 | 1 << 16 | 1 << 24) && ram(0xb0) == STANDARD(4));
    put(RXF0A, 3);
    expect_fault("holds nothing");
}

/* ISO 11898-1, 12.1.4, and RM 44.3.5 */
TEST(errors) {
    open(0);
    fill(0, STANDARD(1), 0, "");
    put(TXBAR, 1);
    /* Alone on the bus: it tries again and again, becomes passive and never goes off. */
    for (uint32_t i = 1; i <= 40; i++) {
        CHECK(sends() == 1);
        bench_over(b, PORT, false);
        CHECK((reg(ECR) & 0xff) == (i < 16 ? 8 * i : 128));
        uint32_t psr = reg(PSR);
        CHECK((psr & 7) == 3);
        CHECK((psr >> 5 & 7) == (i < 12 ? 0 : i < 16 ? 2 : 3));
        CHECK((reg(IR) & (EW | EP | BO | PEA)) == (PEA | (i < 12 ? 0u : (uint32_t)EW) | (i < 16 ? 0u : (uint32_t)EP)));
        CHECK(bench_listens(b, PORT)->flags == (i < 16 ? 0 : NH_PASSIVE));
    }
    put(IR, ~0u);
    bench_over(b, PORT, true);
    CHECK((reg(ECR) & 0xff) == 127 && (reg(PSR) & 0xe7) == 1 << 6);
    CHECK((reg(IR) & (EW | EP)) == EP && !bench_listens(b, PORT)->flags);
    /* Somebody destroys what it sends: off after 32 times from zero. */
    open(0);
    enable(IRQ_IT0);
    put(IE, BO);
    put(ILE, 1);
    fill(0, STANDARD(1), 0, "");
    put(TXBAR, 1);
    for (uint32_t i = 0; i < 32; i++) {
        CHECK(entered() == NO_HANDLER && !(reg(CCCR) & INIT));
        bench_spoil(b, PORT);
        CHECK((reg(PSR) & 7) == 4);
    }
    CHECK(entered() == IRQ_IT0 && (reg(PSR) & 0xe0) == 0xe0 && reg(CCCR) == INIT);
    CHECK((int)sends() == NOTHING && reg(TXBRP) == 1 && !bench_listens(b, PORT));
    put(IR, BO);
    leave();
    run_for(10 * NH_MS);
    CHECK(reg(PSR) & 1 << 7);
    /* 129 times 11 bits after INIT has been cleared */
    put(CCCR, 0);
    run_for(705 * BIT_1M);
    CHECK((reg(ECR) >> 8 & 0x7f) == 64 && (reg(PSR) & 7) == 5);
    run_for(713 * BIT_1M);
    CHECK(reg(PSR) & 1 << 7);
    run_for(2 * BIT_1M);
    CHECK(!(reg(PSR) & 0xe0) && reg(ECR) == 0 && sends() == 1);
    CHECK(entered() == IRQ_IT0);
    put(IR, BO);
    leave();
    /* While receiving */
    open(0);
    for (uint32_t i = 1; i <= 130; i++) {
        tell(1, NH_BAD, "");
        uint32_t ecr = reg(ECR);
        CHECK((ecr >> 8 & 0xff) == (i < 128 ? i : 0xff));
        CHECK(ecr >> 16 == (i <= 128));
    }
    CHECK((reg(PSR) & 0xe7) == (1 | 3 << 5) && !(reg(RXF0S) & 15));
    tell(1, 0, "");
    CHECK((reg(ECR) >> 8 & 0xff) == 127 && (reg(PSR) & 0xe7) == 1 << 6);
    tell(1, NH_BAD | NH_FD, "");
    CHECK((reg(PSR) & 7) == 2);
}

/* RM 44.4.17: groups and lines */
TEST(interrupts) {
    prepare(0);
    enable(IRQ_IT0);
    enable(IRQ_IT1);
    put(RXGFC, 0 << 4 | 1 << 2);
    join();
    put(IE, 1 | 8 | TC);
    put(ILE, 3);
    put(ILS, 2); /* FIFO 1 on line 1 */
    tell(1, 0, "");
    CHECK(entered() == IRQ_IT0);
    put(IR, 1);
    leave();
    tell(1, NH_EXTENDED, "");
    CHECK(entered() == IRQ_IT1);
    put(IR, 8);
    leave();
    CHECK(entered() == NO_HANDLER);
    put(TXBTIE, 1);
    put(TXBAR, 1);
    bench_over(b, PORT, true);
    CHECK(entered() == IRQ_IT0);
    put(ILE, 2);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RM 44.3.4: listening only, and hearing itself */
TEST(modes) {
    open(MON);
    CHECK(bench_listens(b, PORT)->flags == NH_SILENT);
    put(TXBAR, 1);
    CHECK((int)sends() == NOTHING && !reg(TXBRP));
    tell(1, 0, "");
    CHECK((reg(RXF0S) & 15) == 1);
    prepare(TESTS);
    put(TEST_, 1 << 4);
    CHECK(reg(TEST_) == (1 << 4 | 1 << 7));
    join();
    CHECK(!bench_listens(b, PORT));
    fill(0, STANDARD(7), LENGTH(1), "q");
    put(TXBAR, 1);
    bench_over(b, PORT, false); /* nobody acknowledges, and it does not mind */
    CHECK(reg(TXBTO) == 1 && reg(ECR) == 0);
    CHECK((reg(RXF0S) & 15) == 1 && ram(0xb0) == STANDARD(7) && (ram(0xb8) & 0xff) == 'q');
    /* The pin by hand */
    put(TEST_, 2 << 5);
    CHECK(bench_drives(b, TXD) == NH_LOW);
    put(TEST_, 3 << 5);
    CHECK(bench_drives(b, TXD) == NH_HIGH);
    put(CCCR, 0);
    CHECK(reg(TEST_) == 1 << 7);
}

/* Without a receive pin it does not see its own first bit. */
TEST(without_pins) {
    open(0);
    pin_mode(node->gpio, node->rx_bit, 3); /* no longer belongs to it */
    fill(0, STANDARD(1), 0, "");
    put(TXBAR, 1);
    run_for(27 * BIT_1M);
    CHECK((reg(PSR) & 7) == 5 && (reg(ECR) & 0xff) == 8);
    run_for(35 * 26 * BIT_1M);
    CHECK((reg(PSR) & 0x80) && (reg(CCCR) & INIT));
}

/* The order that the manual demands, and what is left out */
TEST(misuse) {
    rig_start();
    rig_fast();
    get(CAN_ + CCCR);
    expect_fault("clock is off");
    prepare(0);
    put(CCCR, 0);
    put(NBTP, 0);
    expect_fault("INIT = CCE = 1");
    CHECK(reg(NBTP) == SLOW);
    put(CCCR, FDOE);
    expect_fault("FDOE");
    CHECK(reg(CCCR) == 0);
    put(CCCR, INIT);
    put(CCCR, INIT | CCE);
    put(TXBAR, 1);
    expect_fault("CCE = 1");
    /* What changes nothing is no mistake: so ST's library leaves loop-back at every start. */
    put(TEST_, reg(TEST_));
    no_fault();
    put(TEST_, 1 << 4);
    expect_fault("TEST = 1");
    put(TSCC, 1);
    expect_fault("not modelled");
    put(CCCR, INIT | CCE | 1 << 4);
    expect_fault("not modelled");
    set8(RAM_, 1);
    expect_fault("by words");
    set(nodes[sizeof nodes / sizeof *nodes - 1].ram + 0x350, 1);
    expect_fault("no such register");
    /* Rates: the data phase slower than the rest; a quantum faster than PCLK1 */
    put(CCCR, INIT | CCE | FDOE | BRSE);
    put(DBTP, 31 << 8 | 15 << 4 | 7 << 16);
    put(CCCR, FDOE | BRSE);
    expect_fault("slower than the arbitration");
    prepare(0);
    set_bits(RCC_CFGR, 4 << 8); /* PCLK1 = HCLK / 2, and FDCAN from PLLQ at 170 MHz */
    set_bits(RCC_PLLCFGR, 1 << 20);
    set(RCC_CCIPR, 1u << 24);
    put(CCCR, 0);
    expect_fault("faster than PCLK1");
    CHECK(bench_listens(b, PORT) == NULL);
}

/* RM 44.3.4: CCE resets the queues, INIT alone stops and goes on. */
TEST(stopping) {
    open(0);
    fill(0, STANDARD(1), 0, "");
    put(TXBAR, 1);
    tell(2, 0, "");
    put(CCCR, INIT);
    CHECK((int)sends() == NOTHING && reg(TXBRP) == 1 && (reg(RXF0S) & 15) == 1);
    put(CCCR, 0);
    run_for(12 * BIT_1M);
    CHECK(sends() == 1);
    put(CCCR, INIT);
    put(CCCR, INIT | CCE);
    CHECK(!reg(TXBRP) && !reg(RXF0S) && reg(TXFQS) == 3);
    /* The delay compensation and the clock divider, which FDCAN1 has for all (RM 44.4.37) */
    if (node != nodes) {
        put(CKDIV, 2);
        expect_fault("divides for all");
        set(nodes->base + CCCR, INIT | CCE);
    }
    set(nodes->base + CKDIV, 2);
    put(TDCR, 27 << 8);
    put(DBTP, FAST | 1 << 23);
    put(CCCR, 0);
    run_for(45 * BIT_1M);
    CHECK_NEAR((double)bench_listens(b, PORT)->bit_ps, 4e6, 1);
    CHECK((reg(PSR) >> 16) == 27);
}

int main(void) {
    for (size_t i = 0; i < sizeof nodes / sizeof *nodes; i++) {
        node = &nodes[i];
        RUN(sending);
        RUN(send_fifo);
        RUN(transmit_pause);
        RUN(send_queue);
        RUN(cancelling);
        RUN(filters);
        RUN(receive_fifos);
        RUN(errors);
        RUN(interrupts);
        RUN(modes);
        RUN(without_pins);
        RUN(misuse);
        RUN(stopping);
    }
    return verdict();
}
