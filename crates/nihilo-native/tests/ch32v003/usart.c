/* usart.c - USART1 against a peer with a clock of its own. RM chapter 12. */
#include "rig.h"

#include <stdio.h>

enum { PE = 1, FE = 2, NE = 4, ORE = 8, IDLE = 16, RXNE = 32, TC = 64, TXE = 128 };
enum { SBK = 1, RE = 4, TE = 8, PS = 1 << 9, PCE = 1 << 10, M9 = 1 << 12, UE = 1 << 13 };
enum { TXD = PIN_PD5, RXD = PIN_PD6 };

/* ------------------------------------------------------------- the peer */

/* Reads the level of a pin at some time out of its changes. */
static bool level_at(int pin, nh_time t) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges);
    bool level = false;
    for (int i = 0; i < n && edges[i].at <= t; i++)
        if (edges[i].pin == pin)
            level = edges[i].high;
    return level;
}

/* Takes a frame that starts at the first falling edge after `from`. Returns its
 * data bits, or -1 if the stop bit is missing. */
static int peer_takes(nh_time from, double bit, int bits, nh_time *start) {
    *start = edge_of(TXD, false, from, 0);
    CHECK(*start != NH_NEVER);
    int word = 0;
    for (int i = 0; i < bits; i++)
        word |= level_at(TXD, *start + (nh_time)((i + 1.5) * bit)) << i;
    return level_at(TXD, *start + (nh_time)((bits + 1.25) * bit)) ? word : -1; /* it may be half a bit long */
}

/* Sends levels, the lowest bit first. */
static void peer_sends_levels(uint32_t levels, int n, double bit) {
    nh_time start = bench_now(b);
    for (int i = 0; i < n; i++) {
        run_to(start + (nh_time)(i * bit));
        bench_wire(b, RXD, levels >> i & 1 ? NH_HIGH : NH_LOW);
    }
    run_to(start + (nh_time)(n * bit));
}

/* One start bit, the word, one stop bit */
static void peer_sends(uint32_t word, int bits, double bit) {
    peer_sends_levels(word << 1 | 1u << (bits + 1), bits + 2, bit);
}

/* ------------------------------------------------------------- the program */

static void fast_clock(void) {
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, 1 | 16 << 3 | 1 << 24);
    run_for(NH_MS);
    set(RCC_CFGR0, 2);
    run_for(NH_MS);
}

static void start(uint32_t brr, uint32_t ctlr1) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_PORT_D | ON_USART | ON_AFIO);
    set(PORT_D + CFGLR, 0x44b44444);
    bench_wire(b, RXD, NH_HIGH);
    set(USART_BRR, brr);
    set(USART_CTLR1, UE | ctlr1);
}

static int count_ones(uint32_t v) {
    return v ? (int)(v & 1) + count_ones(v >> 1) : 0;
}

/* ----------------------------------------------------------------- sending */

/* All formats of RM table 12-2. HCLK is 8 MHz, so BRR = 100 gives 80 kBd. */
TEST(formats) {
    static const uint32_t formats[] = {0, PCE, PCE | PS, M9, M9 | PCE, M9 | PCE | PS};
    for (int f = 0; f < 6; f++) {
        start(100, TE | formats[f]);
        double bit = 12.5 * NH_US;
        int bits = formats[f] & M9 ? 9 : 8, payload = formats[f] & PCE ? bits - 1 : bits;
        run_for(2 * NH_MS); /* the idle frame after TE */
        for (uint32_t value = 0; value < 1u << payload; value += f < 3 ? 1 : 7) {
            CHECK((get(USART_STATR) & (TXE | TC)) == (TXE | TC));
            nh_time from = bench_now(b), at;
            /* The place of the parity bit holds what does not count. */
            set(USART_DATAR, value | (formats[f] & PCE ? (value & 1) << payload : 0));
            CHECK(!(get(USART_STATR) & TC));
            run_for((nh_time)((bits + 2) * bit) - NH_NS);
            CHECK(!(get(USART_STATR) & TC));
            run_for(NH_NS);
            CHECK(get(USART_STATR) & TC);
            int word = peer_takes(from, bit, bits, &at);
            CHECK(at == from && word >= 0 && (word & ((1 << payload) - 1)) == (int)value);
            if (formats[f] & PCE)
                CHECK(count_ones((uint32_t)word) % 2 == (formats[f] & PS ? 1 : 0));
        }
        rig_end();
    }
}

