/* usart.c - serial ports against a peer with a clock of its own. RM chapter 30. */
#include "rig.h"

#define USART1_ 0x40011000u
enum { SR = 0, DR = 4, BRR_ = 8, CR1 = 0xc, CR2 = 0x10, CR3 = 0x14 };
enum { PE = 1, FE = 2, NF = 4, ORE = 8, IDLE = 16, RXNE = 32, TC = 64, TXE = 128, CTS = 512 };
enum { SBK = 1, RE = 4, TE = 8, IDLEIE = 16, RXNEIE = 32, TCIE = 64, TXEIE = 128, PEIE = 256 };
enum { PS = 1 << 9, PCE = 1 << 10, M = 1 << 12, UE = 1 << 13, OVER8 = 1 << 15 };
enum { HDSEL = 8, RTSE = 1 << 8, CTSE = 1 << 9, CTSIE = 1 << 10 };
enum { IRQ_USART1 = 37 };
enum { TXD = PIN_PA9, RXD = PIN_PA10, CTSD = PIN_PA11, RTSD = PIN_PA12 };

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

/* USART1 on PA9 to PA12 behind a bus of 84 MHz */
static void ready(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, BIT(4));
    bench_wire(b, RXD, NH_HIGH);
    bench_wire(b, CTSD, NH_LOW);
    set(AFR(A, 9), 7 << 4 | 7 << 8 | 7 << 12 | 7 << 16);
    set(MODER(A), 0xa8000000 | 0xaa << 18);
}

static void open(uint32_t cr1, uint32_t cr2, uint32_t cr3, uint32_t brr) {
    ready();
    set(USART1_ + BRR_, brr);
    set(USART1_ + CR2, cr2);
    set(USART1_ + CR3, cr3);
    set(USART1_ + CR1, cr1 | UE);
}

static uint32_t sr(void) {
    return get(USART1_ + SR);
}

#define CLOCK (1e12 / 84e6) /* picoseconds */
#define BIT_1M (84 * CLOCK)

/* RM 30.3.2 and figure 299 */
TEST(sending) {
    open(TE, 0, 0, 84);
    CHECK(sr() == (TXE | TC)); /* RM 30.6.1: 0xc0 */
    nh_time from = bench_now(b), start, second;
    set(USART1_ + DR, 0x55);
    CHECK(!(sr() & TXE)); /* the idle frame comes first */
    run_for((nh_time)(10 * BIT_1M) + 1);
    CHECK((sr() & (TXE | TC)) == TXE);
    set(USART1_ + DR, 0xa3);
    CHECK((sr() & (TXE | TC)) == 0);
    run_for((nh_time)(19.9 * BIT_1M));
    CHECK((sr() & (TXE | TC)) == TXE);
    run_for((nh_time)(0.2 * BIT_1M));
    CHECK((sr() & (TXE | TC)) == (TXE | TC));
    CHECK(peer_takes(TXD, from, BIT_1M, 8, &start) == 0x55);
    CHECK_NEAR((double)(start - from), 10 * BIT_1M, 20);
    CHECK(peer_takes(TXD, start + (nh_time)(9.5 * BIT_1M), BIT_1M, 8, &second) == 0xa3);
    CHECK_NEAR((double)(second - start), 10 * BIT_1M, 20);
    CHECK(bench_drives(b, TXD) == NH_HIGH);
    set(USART1_ + CR1, UE); /* the pin goes back to the port */
    CHECK(bench_drives(b, TXD) == NH_Z);
}

/* RM 30.6.1: TC goes by reading SR and then writing DR, or by writing 0. */
TEST(how_tc_goes) {
    open(TE, 0, 0, 84);
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + DR, 1); /* nobody has read SR */
    CHECK(sr() & TC);
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + SR, ~(uint32_t)TC);
    CHECK(sr() == TXE);
    set(USART1_ + DR, 1);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(sr() == (TXE | TC));
    set(USART1_ + DR, 1);
    CHECK(!(sr() & TC));
}

/* RM tables 136 and 139: PCLK of 84 MHz and both ways of sampling. The first number is what the table
 * gives as "value programmed", the second the rate that comes of it. */
