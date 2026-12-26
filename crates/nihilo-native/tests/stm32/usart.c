/* usart.c - serial ports against a peer with a clock of its own. RM chapters 40 and 41. */
#include "rig.h"

#define USART1_ 0x40013800u
#define USART2_ 0x40004400u
#define LPUART1_ 0x40008000u
#define RCC_APB1ENR2 (RCC_ + 0x5c)
enum {
    CR1 = 0,
    CR2 = 4,
    CR3 = 8,
    BRR_ = 0xc,
    RTOR = 0x14,
    RQR = 0x18,
    ISR = 0x1c,
    ICR = 0x20,
    RDR = 0x24,
    TDR = 0x28,
    PRESC = 0x2c
};
enum {
    PE = 1,
    FE = 2,
    NE = 4,
    ORE = 8,
    IDLE = 16,
    RXNE = 32,
    TC = 64,
    TXE = 128,
    CTSIF = 512,
    CTS = 1024,
    RTOF = 2048
};
#define CMF BIT(17)
#define SBKF BIT(18)
#define TXFE BIT(23)
#define RXFF BIT(24)
#define RXFT BIT(26)
#define TXFT BIT(27)
enum {
    UE = 1,
    RE = 4,
    TE = 8,
    IDLEIE = 16,
    RXNEIE = 32,
    TCIE = 64,
    TXEIE = 128,
    PEIE = 256,
    PS = 1 << 9,
    PCE = 1 << 10,
    M0 = 1 << 12
};
#define OVER8 BIT(15)
#define M1 BIT(28)
#define FIFOEN BIT(29)
enum { HDSEL = 8, RTSE = 1 << 8, CTSE = 1 << 9, OVRDIS = 1 << 12, DEM = 1 << 14, DEP = 1 << 15 };
#ifdef STM32G031
enum { IRQ_USART1 = 27, IRQ_LPUART1 = 29, AF_LPUART1 = 6 };
enum { TXD = PIN_PB6, RXD = PIN_PB7, CTSD = PIN_PB4, RTSD = PIN_PB3 };
#else
enum { IRQ_USART1 = 37, IRQ_LPUART1 = 91, AF_LPUART1 = 12 };
enum { TXD = PIN_PA9, RXD = PIN_PA10, CTSD = PIN_PA11, RTSD = PIN_PA12 };
#endif

/* ---------------------------------------------------------------- the peer */

static nh_time edge_of(int pin, bool high, nh_time from) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges);
    for (int i = 0; i < n; i++)
        if (edges[i].pin == pin && edges[i].high == high && edges[i].at >= from)
            return edges[i].at;
    return NH_NEVER;
}

static bool level_at(int pin, nh_time t) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges);
    bool level = false;
    for (int i = 0; i < n && edges[i].at <= t; i++)
        if (edges[i].pin == pin)
            level = edges[i].high;
    return level;
}

/* Takes a frame that starts at the first falling edge after `from`: its data bits, or -1 without a
 * stop bit. */
static int peer_takes(int pin, nh_time from, double bit, int bits, nh_time *start) {
    *start = edge_of(pin, false, from);
    CHECK(*start != NH_NEVER);
    int word = 0;
    for (int i = 0; i < bits; i++)
        word |= level_at(pin, *start + (nh_time)((i + 1.5) * bit)) << i;
    return level_at(pin, *start + (nh_time)((bits + 1.5) * bit)) ? word : -1;
}

static void peer_levels(int pin, uint32_t levels, int n, double bit) {
    nh_time start = bench_now(b);
    for (int i = 0; i < n; i++) {
        run_to(start + (nh_time)(i * bit));
        bench_wire(b, pin, levels >> i & 1 ? NH_HIGH : NH_LOW);
    }
    run_to(start + (nh_time)(n * bit));
}

/* A start bit, the word, a stop bit */
static void peer_sends(uint32_t word, int bits, double bit) {
    peer_levels(RXD, word << 1 | 1u << (bits + 1), bits + 2, bit);
}

/* ------------------------------------------------------------- the program */