/* RM 12.10.5: 1, 0.5, 2 and 1.5 stop bits between two frames */
TEST(stop_bits) {
    static const double stops[] = {1, 0.5, 2, 1.5};
    for (uint32_t s = 0; s < 4; s++) {
        start(100, TE);
        set(USART_CTLR2, s << 12);
        run_for(NH_MS);
        nh_time from = bench_now(b);
        set(USART_DATAR, 0x55);
        CHECK(get(USART_STATR) & TXE); /* it is on its way, and the next may come */
        set(USART_DATAR, 0x0f);
        CHECK(!(get(USART_STATR) & TXE));
        run_for(NH_MS);
        nh_time first, second;
        CHECK(peer_takes(from, 12.5 * NH_US, 8, &first) == 0x55);
        CHECK(peer_takes(first + 110 * NH_US, 12.5 * NH_US, 8, &second) == 0x0f);
        CHECK_TIME(second - first, (9 + stops[s]) * 12.5 * NH_US, 1);
        rig_end();
    }
}

/* 115200 Bd from 48 MHz, and at the edges of the tolerance of the clock */
TEST(baud_rate) {
    static const double errors[] = {0, -0.022, 0.022};
    for (int i = 0; i < 3; i++) {
        rig_start(NULL);
        bench_stimulus(b, STIM_CLOCK_ERROR, errors[i]);
        fast_clock();
        set(RCC_APB2PCENR, ON_PORT_D | ON_USART);
        set(PORT_D + CFGLR, 0x44b44444);
        set(USART_BRR, 417); /* 26 + 1/16 */
        set(USART_CTLR1, UE | TE);
        run_for(NH_MS);
        nh_time from = bench_now(b);
        set(USART_DATAR, 0x55);
        run_for(NH_MS);
        /* From the end of the start bit to the beginning of the stop bit */
        double baud = 8.0 * NH_S / (double)(edge_of(TXD, true, from, 4) - edge_of(TXD, true, from, 0));
        CHECK_NEAR(baud, 48e6 / 417 * (1 + errors[i]), 1);
        CHECK_NEAR(baud, 115200, 115200 * 0.0231);
        rig_end();
    }
}

TEST(idle_frame_and_break) {
    start(100, TE);
    nh_time from = bench_now(b);
    set(USART_DATAR, 0);
    run_for(NH_MS);
    /* RM 12.4.2: TE sends an idle frame first. */
    CHECK_TIME(edge_of(TXD, false, from, 0) - from, 125 * NH_US, 1);
    from = bench_now(b);
    set(USART_CTLR1, UE | TE | SBK);
    run_for(NH_MS);
    CHECK_TIME(edge_of(TXD, true, from, 0) - from, 125 * NH_US, 1); /* 10 bits low */
    CHECK(!(get(USART_CTLR1) & SBK));
}

TEST(interrupts_while_sending) {
    enum { TXEIE = 1 << 7, TCIE = 1 << 6 };
    start(100, TE);
    run_for(NH_MS);
    enable(V_USART);
    CHECK(entered() < 0);
    set(USART_CTLR1, UE | TE | TXEIE);
    CHECK(entered() == V_USART);
    get(USART_STATR); /* or TC stays from before */
    set(USART_DATAR, 1);
    set(USART_DATAR, 2);
    mret();
    CHECK(entered() < 0);
    run_for(125 * NH_US);
    CHECK(entered() == V_USART);
    set(USART_CTLR1, UE | TE | TCIE);
    mret();
    CHECK(entered() < 0);
    run_for(125 * NH_US);
    CHECK(entered() == V_USART);
    /* RM 12.10.1: TC goes by a read of STATR and a write of DATAR, or by writing 0. */
    set(USART_STATR, ~(uint32_t)TC);
    mret();
    CHECK(entered() < 0 && !(get(USART_STATR) & TC));
}