TEST(rates) {
    static const struct {
        double divider, baud;
        uint32_t over8;
    } rows[] = {{546.875, 9600, 0},
                {45.5625, 115226, 0},
                {91.125, 115226, OVER8},
                {5.6875, 923076, 0},
                {11.375, 923076, OVER8}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        ready();
        uint32_t mantissa = (uint32_t)rows[i].divider;
        double fraction = rows[i].divider - mantissa;
        set(USART1_ + BRR_, mantissa << 4 | (uint32_t)(fraction * (rows[i].over8 ? 8 : 16)));
        set(USART1_ + CR1, UE | TE | rows[i].over8);
        nh_time from = bench_now(b), start;
        double bit = 1e12 / rows[i].baud;
        set(USART1_ + DR, 0x5a);
        run_for((nh_time)(21 * bit));
        CHECK(peer_takes(TXD, from, bit, 8, &start) == 0x5a);
        nh_time end = edge_of(TXD, true, start + (nh_time)(7.5 * bit)); /* bit 7 is 0 */
        CHECK_NEAR((double)(end - start), 9 * bit, bit * 1e-4);
    }
    ready();
    set(USART1_ + BRR_, 15);
    set(USART1_ + CR1, UE | TE);
    expect_fault("too small");
}

/* RM table 147 and figure 298: lengths, parity, two stop bits */
TEST(formats) {
    static const struct {
        uint32_t cr1, cr2, word;
        int bits, shown;
    } rows[] = {
        {0, 0, 0x135, 8, 0x35},       {M, 0, 0x135, 9, 0x135},     {PCE, 0, 0x35, 8, 0x35},
        {PCE | PS, 0, 0x35, 8, 0xb5}, {M | PCE, 0, 0x35, 9, 0x35}, {M | PCE | PS, 0, 0x35, 9, 0x135},
        {0, 2 << 12, 0x35, 8, 0x35},
    };
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        open(TE | RE | rows[i].cr1, rows[i].cr2, 0, 84);
        int bits = rows[i].bits, stop = rows[i].cr2 ? 2 : 1;
        nh_time from = bench_now(b), start, second;
        set(USART1_ + DR, rows[i].word);
        run_for((nh_time)((bits + 4) * BIT_1M));
        set(USART1_ + DR, rows[i].word);
        run_for((nh_time)(30 * BIT_1M));
        CHECK(peer_takes(TXD, from, BIT_1M, bits, &start) == rows[i].shown);
        CHECK(peer_takes(TXD, start + (nh_time)((bits + 1.5) * BIT_1M), BIT_1M, bits, &second) == rows[i].shown);
        CHECK_NEAR((double)(second - start), (bits + 1 + stop) * BIT_1M, 20);
        /* and back: RM 30.6.2, the parity is read with the character */
        peer_sends((uint32_t)rows[i].shown, bits, BIT_1M);
        run_for((nh_time)BIT_1M);
        CHECK((sr() & (RXNE | PE | FE | NF)) == RXNE);
        CHECK(get(USART1_ + DR) == (uint32_t)rows[i].shown);
        if (rows[i].cr1 & PCE) {
            peer_sends((uint32_t)rows[i].shown ^ 1, bits, BIT_1M);
            run_for((nh_time)BIT_1M);
            CHECK((sr() & (RXNE | PE)) == (RXNE | PE));
            get(USART1_ + DR);
            CHECK(!(sr() & (RXNE | PE)));
        }
    }
}

/* RM table 142 gives 3.75 % for 8 bits, a whole mantissa and three samples; 10 bits, so that the middle
 * of the stop bit is 9.5 bits away. */
TEST(clocks_that_differ) {
    for (int percent = -37; percent <= 37; percent += 2) {
        open(TE | RE, 0, 0, 0x100);
        double bit = 256 * CLOCK * (1 + percent / 1000.);
        for (uint32_t k = 0; k < 24; k++) {
            peer_sends(k * 0x4d & 0xff, 8, bit);
            run_for((nh_time)(bit / 2)); /* the end by the receiver's clock */
            CHECK((sr() & (RXNE | FE | ORE)) == RXNE);
            CHECK(get(USART1_ + DR) == (k * 0x4d & 0xff));
        }
    }
    open(TE | RE, 0, 0, 0x100);
    peer_sends(0, 8, 256 * CLOCK * 1.08);
    CHECK(sr() & FE);
}