/* USART1 at its pins, with the clock of rig_fast() */
static void ready(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, BIT(14));
    bench_wire(b, RXD, NH_HIGH);
    bench_wire(b, CTSD, NH_LOW);
#ifdef STM32G031
    set(AFR(B, 3), 4 << 12 | 4 << 16);
    set(MODER(B), 0xffffaebf);
#else
    set(AFR(A, 9), 7 << 4 | 7 << 8 | 7 << 12 | 7 << 16);
    set(MODER(A), 0xaaabffff);
#endif
}

static void open(uint32_t cr1, uint32_t cr2, uint32_t cr3, uint32_t brr) {
    ready();
    set(USART1_ + BRR_, brr);
    set(USART1_ + CR2, cr2);
    set(USART1_ + CR3, cr3);
    set(USART1_ + CR1, cr1 | UE);
}

static uint32_t isr(void) {
    return get(USART1_ + ISR);
}

#define CLOCK (1e6 / MHZ) /* picoseconds */
#define BIT_1M (MHZ * CLOCK)

/* RM 40.5.5 and figure 567 */
TEST(sending) {
    open(TE, 0, 0, MHZ);
    CHECK((isr() & (TXE | TC)) == (TXE | TC));
    nh_time from = bench_now(b), start, second;
    set(USART1_ + TDR, 0x55);
    CHECK(!(isr() & TXE)); /* the idle frame comes first */
    run_for((nh_time)(10 * BIT_1M) + 1);
    CHECK((isr() & (TXE | TC)) == TXE);
    set(USART1_ + TDR, 0xa3);
    CHECK((isr() & (TXE | TC)) == 0);
    run_for((nh_time)(19.9 * BIT_1M));
    CHECK((isr() & (TXE | TC)) == TXE);
    run_for((nh_time)(0.2 * BIT_1M));
    CHECK((isr() & (TXE | TC)) == (TXE | TC));
    CHECK(peer_takes(TXD, from, BIT_1M, 8, &start) == 0x55);
    CHECK_NEAR((double)(start - from), 10 * BIT_1M, 20);
    CHECK(peer_takes(TXD, start + (nh_time)(9.5 * BIT_1M), BIT_1M, 8, &second) == 0xa3);
    CHECK_NEAR((double)(second - start), 10 * BIT_1M, 20);
    CHECK(bench_drives(b, TXD) == NH_HIGH);
    set(USART1_ + CR1, UE); /* the pin goes back to the port */
    CHECK(bench_drives(b, TXD) == NH_Z);
}

/* The examples of RM 40.5.7: 8 MHz for 9600 baud, 48 MHz for 921600 baud, both ways of sampling. The
 * clock here is HSI16, once halved, and SYSCLK of the same number of periods. */
TEST(rates) {
    static const struct {
        uint32_t brr, over8, presc;
        double periods;
    } rows[] = {{833, 0, 1, 2 * 833},
                {0x681, OVER8, 1, 2 * 0x682 / 2.},
                {0x34, 0, 0, 52},
                {0x64, OVER8, 0, 52},
                {16, 0, 11, 16 * 256}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        ready();
        set(RCC_CCIPR, 2); /* HSI16 */
        set(USART1_ + PRESC, rows[i].presc);
        set(USART1_ + BRR_, rows[i].brr);
        set(USART1_ + CR1, UE | TE | rows[i].over8);
        nh_time from = bench_now(b), start;
        double bit = rows[i].periods * 1e12 / 16e6;
        set(USART1_ + TDR, 0x5a);
        run_for((nh_time)(21 * bit));
        CHECK(peer_takes(TXD, from, bit, 8, &start) == 0x5a);
        nh_time end = edge_of(TXD, true, start + (nh_time)(7.5 * bit)); /* bit 7 is 0 */
        CHECK_NEAR((double)(end - start), 9 * bit, 50);
    }
    /* RM 40.5.7: at least 16 */
    ready();
    set(USART1_ + BRR_, 15);
    set(USART1_ + CR1, UE);
    expect_fault("too small");
}

