/* spi.c - SPI against a target that only knows the levels of its four wires. DS 12.3. */
#include "rig.h"

#include <string.h>

#define SPI0_ 0x40080000u
enum { CR0 = 0, CR1 = 4, DR = 8, SR = 0xc, CPSR = 0x10, IMSC = 0x14, RIS = 0x18, MIS = 0x1c, ICR = 0x20 };
enum { SPO = 64, SPH = 128, LBM = 1, SSE = 2, MS = 4 };
enum { TFE = 1, TNF = 2, RNE = 4, RFF = 8, BSY = 16 };
enum { ROR = 1, RT = 2, RX = 4, TX = 8 };
enum { IRQ_SPI0 = 31, F_SPI = 1, IE = 0x40 };
enum { MISO = PIN_GPIO16, NSS = PIN_GPIO17, SCK = PIN_GPIO18, MOSI = PIN_GPIO19 };

/* --------------------------------------------------------------- the target */

/* The first or the second edge of SCK after it was at rest reads, the other one changes MISO; without SPH the
 * first bit is there from the select on. */
static struct {
    bool spo, sph;
    int bits;
    uint32_t answer[8], heard[16];
    int frame, bit, edges, selects;
    uint32_t in;
    nh_time first, last, low, high;
} t;

static void put(void *level) {
    bench_wire(b, MISO, level ? NH_HIGH : NH_LOW);
}
static void show(void) {
    if (t.bit < t.bits)
        at(bench_now(b), put, (void *)(uintptr_t)(t.answer[t.frame & 7] >> (t.bits - 1 - t.bit) & 1));
}
static void target(int pin, bool high) {
    if (pin == NSS && !high) {
        t.selects++;
        t.low = bench_now(b);
        if (!t.sph)
            show();
    } else if (pin == NSS) {
        CHECK(t.bit == 0);
        t.high = bench_now(b);
    }
    if (pin != SCK)
        return;
    if (!t.edges++)
        t.first = bench_now(b);
    t.last = bench_now(b);
    if ((high != t.spo) == t.sph) {
        show();
        return;
    }
    t.in = t.in << 1 | bench_level(b, MOSI);
    if (++t.bit == t.bits) {
        t.heard[t.frame++ & 15] = t.in;
        t.bit = 0;
        t.in = 0;
    }
}

static void pins(void) {
    for (uint32_t n = 16; n < 20; n++) {
        set(PADS_GPIO(n), IE);
        set(IO_CTRL(n), F_SPI);
    }
}
/* SCK is 150 MHz / divider / (1 + rate). */
static void ready(int mode, int bits, uint32_t divider, uint32_t rate) {
    rig_start();
    rig_ram(); /* moving the state for each of so many edges takes a minute */
    rig_fast();
    unreset(BIT(6) | BIT(9) | BIT(18));
    memset(&t, 0, sizeof t);
    t.spo = mode >> 1;
    t.sph = mode & 1;
    t.bits = bits;
    for (uint32_t i = 0; i < 8; i++)
        t.answer[i] = (0xb5c3 ^ 0x1111 * i) & (BIT(bits) - 1);
    set(SPI0_ + CPSR, divider);
    set(SPI0_ + CR0, rate << 8 | (t.sph ? SPH : 0) | (t.spo ? SPO : 0) | (uint32_t)(bits - 1));
    pins();
    CHECK(bench_level(b, SCK) == t.spo && bench_level(b, NSS));
    watch(target);
    set(SPI0_ + CR1, SSE);
    run_for(NH_US);
    CHECK(get(SPI0_ + SR) == (TFE | TNF));
}

#define CLOCK (1e12 / 150e6)

/* All modes and lengths; words of which more bits are written than are sent */
TEST(frames) {
    for (int mode = 0; mode < 4; mode++) {
        for (int bits = 4; bits <= 16; bits++) {
            ready(mode, bits, 2, 9);
            for (uint32_t i = 0; i < 5; i++)
                set(SPI0_ + DR, 0x9a5b >> i);
            CHECK(get(SPI0_ + SR) & BSY);
            CHECK(wait_bits(SPI0_ + SR, BSY, 0, 100 * NH_US));
            CHECK(t.frame == 5 && t.edges == 10 * bits);
            /* DS 12.3.4.10 and 12.3.4.11: with SPH = 0 the select line goes up between words. */
            CHECK(t.selects == (t.sph ? 1 : 5) && bench_level(b, NSS));
            for (uint32_t i = 0; i < 5; i++) {
                CHECK(t.heard[i] == (0x9a5b >> i & (BIT(bits) - 1)));
                CHECK(get(SPI0_ + DR) == t.answer[i]);
            }
            CHECK(get(SPI0_ + SR) == (TFE | TNF));
        }
    }
}

/* DS 12.3.4.6.1: clk_peri / (CPSDVSR * (1 + SCR)). DS 12.3.4.10: the select line falls a period before the first
 * edge that reads, and rises one after the last. */