/* RM 30.3.3: a break is a character without its stop bit. A short dip is no start bit. */
TEST(errors_of_the_line) {
    open(RE, 0, 0, 84);
    bench_wire(b, RXD, NH_LOW);
    run_for((nh_time)(20 * BIT_1M));
    CHECK((sr() & (FE | RXNE)) == (FE | RXNE));
    CHECK(get(USART1_ + DR) == 0);
    CHECK(!(sr() & (FE | RXNE)));
    bench_wire(b, RXD, NH_HIGH);
    run_for((nh_time)(3 * BIT_1M));
    bench_wire(b, RXD, NH_LOW);
    run_for((nh_time)(0.3 * BIT_1M));
    bench_wire(b, RXD, NH_HIGH);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(!(sr() & (RXNE | NF)));
}

/* RM 30.3.3: the older character stays, and only SR and then DR clear the flag. */
TEST(overrun) {
    open(RE, 0, 0, 84);
    peer_sends(0x11, 8, BIT_1M);
    CHECK(sr() & RXNE);
    peer_sends(0x22, 8, BIT_1M);
    CHECK(get(USART1_ + DR) == 0x11); /* SR had not shown it yet */
    CHECK((sr() & (ORE | RXNE)) == ORE);
    CHECK(get(USART1_ + DR) == 0x11);
    CHECK(!(sr() & (ORE | RXNE)));
    peer_sends(0x33, 8, BIT_1M);
    CHECK((sr() & (ORE | RXNE)) == RXNE && get(USART1_ + DR) == 0x33);
    peer_sends(0x44, 8, BIT_1M);
    set(USART1_ + SR, ~(uint32_t)RXNE); /* RM 30.6.1: it also goes by writing 0 */
    CHECK(!(sr() & RXNE));
}

/* RM table 148 */
TEST(interrupts) {
    open(RE | TE | RXNEIE, 0, 0, 84);
    enable(IRQ_USART1);
    CHECK(entered() == NO_HANDLER);
    peer_sends(0x7e, 8, BIT_1M);
    CHECK(entered() == IRQ_USART1);
    CHECK(get(USART1_ + DR) == 0x7e);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* An idle line after a character, once: 10 bits after the end of its stop bit, and here another
     * 10, see soc/usart.c */
    set_bits(USART1_ + CR1, IDLEIE);
    peer_sends(0x01, 8, BIT_1M);
    nh_time end = bench_now(b);
    CHECK(entered() == IRQ_USART1);
    CHECK(get(USART1_ + DR) == 1);
    leave();
    CHECK(entered() == NO_HANDLER);
    run_to(end + (nh_time)(19.9 * BIT_1M));
    CHECK(entered() == NO_HANDLER);
    run_to(end + (nh_time)(20.1 * BIT_1M));
    CHECK(entered() == IRQ_USART1 && sr() & IDLE);
    get(USART1_ + DR);
    CHECK(!(sr() & IDLE));
    leave();
    run_for((nh_time)(50 * BIT_1M));
    CHECK(entered() == NO_HANDLER);
    /* Sending by interrupts */
    set_bits(USART1_ + CR1, TXEIE);
    CHECK(entered() == IRQ_USART1);
    CHECK(sr() & TXE);
    set(USART1_ + DR, 0x31);
    clear_bits(USART1_ + CR1, TXEIE);
    set_bits(USART1_ + CR1, TCIE);
    leave();
    CHECK(entered() == NO_HANDLER);
    run_for((nh_time)(10.1 * BIT_1M));
    CHECK(entered() == IRQ_USART1 && sr() & TC);
    set(USART1_ + SR, ~(uint32_t)TC);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RM 30.3.10: the pin is let go while nothing is sent, and hears what the chip sends itself. */
TEST(one_wire) {
    ready();
    bench_pull_up(b, TXD);
    set(OTYPER(A), BIT(9));
    set(USART1_ + BRR_, 84);
    set(USART1_ + CR3, HDSEL);
    set(USART1_ + CR1, UE | TE | RE);
    CHECK(bench_drives(b, TXD) == NH_Z);
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + DR, 0x5c);
    CHECK(bench_drives(b, TXD) == NH_LOW);
    run_for((nh_time)(10.1 * BIT_1M));
    CHECK(bench_drives(b, TXD) == NH_Z);
    CHECK((sr() & (RXNE | TC)) == (RXNE | TC) && get(USART1_ + DR) == 0x5c);
    peer_levels(TXD, 0xa1 << 1 | 1 << 9, 10, BIT_1M);
    bench_wire(b, TXD, NH_Z);
    CHECK(get(USART1_ + DR) == 0xa1);
    peer_sends(0x44, 8, BIT_1M); /* the other pin is not used */
    CHECK(!(sr() & RXNE));
}