/* RM tables 383 and 384 */
TEST(rates_of_lpuart) {
    rig_start();
    rig_fast();
#ifdef STM32G031
    set_bits(RCC_APB1ENR, BIT(20));
#else
    set(RCC_APB1ENR2, 1);
#endif
    set(AFR(A, 2), AF_LPUART1 << 8 | AF_LPUART1 << 12);
    set(MODER(A), 0xabffffaf);
    bench_wire(b, PIN_PA3, NH_HIGH);
    set(LPUART1_ + BRR_, 0x2ff);
    set(LPUART1_ + CR1, UE);
    expect_fault("too small");
    set(LPUART1_ + CR1, 0);
    uint32_t brr = (uint32_t)(256e6 * MHZ / 115200 + 0.5);
    set(LPUART1_ + BRR_, brr);
    set(LPUART1_ + CR1, UE | TE | RE);
    double bit = CLOCK * brr / 256;
    CHECK_NEAR(1e12 / bit, 115200, 1);
    nh_time from = bench_now(b), start;
    set(LPUART1_ + TDR, 0x96);
    run_for((nh_time)(21 * bit));
    CHECK(peer_takes(PIN_PA2, from, bit, 8, &start) == 0x96);
    enable(IRQ_LPUART1);
    set_bits(LPUART1_ + CR1, RXNEIE);
    peer_levels(PIN_PA3, 0x3c << 1 | 1 << 9, 10, bit);
    run_for(10); /* The model has bits of whole picoseconds. */
    CHECK(entered() == IRQ_LPUART1);
    CHECK(get(LPUART1_ + RDR) == 0x3c);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* RM 41.4.6: a start bit that is none */
    bench_wire(b, PIN_PA3, NH_LOW);
    run_for((nh_time)(0.3 * bit));
    bench_wire(b, PIN_PA3, NH_HIGH);
    run_for((nh_time)(12 * bit));
    CHECK(!(get(LPUART1_ + ISR) & (FE | RXNE))); /* the manual sets NE, see soc/usart.c */
}

/* RM table 376 and figure 566: lengths, parity, two stop bits */
TEST(formats) {
    static const struct {
        uint32_t cr1, cr2, word;
        int bits, shown;
    } rows[] = {
        {0, 0, 0x135, 8, 0x35},
        {M0, 0, 0x135, 9, 0x135},
        {M1, 0, 0x55, 7, 0x55},
        {PCE, 0, 0x35, 8, 0x35},
        {PCE | PS, 0, 0x35, 8, 0xb5},
        {M0 | PCE, 0, 0x35, 9, 0x35},
        {M0 | PCE | PS, 0, 0x35, 9, 0x135},
        {M1 | PCE, 0, 0x07, 7, 0x47},
        {0, 1 << 13, 0x35, 8, 0x35},
        {0, 1 << 18, 0x35, 8, 0xca},
        {0, 1 << 19, 0x35, 8, 0xac},
    };
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        open(TE | RE | rows[i].cr1, rows[i].cr2, 0, MHZ);
        int bits = rows[i].bits, stop = rows[i].cr2 & 1 << 13 ? 2 : 1;
        nh_time from = bench_now(b), start, second;
        set(USART1_ + TDR, rows[i].word);
        run_for((nh_time)((bits + 4) * BIT_1M));
        set(USART1_ + TDR, rows[i].word);
        run_for((nh_time)(30 * BIT_1M));
        CHECK(peer_takes(TXD, from, BIT_1M, bits, &start) == rows[i].shown);
        CHECK(peer_takes(TXD, start + (nh_time)((bits + 1.5) * BIT_1M), BIT_1M, bits, &second) == rows[i].shown);
        CHECK_NEAR((double)(second - start), (bits + 1 + stop) * BIT_1M, 20);
        /* and back */
        peer_sends((uint32_t)rows[i].shown, bits, BIT_1M);
        run_for((nh_time)BIT_1M);
        CHECK((isr() & (RXNE | PE | FE | NE)) == RXNE);
        uint32_t mask = (rows[i].cr1 & PCE ? BIT(bits - 1) : BIT(bits)) - 1;
        CHECK((get(USART1_ + RDR) & mask) == (rows[i].word & mask));
        if (rows[i].cr1 & PCE) {
            peer_sends((uint32_t)rows[i].shown ^ 1, bits, BIT_1M);
            run_for((nh_time)BIT_1M);
            CHECK((isr() & (RXNE | PE)) == (RXNE | PE));
        }
    }
}

