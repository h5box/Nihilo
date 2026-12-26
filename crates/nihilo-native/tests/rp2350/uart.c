/* uart.c - UART0 and UART1 against a peer that looks at the wire. DS 12.1. */
#include "rig.h"

enum { DR = 0, FR = 0x18, IBRD = 0x24, FBRD = 0x28, LCR_H = 0x2c, CR = 0x30, IFLS = 0x34, IMSC = 0x38, RIS = 0x3c };
enum { MIS = 0x40, ICR = 0x44 };
enum { CTS_FLAG = 1, BUSY = 8, RXFE = 16, TXFF = 32, RXFF = 64, TXFE = 128 };
enum { FEN = 16, WLEN8 = 3 << 5, PEN = 2, EPS = 4, STP2 = 8 };
enum { UARTEN = 1, TXE = 1 << 8, RXE = 1 << 9, RTSEN = 1 << 14, CTSEN = 1 << 15 };
enum { INT_RX = 16, INT_TX = 32, INT_RT = 64, INT_FE = 128, INT_PE = 256, INT_BE = 512, INT_OE = 1024 };
enum { TXD = PIN_GPIO0, RXD = PIN_GPIO1, CTSD = PIN_GPIO2, RTSD = PIN_GPIO3 };
#define BIT_1M ((double)NH_US)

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
/* A frame that starts at the first falling edge after `from`: its bits, or -1 without a stop bit */
static int peer_takes(nh_time from, int bits, nh_time *start) {
    *start = edge_of(TXD, false, from);
    CHECK(*start != NH_NEVER);
    int word = 0;
    for (int i = 0; i < bits; i++)
        word |= level_at(TXD, *start + (nh_time)((i + 1.5) * BIT_1M)) << i;
    return level_at(TXD, *start + (nh_time)((bits + 1.5) * BIT_1M)) ? word : -1;
}
static void peer_levels(uint32_t levels, int n) {
    nh_time start = bench_now(b);
    for (int i = 0; i < n; i++) {
        run_to(start + (nh_time)(i * BIT_1M));
        bench_wire(b, RXD, levels >> i & 1 ? NH_HIGH : NH_LOW);
    }
    run_to(start + (nh_time)(n * BIT_1M));
}
static void peer_sends(uint32_t byte) {
    peer_levels(byte << 1 | 1u << 9, 10);
}

/* 1 MBd, exactly */
static void open(uint32_t lcr, uint32_t cr) {
    rig_start();
    rig_fast();
    unreset(R_PINS | R_UART0);
    bench_wire(b, RXD, NH_HIGH);
    bench_wire(b, CTSD, NH_LOW);
    set(UART0_ + IBRD, UART_1M_WHOLE);
    set(UART0_ + FBRD, UART_1M_64TH);
    set(UART0_ + LCR_H, lcr);
    set(UART0_ + CR, cr | UARTEN | TXE | RXE);
    for (uint32_t pin = 0; pin < 4; pin++) {
        set(PADS_GPIO(pin), 0x40);
        set(IO_CTRL(pin), 2);
    }
    enable(IRQ_UART0);
}

TEST(sends) {
    open(WLEN8 | FEN, 0);
    CHECK((get(UART0_ + FR) & (BUSY | TXFF | TXFE | RXFE)) == (TXFE | RXFE));
    nh_time from = bench_now(b), first, second;
    set(UART0_ + DR, 0x55);
    set(UART0_ + DR, 0xa3);
    CHECK(get(UART0_ + FR) & BUSY);
    run_for((nh_time)(19.9 * BIT_1M));
    CHECK(get(UART0_ + FR) & BUSY);
    run_for((nh_time)(0.2 * BIT_1M));
    CHECK(!(get(UART0_ + FR) & BUSY));
    CHECK(peer_takes(from, 8, &first) == 0x55);
    CHECK(peer_takes(first + (nh_time)(9.5 * BIT_1M), 8, &second) == 0xa3);
    CHECK_NEAR((double)(second - first), 10 * BIT_1M, 20);
    CHECK_NEAR((double)(first - from), 0, 0.1 * BIT_1M);
}

/* DS 12.1.8, UARTCR, LBE: it hears itself, without a pin. A word is there in the middle of its stop bit, as with every
 * receiver of this kind (DS 12.1.3.2.4), and what the pin of the receiver sees does not matter. */