/* -------------------------------------------------------------- receiving */

TEST(receives_all_formats) {
    static const uint32_t formats[] = {0, PCE, PCE | PS, M9, M9 | PCE, M9 | PCE | PS};
    for (int f = 0; f < 6; f++) {
        start(100, RE | formats[f]);
        int bits = formats[f] & M9 ? 9 : 8, payload = formats[f] & PCE ? bits - 1 : bits;
        for (uint32_t value = 0; value < 1u << payload; value += f < 3 ? 1 : 7) {
            bool odd = (count_ones(value) % 2 != 0) != ((formats[f] & PS) != 0);
            uint32_t word = value | (formats[f] & PCE ? (uint32_t)odd << payload : 0);
            for (int wrong = 0; wrong < (formats[f] & PCE ? 2 : 1); wrong++) {
                uint32_t sent = word ^ (uint32_t)wrong << payload;
                peer_sends(sent, bits, 12.5 * NH_US);
                CHECK((get(USART_STATR) & 0xf) == (wrong ? PE : 0) && (get(USART_STATR) & RXNE));
                CHECK(get(USART_DATAR) == sent && (get(USART_STATR) & 0x2f) == 0);
            }
        }
        rig_end();
    }
}

/* The peer's clock may be off by a few percent, but not by as much as you like. */
TEST(baud_rates_that_differ) {
    for (int percent = -8; percent <= 8; percent++) {
        start(417, RE);
        double bit = 417 * 125.0 * NH_NS * (1 + percent / 100.0);
        int wrong = 0;
        for (uint32_t value = 0; value < 256; value += 5) {
            peer_sends(value, 8, bit);
            wrong += (get(USART_STATR) & (FE | NE)) || get(USART_DATAR) != value;
            run_for(NH_MS);
        }
        CHECK(percent < -6 || percent > 6 ? wrong > 0 : percent < -4 || percent > 4 || wrong == 0);
        rig_end();
    }
}

TEST(errors) {
    start(100, RE);
    double bit = 12.5 * NH_US;
    peer_sends_levels(0x41 << 1, 10, bit); /* no stop bit */
    CHECK((get(USART_STATR) & (FE | RXNE | NE)) == (FE | RXNE) && get(USART_DATAR) == 0x41);
    CHECK(!(get(USART_STATR) & FE));
    bench_wire(b, RXD, NH_HIGH);
    run_for(NH_MS);
    /* Two bytes and nobody has read the first one: the second is lost. */
    peer_sends(0x11, 8, bit);
    peer_sends(0x22, 8, bit);
    CHECK((get(USART_STATR) & (ORE | RXNE)) == (ORE | RXNE) && get(USART_DATAR) == 0x11);
    CHECK(!(get(USART_STATR) & (ORE | RXNE)));
    peer_sends(0x33, 8, bit);
    CHECK(get(USART_DATAR) == 0x33);
    /* A spike in the middle of a bit */
    nh_time begin = bench_now(b);
    bench_wire(b, RXD, NH_LOW);
    run_to(begin + (nh_time)(3.48 * bit));
    bench_wire(b, RXD, NH_HIGH);
    run_to(begin + (nh_time)(3.49 * bit));
    bench_wire(b, RXD, NH_LOW);
    run_to(begin + (nh_time)(9 * bit));
    bench_wire(b, RXD, NH_HIGH);
    run_for(NH_MS);
    CHECK((get(USART_STATR) & (NE | FE | RXNE)) == (NE | RXNE) && get(USART_DATAR) == 0);
    /* Too short for a start bit */
    bench_wire(b, RXD, NH_LOW);
    run_for((nh_time)(0.3 * bit));
    bench_wire(b, RXD, NH_HIGH);
    run_for(NH_MS);
    CHECK(!(get(USART_STATR) & (RXNE | FE | NE)));
}