/* RM 40.5.8 gives 3.75 % for 8 bits, BRR of a multiple of 16 and three samples; 10 bits, so that the
 * middle of the stop bit is 9.5 bits away. */
TEST(clocks_that_differ) {
    for (int percent = -37; percent <= 37; percent += 2) {
        open(TE | RE | FIFOEN, 0, 0, 0x100);
        double bit = 256 * CLOCK * (1 + percent / 1000.);
        for (uint32_t k = 0; k < 24; k++) {
            peer_sends(k * 0x4d & 0xff, 8, bit);
            if (k % 8 != 7)
                continue;
            run_for((nh_time)(bit / 2)); /* the end by the receiver's clock */
            for (uint32_t i = k - 7; i <= k; i++) {
                CHECK((isr() & (RXNE | FE)) == RXNE);
                CHECK(get(USART1_ + RDR) == (i * 0x4d & 0xff));
            }
        }
    }
    open(TE | RE, 0, 0, 0x100);
    peer_sends(0, 8, 256 * CLOCK * 1.08);
    CHECK(isr() & FE);
}

TEST(errors_of_the_line) {
    open(RE | IDLEIE * 0, 0, 0, MHZ);
    /* A break is a character without its stop bit, RM 40.5.6. */
    bench_wire(b, RXD, NH_LOW);
    run_for((nh_time)(20 * BIT_1M));
    CHECK((isr() & (FE | RXNE)) == (FE | RXNE));
    CHECK(get(USART1_ + RDR) == 0);
    bench_wire(b, RXD, NH_HIGH);
    run_for((nh_time)(3 * BIT_1M));
    set(USART1_ + ICR, FE);
    CHECK(!(isr() & (FE | RXNE)));
    /* A short dip is no start bit. */
    bench_wire(b, RXD, NH_LOW);
    run_for((nh_time)(0.3 * BIT_1M));
    bench_wire(b, RXD, NH_HIGH);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(!(isr() & (RXNE | NE)));
}

/* RM 40.5.6: the older character stays, the later ones are lost. */
TEST(overrun) {
    open(RE, 0, 0, MHZ);
    peer_sends(0x11, 8, BIT_1M);
    peer_sends(0x22, 8, BIT_1M);
    CHECK((isr() & (ORE | RXNE)) == (ORE | RXNE));
    CHECK(get(USART1_ + RDR) == 0x11);
    CHECK((isr() & (ORE | RXNE)) == ORE);
    set(USART1_ + ICR, ORE);
    peer_sends(0x33, 8, BIT_1M);
    CHECK((isr() & (ORE | RXNE)) == RXNE && get(USART1_ + RDR) == 0x33);
    open(RE, 0, OVRDIS, MHZ);
    peer_sends(0x11, 8, BIT_1M);
    peer_sends(0x22, 8, BIT_1M);
    CHECK((isr() & (ORE | RXNE)) == RXNE && get(USART1_ + RDR) == 0x22);
}