TEST(hears_itself) {
    enum { LBE = 1 << 7 };
    open(WLEN8 | FEN, 0);
    set(IO_CTRL(0), 31);
    set(UART0_ + CR, UARTEN | LBE | TXE | RXE);
    bench_wire(b, RXD, NH_LOW);
    set(UART0_ + DR, 0x55);
    set(UART0_ + DR, 0xa3);
    run_for((nh_time)(9.4 * BIT_1M));
    CHECK(get(UART0_ + FR) & RXFE);
    run_for((nh_time)(0.2 * BIT_1M));
    CHECK(!(get(UART0_ + FR) & RXFE) && get(UART0_ + FR) & BUSY);
    CHECK(get(UART0_ + DR) == 0x55);
    run_for((nh_time)(9.8 * BIT_1M));
    CHECK(get(UART0_ + FR) & RXFE);
    run_for((nh_time)(0.2 * BIT_1M));
    CHECK(!(get(UART0_ + FR) & RXFE) && get(UART0_ + FR) & BUSY);
    run_for((nh_time)(0.5 * BIT_1M));
    CHECK(!(get(UART0_ + FR) & BUSY));
    CHECK(get(UART0_ + DR) == 0xa3);
}

/* DS 12.1.8, UARTLCR_H: even parity and two stop bits */
TEST(sends_with_parity) {
    open(WLEN8 | FEN | PEN | EPS | STP2, 0);
    nh_time from = bench_now(b), first, second;
    set(UART0_ + DR, 0x07);
    set(UART0_ + DR, 0x03);
    run_for((nh_time)(25 * BIT_1M));
    CHECK(peer_takes(from, 9, &first) == 0x107);
    CHECK(peer_takes(first + (nh_time)(11 * BIT_1M), 9, &second) == 0x003);
    CHECK_NEAR((double)(second - first), 12 * BIT_1M, 20);
}

/* DS 12.1.6: the FIFO takes 32, besides the one that is being sent; the interrupt comes on the way down
 * through the level, here 4. */
TEST(sends_from_the_fifo) {
    open(WLEN8 | FEN, 0);
    set(UART0_ + IFLS, 0);
    set(UART0_ + IMSC, INT_TX);
    for (int i = 0; i < 33; i++) {
        CHECK(!(get(UART0_ + FR) & TXFF));
        set(UART0_ + DR, (uint32_t)i);
    }
    CHECK(get(UART0_ + FR) & TXFF);
    CHECK(entered() == NO_HANDLER);
    run_for((nh_time)(279 * BIT_1M));
    CHECK(entered() == NO_HANDLER);
    run_for((nh_time)(2 * BIT_1M));
    CHECK(entered() == IRQ_UART0);
    set(UART0_ + ICR, INT_TX);
    leave();
    CHECK(entered() == NO_HANDLER);
}