/* RM 30.3.14 */
TEST(flow_control) {
    open(TE | RE, 0, CTSE | RTSE, 84);
    run_for((nh_time)(12 * BIT_1M));
    CHECK(!(sr() & CTS));
    CHECK(bench_drives(b, RTSD) == NH_LOW);
    set(USART1_ + DR, 0x12);
    run_for((nh_time)(2 * BIT_1M));
    set(USART1_ + DR, 0x34);
    bench_wire(b, CTSD, NH_HIGH);
    run_for((nh_time)(20 * BIT_1M));
    CHECK((sr() & (CTS | TXE | TC)) == CTS);
    nh_time from = bench_now(b), start;
    bench_wire(b, CTSD, NH_LOW);
    run_for((nh_time)(11 * BIT_1M));
    CHECK(peer_takes(TXD, from, BIT_1M, 8, &start) == 0x34);
    CHECK(start == from);
    set(USART1_ + SR, ~(uint32_t)CTS);
    CHECK(!(sr() & CTS));
    peer_sends(0x77, 8, BIT_1M);
    CHECK(bench_drives(b, RTSD) == NH_HIGH);
    CHECK(get(USART1_ + DR) == 0x77);
    CHECK(bench_drives(b, RTSD) == NH_LOW);
}

/* RM 30.3.2: ten bits low, or eleven, then the stop bits */
TEST(breaks) {
    for (uint32_t nine = 0; nine < 2; nine++) {
        open(TE | nine * M, 0, 0, 84);
        run_for((nh_time)(12 * BIT_1M));
        set(USART1_ + DR, 0x1ff);
        run_for((nh_time)(2 * BIT_1M));
        set_bits(USART1_ + CR1, SBK);
        set(USART1_ + DR, 0x1ff);
        nh_time from = bench_now(b);
        run_for((nh_time)(13 * BIT_1M));
        CHECK(get(USART1_ + CR1) & SBK);
        run_for((nh_time)(20 * BIT_1M));
        CHECK(!(get(USART1_ + CR1) & SBK));
        nh_time low = edge_of(TXD, false, from), high = edge_of(TXD, true, low), next = edge_of(TXD, false, high);
        CHECK_NEAR((double)(high - low), (10 + nine) * BIT_1M, 20);
        CHECK_NEAR((double)(next - high), BIT_1M, 20);
    }
}

/* RM 30.3.8: a receiver that sees breaks. ChibiOS switches it on for every serial port. */
TEST(lin) {
    enum { LINEN = 1 << 14, LBDIE = 1 << 6, LBD = 1 << 8 };
    open(TE | RE, LINEN | LBDIE, 0, 84);
    CHECK(get(USART1_ + CR2) == (LINEN | LBDIE));
    enable(IRQ_USART1);
    peer_sends(0x55, 8, BIT_1M);
    CHECK(get(USART1_ + DR) == 0x55 && !(sr() & LBD));
    peer_sends(0, 8, BIT_1M); /* nine bits are no break */
    CHECK(get(USART1_ + DR) == 0 && !(sr() & (LBD | FE)) && entered() == NO_HANDLER);
    bench_wire(b, RXD, NH_LOW);
    run_for((nh_time)(13 * BIT_1M));
    bench_wire(b, RXD, NH_HIGH);
    run_for((nh_time)(2 * BIT_1M));
    CHECK((sr() & (LBD | FE)) == (LBD | FE) && entered() == IRQ_USART1);
    get(USART1_ + DR);
    set(USART1_ + SR, ~(uint32_t)LBD);
    CHECK(!(sr() & (LBD | FE)));
    leave();
    peer_sends(0x33, 8, BIT_1M);
    CHECK(get(USART1_ + DR) == 0x33);
    CHECK(entered() == NO_HANDLER);
    no_fault();
    /* OVER8 is held at 0. */
    set_bits(USART1_ + CR1, 1 << 15);
    CHECK(!(get(USART1_ + CR1) & 1 << 15));
    set(USART1_ + CR2, LINEN | 2 << 12);
    expect_fault("USART1 has LINEN along with two stop bits");
    set(USART1_ + CR2, LINEN);
    set_bits(USART1_ + CR1, SBK);
    expect_fault("a break of 13 bits");
}