/* RM 40.5.4: eight characters and one in RDR; those that wait keep their errors. */
TEST(fifos) {
    open(TE | RE | FIFOEN, 0, 2u << 25 | 1u << 29, MHZ); /* RXFT at 4, TXFT with 2 places */
    CHECK((isr() & (TXE | TXFE | TC | TXFT)) == (TXE | TXFE | TC | TXFT));
    nh_time from = bench_now(b), start;
    for (uint32_t i = 0; i < 8; i++) {
        CHECK(isr() & TXE);
        set(USART1_ + TDR, 0x41 + i);
        CHECK(!(isr() & TXFT) == (i >= 6));
    }
    CHECK(!(isr() & (TXE | TXFE | TC)));
    set(USART1_ + TDR, 0x49);
    expect_fault("a character is lost");
    run_for((nh_time)(100 * BIT_1M));
    CHECK((isr() & (TXE | TXFE | TC)) == (TXE | TXFE | TC));
    for (int i = 0; i < 7; i++) {
        CHECK(peer_takes(TXD, from, BIT_1M, 8, &start) == 0x41 + i);
        from = start + (nh_time)(9.5 * BIT_1M);
    }
    for (uint32_t i = 0; i < 9; i++) {
        CHECK(!(isr() & (RXFF | ORE)));
        CHECK(!(isr() & RXFT) == (i < 4));
        if (i == 3)
            peer_levels(RXD, 0x33 << 1, 10, BIT_1M); /* no stop bit */
        else
            peer_sends(0x30 + i, 8, BIT_1M);
        bench_wire(b, RXD, NH_HIGH);
        run_for((nh_time)BIT_1M);
    }
    CHECK((isr() & (RXFF | ORE | FE)) == RXFF);
    peer_sends(0x99, 8, BIT_1M);
    CHECK((isr() & (RXFF | ORE)) == (RXFF | ORE));
    for (uint32_t i = 0; i < 9; i++) {
        CHECK(!(isr() & FE) == (i != 3));
        set(USART1_ + ICR, FE);
        CHECK(get(USART1_ + RDR) == 0x30 + i);
    }
    CHECK(!(isr() & RXNE));
}

TEST(interrupts) {
    open(RE | TE | RXNEIE, 0, 0, MHZ);
    enable(IRQ_USART1);
    CHECK(entered() == NO_HANDLER);
    peer_sends(0x7e, 8, BIT_1M);
    CHECK(entered() == IRQ_USART1);
    CHECK(get(USART1_ + RDR) == 0x7e);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* An idle line after a character, once: 10 bits after the end of its stop bit, and here another
     * 10, see soc/usart.c */
    set(USART1_ + ICR, IDLE);
    set_bits(USART1_ + CR1, IDLEIE);
    peer_sends(0x01, 8, BIT_1M);
    nh_time end = bench_now(b);
    CHECK(entered() == IRQ_USART1);
    CHECK(get(USART1_ + RDR) == 1);
    leave();
    CHECK(entered() == NO_HANDLER);
    run_to(end + (nh_time)(19.9 * BIT_1M));
    CHECK(entered() == NO_HANDLER);
    run_to(end + (nh_time)(20.1 * BIT_1M));
    CHECK(entered() == IRQ_USART1 && isr() & IDLE);
    set(USART1_ + ICR, IDLE);
    leave();
    run_for((nh_time)(50 * BIT_1M));
    CHECK(entered() == NO_HANDLER);
    /* Sending by interrupts */
    set_bits(USART1_ + CR1, TXEIE);
    CHECK(entered() == IRQ_USART1);
    set(USART1_ + TDR, 0x31);
    CHECK(isr() & TXE);
    clear_bits(USART1_ + CR1, TXEIE);
    set_bits(USART1_ + CR1, TCIE);
    leave();
    CHECK(entered() == NO_HANDLER);
    run_for((nh_time)(10.1 * BIT_1M));
    CHECK(entered() == IRQ_USART1 && isr() & TC);
    set(USART1_ + ICR, TC);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RM 40.5.16 and 40.8.7 */
TEST(time_limit_and_match) {
    open(RE, BIT(23) | 0x0du << 24, 0, MHZ);
    set(USART1_ + RTOR, 5);
    peer_sends(0x0a, 8, BIT_1M);
    CHECK(!(isr() & CMF) && get(USART1_ + RDR) == 0x0a);
    run_for((nh_time)(4 * BIT_1M));
    peer_sends(0x0d, 8, BIT_1M);
    CHECK((isr() & (CMF | RTOF)) == CMF);
    run_for((nh_time)(14.9 * BIT_1M)); /* 5, and 10 as above */
    CHECK(!(isr() & RTOF));
    run_for((nh_time)(0.3 * BIT_1M));
    CHECK(isr() & RTOF);
    set(USART1_ + ICR, CMF | RTOF);
    run_for((nh_time)(40 * BIT_1M));
    CHECK(!(isr() & (CMF | RTOF)));
    /* Neither flag comes between characters in a row, nor is one lost before the next. */
    set(USART1_ + ICR, IDLE);
    for (uint32_t k = 0; k < 4; k++) {
        CHECK(get(USART1_ + RDR) <= 0x0d);
        run_for((nh_time)(4 * BIT_1M));
        peer_sends(k, 8, BIT_1M);
        CHECK((isr() & (IDLE | RTOF)) == 0);
    }
    CHECK(get(USART1_ + RDR) == 3);
    run_for((nh_time)(6 * BIT_1M));
    peer_sends(4, 8, BIT_1M);
    CHECK((isr() & (IDLE | RTOF)) == RTOF);
}

/* RM 40.5.15: the pin is let go while nothing is sent, and hears what the chip sends itself. */
TEST(one_wire) {
    ready();
    bench_pull_up(b, TXD);
    set(OTYPER(A), BIT(9));
    set(USART1_ + BRR_, MHZ);
    set(USART1_ + CR3, HDSEL);
    set(USART1_ + CR1, UE | TE | RE);
    CHECK(bench_drives(b, TXD) == NH_Z);
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + TDR, 0x5c);
    CHECK(bench_drives(b, TXD) == NH_LOW);
    run_for((nh_time)(10.1 * BIT_1M));
    CHECK(bench_drives(b, TXD) == NH_Z);
    CHECK((isr() & (RXNE | TC)) == (RXNE | TC) && get(USART1_ + RDR) == 0x5c);
    peer_levels(TXD, 0xa1 << 1 | 1 << 9, 10, BIT_1M);
    bench_wire(b, TXD, NH_Z);
    CHECK(get(USART1_ + RDR) == 0xa1);
    peer_sends(0x44, 8, BIT_1M); /* the other pin is not used */
    CHECK(!(isr() & RXNE));
}