TEST(receives) {
    open(WLEN8 | FEN, 0);
    set(UART0_ + IFLS, 0);
    set(UART0_ + IMSC, INT_RX | INT_RT);
    peer_sends(0x31);
    CHECK(entered() == NO_HANDLER);
    peer_sends(0x32);
    peer_sends(0x33);
    CHECK(entered() == NO_HANDLER);
    peer_sends(0x34);
    run_for(NH_US);
    CHECK(entered() == IRQ_UART0 && get(UART0_ + MIS) == INT_RX);
    for (uint32_t i = 0; i < 4; i++)
        CHECK(get(UART0_ + DR) == 0x31 + i);
    CHECK((get(UART0_ + FR) & RXFE) && get(UART0_ + MIS) == 0);
    leave();
    /* One alone is told after 32 bits without another. */
    peer_sends(0x7f);
    run_for((nh_time)(31 * BIT_1M));
    CHECK(entered() == NO_HANDLER);
    run_for((nh_time)(2 * BIT_1M));
    CHECK(entered() == IRQ_UART0 && get(UART0_ + MIS) == INT_RT);
    CHECK(get(UART0_ + DR) == 0x7f);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* The manual of the PL011 (ARM DDI 0183, 3.3.10) lets the raw state of the timeout come only with its mask. A real
 * RP2040 counts the 32 bits from the opening of the mask on, forgets the timeout with it, and begins with the four
 * changes of the lines of a modem (uart_exact_1m_ in examples/truth/records/rp2040-exact-silicon-b2.txt). */
TEST(times_out_only_for_who_wants_it) {
    open(WLEN8 | FEN, 0);
    CHECK((get(UART0_ + RIS) & 15) == 15);
    peer_sends(0x7f);
    run_for((nh_time)(100 * BIT_1M));
    CHECK(!(get(UART0_ + RIS) & INT_RT) && !(get(UART0_ + FR) & RXFE));
    set(UART0_ + IMSC, INT_RT);
    run_for((nh_time)(31 * BIT_1M));
    CHECK(!(get(UART0_ + RIS) & INT_RT));
    run_for((nh_time)(2 * BIT_1M));
    CHECK(get(UART0_ + RIS) & INT_RT);
    set(UART0_ + IMSC, 0);
    CHECK(!(get(UART0_ + RIS) & INT_RT) && get(UART0_ + DR) == 0x7f);
    set(UART0_ + IMSC, INT_RT);
    run_for((nh_time)(100 * BIT_1M));
    CHECK(!(get(UART0_ + RIS) & INT_RT));
}

/* DS 12.1.3.2.4: errors stand beside the word that has them, an overrun beside the next that fits. */
/* DS 9.11.1, INOVER: with 3 the unit gets a 1, whatever the pad does. */
TEST(hears_nothing) {
    open(WLEN8 | FEN, 0);
    set(IO_CTRL(1), 2 | 3 << 16);
    peer_sends(0x55);
    run_for(50 * NH_US);
    CHECK(get(UART0_ + FR) & RXFE);
    set(IO_CTRL(1), 2);
    peer_sends(0x56);
    CHECK(get(UART0_ + DR) == 0x56 && get(UART0_ + FR) & RXFE);
    /* What is not modelled is told. */
    set(IO_CTRL(1), 2 | 1 << 16);
    expect_fault("an override of GPIO1");
}

TEST(tells_errors) {
    open(WLEN8 | FEN, 0);
    peer_levels(0x41 << 1, 10); /* no stop bit */
    bench_wire(b, RXD, NH_HIGH);
    run_for(20 * NH_US);
    CHECK(get(UART0_ + DR) == (BIT(8) | 0x41));
    CHECK(get(UART0_ + RIS) & INT_FE);
    for (uint32_t i = 0; i < 33; i++)
        peer_sends(i);
    run_for(NH_US);
    CHECK((get(UART0_ + FR) & RXFF) && (get(UART0_ + RIS) & INT_OE));
    CHECK(get(UART0_ + DR) == 0);
    peer_sends(0x5a);
    run_for(NH_US);
    for (uint32_t i = 1; i < 32; i++)
        CHECK(get(UART0_ + DR) == i);
    CHECK(get(UART0_ + DR) == (BIT(11) | 0x5a));
}

/* DS 12.1.4 */
TEST(control_lines) {
    open(WLEN8 | FEN, CTSEN | RTSEN);
    set(UART0_ + IFLS, 0);
    CHECK(bench_drives(b, RTSD) == NH_LOW);
    bench_wire(b, CTSD, NH_HIGH);
    CHECK(!(get(UART0_ + FR) & CTS_FLAG));
    set(UART0_ + DR, 'x');
    nh_time from = bench_now(b);
    run_for(30 * NH_US);
    CHECK(edge_of(TXD, false, from) == NH_NEVER);
    bench_wire(b, CTSD, NH_LOW);
    run_for(20 * NH_US);
    nh_time start;
    CHECK(peer_takes(from, 8, &start) == 'x' && start >= from + 30 * NH_US);
    for (uint32_t i = 0; i < 4; i++)
        peer_sends(i);
    run_for(NH_US);
    CHECK(bench_drives(b, RTSD) == NH_HIGH);
    get(UART0_ + DR);
    CHECK(bench_drives(b, RTSD) == NH_LOW);
}

int main(void) {
    RUN(sends);
    RUN(hears_itself);
    RUN(sends_with_parity);
    RUN(sends_from_the_fifo);
    RUN(receives);
    RUN(times_out_only_for_who_wants_it);
    RUN(hears_nothing);
    RUN(tells_errors);
    RUN(control_lines);
    return verdict();
}