TEST(idle_line) {
    enum { IDLEIE = 1 << 4 };
    start(100, RE | IDLEIE);
    enable(V_USART);
    run_for(10 * NH_MS);
    CHECK(entered() < 0); /* nothing has come yet */
    peer_sends(0x5a, 8, 12.5 * NH_US);
    get(USART_DATAR);
    run_for(100 * NH_US);
    CHECK(entered() < 0);
    run_for(100 * NH_US);
    CHECK(entered() == V_USART && (get(USART_STATR) & IDLE));
    get(USART_DATAR);
    mret();
    CHECK(!(get(USART_STATR) & IDLE) && entered() < 0);
    run_for(10 * NH_MS);
    CHECK(entered() < 0); /* once per silence */
}

TEST(interrupts_while_receiving) {
    enum { RXNEIE = 1 << 5, EIE = 1 };
    start(100, RE | RXNEIE);
    enable(V_USART);
    nh_time begin = bench_now(b);
    bench_wire(b, RXD, NH_LOW);
    run_to(begin + 113 * NH_US);
    bench_wire(b, RXD, NH_HIGH);
    run_to(begin + 118 * NH_US);
    CHECK(entered() < 0);
    run_to(begin + 119 * NH_US); /* in the middle of the stop bit */
    CHECK(entered() == V_USART);
    /* Not read, so it stays, and the next one is an overrun. */
    peer_sends(1, 8, 12.5 * NH_US);
    mret();
    CHECK(entered() == V_USART && (get(USART_STATR) & ORE));
    get(USART_DATAR);
    mret();
    CHECK(entered() < 0);
    /* Errors of their own have an enable for use with DMA only (RM 12.9). */
    set(USART_CTLR1, UE | RE);
    set(USART_CTLR3, EIE);
    peer_sends_levels(0, 10, 12.5 * NH_US);
    CHECK(entered() < 0);
}

/* RM 12.5: one wire, let go while nothing is sent; the receiver hears it. */
TEST(half_duplex) {
    enum { HDSEL = 8 };
    start(100, RE | TE);
    set(PORT_D + CFGLR, 0x44f44444);
    bench_pull_up(b, TXD);
    set(USART_CTLR3, HDSEL);
    run_for(NH_MS);
    CHECK(bench_drives(b, TXD) == NH_Z && bench_level(b, TXD));
    set(USART_DATAR, 0xa5);
    run_for(200 * NH_US);
    CHECK((get(USART_STATR) & RXNE) && get(USART_DATAR) == 0xa5);
    /* The peer answers on the same wire. */
    nh_time begin = bench_now(b);
    for (int i = 0; i < 10; i++) {
        run_to(begin + (nh_time)(i * 12.5 * NH_US));
        bench_wire(b, TXD, (0x33u << 1 | 1u << 9) >> i & 1 ? NH_Z : NH_LOW);
    }
    run_for(20 * NH_US);
    CHECK(get(USART_DATAR) == 0x33);
}

TEST(rules) {
    start(100, TE);
    run_for(NH_MS);
    set(USART_DATAR, 0x55);
    set(USART_BRR, 200);
    fault("USART_BRR changes while a frame is being sent");
    set(RCC_APB2PCENR, ON_PORT_D);
    fault("is switched off while it is sending");
    rig_end();
    rig_start(NULL);
    set(RCC_APB2PCENR, ON_USART);
    set(USART_CTLR1, UE | TE);
    fault("less than 16 clocks per bit");
}

/* Changes of the level and the ends of frames, no tick per bit or sample */
TEST(wake_ups) {
    start(100, TE | RE);
    run_for(NH_MS);
    int before = rig_wakes();
    run_for(NH_S);
    CHECK(rig_wakes() == before);
    set(USART_DATAR, 0xff);
    run_for(NH_MS);
    CHECK(rig_wakes() - before <= 3);
    before = rig_wakes();
    peer_sends(0xff, 8, 12.5 * NH_US);
    run_for(NH_MS);
    CHECK(rig_wakes() - before <= 2);
}

int main(void) {
    RUN(formats);
    RUN(stop_bits);
    RUN(baud_rate);
    RUN(idle_frame_and_break);
    RUN(interrupts_while_sending);
    RUN(receives_all_formats);
    RUN(baud_rates_that_differ);
    RUN(errors);
    RUN(idle_line);
    RUN(interrupts_while_receiving);
    RUN(half_duplex);
    RUN(rules);
    RUN(wake_ups);
    puts("ok");
}