/* RM 40.5.20 */
TEST(driver_enable) {
    for (uint32_t low = 0; low < 2; low++) {
        nh_out on = low ? NH_LOW : NH_HIGH, off = low ? NH_HIGH : NH_LOW;
        open(TE | 16 << 21 | 8 << 16, 0, DEM | low * DEP, 160);
        double bit = 160 * CLOCK;
        run_for((nh_time)(12 * bit));
        CHECK(bench_drives(b, RTSD) == off);
        nh_time from = bench_now(b), start;
        set(USART1_ + TDR, 0x12);
        CHECK(bench_drives(b, RTSD) == on);
        run_for((nh_time)(1.1 * bit));
        set(USART1_ + TDR, 0x34);
        run_to(from + (nh_time)(21.4 * bit));
        CHECK(bench_drives(b, RTSD) == on);
        CHECK(isr() & TC);
        run_to(from + (nh_time)(21.6 * bit)); /* 8 samples after the last stop bit */
        CHECK(bench_drives(b, RTSD) == off);
        CHECK(peer_takes(TXD, from, bit, 8, &start) == 0x12);
        CHECK_NEAR((double)(start - from), bit, 20); /* 16 samples */
        CHECK(peer_takes(TXD, start + (nh_time)(9.5 * bit), bit, 8, &start) == 0x34);
    }
}

TEST(flow_control) {
    open(TE | RE, 0, CTSE | RTSE, MHZ);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(isr() & CTS && !(isr() & CTSIF));
    CHECK(bench_drives(b, RTSD) == NH_LOW);
    set(USART1_ + TDR, 0x12);
    run_for((nh_time)(2 * BIT_1M));
    set(USART1_ + TDR, 0x34);
    bench_wire(b, CTSD, NH_HIGH);
    run_for((nh_time)(20 * BIT_1M));
    CHECK((isr() & (CTS | CTSIF | TXE | TC)) == CTSIF);
    nh_time from = bench_now(b), start;
    bench_wire(b, CTSD, NH_LOW);
    run_for((nh_time)(11 * BIT_1M));
    CHECK(peer_takes(TXD, from, BIT_1M, 8, &start) == 0x34);
    CHECK(start == from);
    peer_sends(0x77, 8, BIT_1M);
    CHECK(bench_drives(b, RTSD) == NH_HIGH);
    CHECK(get(USART1_ + RDR) == 0x77);
    CHECK(bench_drives(b, RTSD) == NH_LOW);
}