/* What the manual forbids and what the model leaves out */
TEST(misuse) {
    open(TE | RE, 0, 0, 84);
    set(USART1_ + DR, 1);
    set(USART1_ + DR, 2);
    expect_fault("a character is lost");
    run_for((nh_time)(12 * BIT_1M));
    set(USART1_ + BRR_, 42);
    expect_fault("USART1_BRR changes while");
    set(USART1_ + CR1, 0);
    expect_fault("USART1_CR1 changes while");
    set(USART1_ + DR, 1);
    expect_fault("while the transmitter is off");
    /* RM 30.6.5 to 30.6.7: details of LIN, the clock and smart cards, all of them off */
    set(USART1_ + CR2, 0x760);
    set(USART1_ + CR3, 0x14);
    set(USART1_ + CR3 + 4, 0x1234);
    CHECK(get(USART1_ + CR2) == 0x760 && get(USART1_ + CR3) == 0x14 && get(USART1_ + CR3 + 4) == 0x1234);
    no_fault();
    set(USART1_ + CR2, 1 << 11);
    expect_fault("a clock of a serial port (CLKEN in USART_CR2) is not modelled");
    set(USART1_ + CR3, 1 << 1);
    expect_fault("smart cards and IrDA");
    set(USART1_ + 0x1c, 1);
    expect_fault("no such register");
}

/* All ports at once, each with its own rate, on pins of their own */
TEST(together) {
    static const struct {
        uint32_t base;
        int tx, rx;
        double clock;
    } ports[] = {{USART1_, PIN_PA9, PIN_PA10, 84e6},     {0x40004400, PIN_PA2, PIN_PA3, 42e6},
                 {0x40004800, PIN_PB10, PIN_PB11, 42e6}, {0x40004c00, PIN_PC10, PIN_PC11, 42e6},
                 {0x40005000, PIN_PC12, PIN_PD2, 42e6},  {0x40011400, PIN_PC6, PIN_PC7, 84e6}};
    ready();
    set_bits(RCC_APB1ENR, 15 << 17);
    set_bits(RCC_APB2ENR, BIT(5));
    pin_function(A, 2, 7);
    pin_function(A, 3, 7);
    pin_function(B, 10, 7);
    pin_function(B, 11, 7);
    pin_function(C, 10, 8);
    pin_function(C, 11, 8);
    pin_function(C, 12, 8);
    pin_function(D, 2, 8);
    pin_function(C, 6, 8);
    pin_function(C, 7, 8);
    for (uint32_t i = 0; i < 6; i++) {
        bench_wire(b, ports[i].rx, NH_HIGH);
        set(ports[i].base + BRR_, 84 + 37 * i);
        set(ports[i].base + CR1, UE | TE | RE);
        set(ports[i].base + DR, 0x41 + i);
    }
    nh_time from = bench_now(b);
    run_for(400 * NH_US);
    for (uint32_t i = 0; i < 6; i++) {
        double bit = (84 + 37 * i) * 1e12 / ports[i].clock;
        nh_time start;
        CHECK(peer_takes(ports[i].tx, from, bit, 8, &start) == (int)(0x41 + i));
        peer_levels(ports[i].rx, (0x61 + i) << 1 | 1 << 9, 10, bit);
        run_for((nh_time)bit);
        CHECK(get(ports[i].base + SR) & RXNE);
        CHECK(get(ports[i].base + DR) == 0x61 + i);
    }
}

int main(void) {
    RUN(sending);
    RUN(how_tc_goes);
    RUN(rates);
    RUN(formats);
    RUN(clocks_that_differ);
    RUN(errors_of_the_line);
    RUN(overrun);
    RUN(interrupts);
    RUN(one_wire);
    RUN(flow_control);
    RUN(breaks);
    RUN(lin);
    RUN(misuse);
    RUN(together);
    return verdict();
}