TEST(rates) {
    static const uint32_t set_to[][2] = {{2, 0}, {2, 1}, {4, 0}, {10, 6}, {254, 0}, {2, 255}};
    for (int i = 0; i < 6; i++) {
        double period = set_to[i][0] * (1 + set_to[i][1]) * CLOCK;
        for (int mode = 0; mode < 2; mode++) {
            ready(mode, 8, set_to[i][0], set_to[i][1]);
            set(SPI0_ + DR, 0x12);
            CHECK(wait_bits(SPI0_ + SR, BSY, 0, (nh_time)(20 * period)));
            CHECK(t.frame == 1 && t.heard[0] == 0x12);
            CHECK_NEAR((double)(t.last - t.first), 7.5 * period, 100);
            CHECK_NEAR((double)(t.first - t.low), (mode ? 0.5 : 1) * period, 100);
            CHECK_NEAR((double)(t.high - t.last), (mode ? 1 : 0.5) * period, 100);
        }
        /* Without a break as long as there is something to send */
        ready(1, 8, set_to[i][0], set_to[i][1]);
        for (int n = 0; n < 8; n++)
            set(SPI0_ + DR, 0x12);
        CHECK(wait_bits(SPI0_ + SR, BSY, 0, (nh_time)(80 * period)));
        CHECK_NEAR((double)(t.last - t.first), 63.5 * period, 100);
    }
}

/* DS 12.3.4.14 and the registers: levels of four words, words that are lost, and one that nobody fetches */
TEST(interrupts) {
    ready(1, 8, 2, 14); /* 5 MHz */
    set(SPI0_ + CR1, 0);
    CHECK(get(SPI0_ + RIS) == TX);
    for (int n = 0; n < 8; n++) /* before it is switched on */
        set(SPI0_ + DR, 0x40 + (uint32_t)n);
    CHECK(get(SPI0_ + SR) == BSY && get(SPI0_ + RIS) == 0);
    enable(IRQ_SPI0);
    set(SPI0_ + IMSC, TX);
    set(SPI0_ + CR1, SSE);
    run_for(4 * 1600 * NH_NS);
    CHECK(entered() == IRQ_SPI0 && get(SPI0_ + MIS) == TX);
    set(SPI0_ + IMSC, RX | RT | ROR);
    leave();
    run_for(NH_US);
    CHECK(entered() == IRQ_SPI0 && get(SPI0_ + MIS) == RX);
    run_for(10 * NH_US);
    CHECK(get(SPI0_ + SR) == (TFE | TNF | RNE | RFF));
    set(SPI0_ + DR, 9);
    run_for(5 * NH_US);
    CHECK(get(SPI0_ + MIS) == (RX | ROR));
    set(SPI0_ + ICR, ROR);
    for (int n = 0; n < 7; n++)
        CHECK(get(SPI0_ + DR) == t.answer[n]);
    CHECK(get(SPI0_ + MIS) == 0);
    run_for(32 * 200 * NH_NS - 100 * NH_NS);
    CHECK(get(SPI0_ + MIS) == 0);
    run_for(200 * NH_NS);
    CHECK(get(SPI0_ + MIS) == RT); /* 32 bits after the last read */
    CHECK(get(SPI0_ + DR) == t.answer[7] && get(SPI0_ + RIS) == TX);
    leave();
}

/* LBM, and a port of which no pin has the clock */
TEST(inside) {
    ready(0, 16, 2, 0);
    set(SPI0_ + CR1, SSE | LBM);
    set(SPI0_ + DR, 0xbeef);
    CHECK(wait_bits(SPI0_ + SR, BSY, 0, NH_US));
    CHECK(get(SPI0_ + DR) == 0xbeef);
    set(IO_CTRL(18), 31);
    set(SPI0_ + DR, 0x1234);
    CHECK(wait_bits(SPI0_ + SR, BSY, 0, NH_US));
    CHECK(get(SPI0_ + DR) == 0x1234);
    set(SPI0_ + CR1, SSE);
    set(SPI0_ + DR, 0x1234);
    CHECK(wait_bits(SPI0_ + SR, BSY, 0, NH_US));
    CHECK(get(SPI0_ + DR) == 0);
}

TEST(says_what_is_wrong) {
    ready(0, 8, 2, 0);
    get(SPI0_ + DR);
    expect_fault("while nothing has come");
    set(SPI0_ + CR1, 0);
    for (int n = 0; n < 9; n++)
        set(SPI0_ + DR, 1);
    expect_fault("no room (TNF = 0)");
    set(SPI0_ + CPSR, 1);
    set(SPI0_ + CR1, SSE);
    expect_fault("SSPCPSR = 0");
    ready(0, 8, 2, 0);
    set(SPI0_ + CR1, MS);
    expect_fault("clocked by others");
    set(SPI0_ + CR0, 0x17);
    expect_fault("Texas Instruments");
    set(SPI0_ + CR0, 7);
    set(SPI0_ + CR1, SSE);
    set(SPI0_ + DR, 1);
    set(SPI0_ + CPSR, 4);
    expect_fault("while a word is on its way");
}

int main(void) {
    RUN(frames);
    RUN(rates);
    RUN(interrupts);
    RUN(inside);
    RUN(says_what_is_wrong);
    return verdict();
}