/* RM 40.5.5: ten bits low, then two high */
TEST(breaks) {
    open(TE, 0, 0, MHZ);
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + TDR, 0xff);
    run_for((nh_time)(2 * BIT_1M));
    set(USART1_ + RQR, 2);
    set(USART1_ + TDR, 0xff);
    nh_time from = bench_now(b);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(isr() & SBKF);
    run_for((nh_time)(18 * BIT_1M));
    CHECK(!(isr() & SBKF));
    nh_time low = edge_of(TXD, false, from), high = edge_of(TXD, true, low), next = edge_of(TXD, false, high);
    CHECK_NEAR((double)(high - low), 10 * BIT_1M, 20);
    CHECK_NEAR((double)(next - high), 2 * BIT_1M, 20);
}

/* RM 40.8.3: crossed wires */
TEST(swapped) {
    open(TE | RE, 1 << 15, 0, MHZ);
    CHECK(bench_drives(b, TXD) == NH_Z);
    bench_wire(b, TXD, NH_HIGH);
    run_for((nh_time)BIT_1M);
    peer_levels(TXD, 0x2b << 1 | 1 << 9, 10, BIT_1M);
    CHECK(get(USART1_ + RDR) == 0x2b);
    nh_time from = bench_now(b), start;
    bench_wire(b, RXD, NH_Z);
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + TDR, 0x2b);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(peer_takes(RXD, from, BIT_1M, 8, &start) == 0x2b);
}

/* What the manual forbids and what the model leaves out */
TEST(misuse) {
    open(TE | RE, 0, 0, MHZ);
    set(USART1_ + BRR_, 85);
    expect_fault("USART1_BRR can only be written while UE = 0");
    CHECK(get(USART1_ + BRR_) == MHZ);
    set_bits(USART1_ + CR1, PCE);
    expect_fault("USART1_CR1 can only be written while UE = 0");
    set(USART1_ + TDR, 1);
    run_for((nh_time)(11 * BIT_1M));
    set(USART1_ + CR1, 0);
    expect_fault("switched off while it is sending");
    set(USART1_ + TDR, 1);
    expect_fault("while the transmitter is off");
    set(USART1_ + CR2, 1 << 14);
    expect_fault("not modelled");
    /* RM 40.8.4 and 40.8.9: WUS says what sets WUF, which stays clear without UESM. */
    set(USART1_ + CR3, 2 << 20);
    CHECK(get(USART1_ + CR3) == 2 << 20 && !(isr() & BIT(20)));
    no_fault();
    set(USART1_ + CR3, 1 << 22); /* WUFIE */
    expect_fault("not modelled");
    /* RM 40.8.3: what waits for LINEN, CLKEN, SLVEN or ABREN does nothing, and is read back. */
    set(USART1_ + CR2, 0x600768);
    CHECK(get(USART1_ + CR2) == 0x600768);
    set(USART1_ + CR2, 3 << 16);
    expect_fault("rests at low");
    set(USART1_ + 0x40, 1);
    expect_fault("no such register");
    CHECK(isr() == TC + TXE);
    set(RCC_CCIPR, 3); /* LSE, which the board does not have */
    set(USART1_ + CR1, UE);
    expect_fault("does not run");
}

#ifndef STM32G031
/* All ports at once, each with its own rate, hearing itself. */
TEST(together) {
    static const struct {
        uint32_t base;
        int tx, rx;
    } ports[] = {{USART1_, PIN_PA9, PIN_PA10}, {USART2_, PIN_PA2, PIN_PA3}, {0x40004800, PIN_PB10, PIN_PB11}};
    ready();
    set(RCC_APB1ENR, BIT(28) | BIT(17) | BIT(18));
    set(AFR(A, 2), 7 << 8 | 7 << 12);
    set(AFR(B, 10), 7 << 8 | 7 << 12);
    set(MODER(A), 0xaaabffaf);
    set(MODER(B), 0xffafffff);
    for (uint32_t i = 0; i < 3; i++) {
        bench_wire(b, ports[i].rx, NH_HIGH);
        set(ports[i].base + BRR_, 170 + 37 * i);
        set(ports[i].base + CR1, UE | TE | RE | FIFOEN);
    }
    for (uint32_t k = 0; k < 8; k++)
        for (uint32_t i = 0; i < 3; i++)
            set(ports[i].base + TDR, 0x10 * i + k);
    nh_time from = bench_now(b);
    run_for(200 * NH_US);
    for (uint32_t i = 0; i < 3; i++) {
        double bit = (170 + 37 * i) * CLOCK;
        nh_time t = from + (nh_time)(9.5 * bit), start;
        for (uint32_t k = 0; k < 8; k++, t = start + (nh_time)(9.5 * bit))
            CHECK(peer_takes(ports[i].tx, t, bit, 8, &start) == (int)(0x10 * i + k));
    }
}

#endif

/* RM 40.5.19: both directions through memory, without the core */
TEST(by_dma) {
    enum { EN = 1, DIR = 16, MINC = 128, DMAR = 64, DMAT = 128 };
    for (uint32_t fifo = 0; fifo < 2; fifo++) {
        ready();
        set_bits(RCC_AHB1ENR, DMA_CLOCKS);
        for (uint32_t i = 0; i < 4; i++)
            set(0x20000100 + 4 * i, 0x64636261 + 0x04040404 * i);
        set(DMAMUX(0), DMA_USART1_RX);
        set(DMAMUX(1), DMA_USART1_RX + 1);
        set(CPAR(DMA1, 1), USART1_ + RDR);
        set(CPAR(DMA1, 2), USART1_ + TDR);
        set(CMAR(DMA1, 1), 0x20000200);
        set(CMAR(DMA1, 2), 0x20000100);
        set(CNDTR(DMA1, 1), 16);
        set(CNDTR(DMA1, 2), 16);
        set(CCR_(DMA1, 1), MINC | EN);
        set(CCR_(DMA1, 2), DIR | MINC | EN);
        set(USART1_ + BRR_, MHZ);
        set(USART1_ + CR3, DMAR | DMAT);
        set(USART1_ + CR1, UE | TE | RE | fifo * FIFOEN);
        run_for((nh_time)(12 * BIT_1M));
        for (uint32_t i = 0; i < 16; i++)
            peer_sends(0xa0 + i, 8, BIT_1M);
        run_for((nh_time)(2 * BIT_1M));
        CHECK(get(CNDTR(DMA1, 1)) == 0 && get(CNDTR(DMA1, 2)) == 0);
        CHECK((isr() & (TC | ORE)) == TC);
        nh_time t = 0, start;
        for (uint32_t i = 0; i < 16; i++, t = start + (nh_time)(9.5 * BIT_1M)) {
            CHECK(get8(0x20000200 + i) == 0xa0 + i);
            CHECK(peer_takes(TXD, t, BIT_1M, 8, &start) == (int)(0x61 + i));
        }
    }
}

int main(void) {
    RUN(by_dma);
    RUN(sending);
    RUN(rates);
    RUN(rates_of_lpuart);
    RUN(formats);
    RUN(clocks_that_differ);
    RUN(errors_of_the_line);
    RUN(overrun);
    RUN(fifos);
    RUN(interrupts);
    RUN(time_limit_and_match);
    RUN(one_wire);
    RUN(driver_enable);
    RUN(flow_control);
    RUN(breaks);
    RUN(swapped);
    RUN(misuse);
#ifndef STM32G031
    RUN(together);
#endif
    return verdict();
}
