/* spi.c - SPI against a target that only knows the levels of its four wires. RM chapter 28. */
#include "rig.h"

#include <string.h>

#define SPI1_ 0x40013000u
#define SPI2_ 0x40003800u
enum { CR1 = 0, CR2 = 4, SR = 8, DR = 0xc, CRCPR = 0x10, I2SCFGR = 0x1c };
enum { CPHA = 1, CPOL = 2, MSTR = 4, SPE = 64, LSBFIRST = 128, SSI = 256, SSM = 512 };
enum { SSOE = 4, ERRIE = 32, RXNEIE = 64, TXEIE = 128, DFF = 1 << 11 };
enum { RXNE = 1, TXE = 2, MODF = 32, OVR = 64, BSY = 128 };
enum { IRQ_SPI1 = 35 };
enum { SCK = PIN_PA5, MISO = PIN_PA6, MOSI = PIN_PA7, NSS = PIN_PA4 };

/* --------------------------------------------------------------- the target */

/* Written after figure 612: the first or the second edge of SCK after it was at rest reads, the other
 * one changes MISO; without CPHA the first bit is there from the select on. */
static struct {
    int mode, bits;
    uint32_t answer[8], heard[16];
    int frame, bit, edges;
    uint32_t in;
    bool high;
    nh_time first, last;
} t;

static void put(void *level) {
    bench_wire(b, MISO, level ? NH_HIGH : NH_LOW);
}
static void show(void) {
    if (t.bit < t.bits)
        at(bench_now(b), put, (void *)(uintptr_t)(t.answer[t.frame & 7] >> (t.bits - 1 - t.bit) & 1));
}
static void target(int pin, bool high) {
    if (pin != SCK || high == t.high)
        return;
    t.high = high;
    if (!t.edges++)
        t.first = bench_now(b);
    t.last = bench_now(b);
    bool leading = high != !!(t.mode & CPOL), reads = leading != (t.mode & CPHA);
    if (reads) {
        t.in = t.in << 1 | bench_level(b, MOSI);
        if (++t.bit == t.bits) {
            t.heard[t.frame++ & 15] = t.in;
            t.bit = 0;
            t.in = 0;
        }
    } else {
        show();
    }
}

static void ready(int mode, int bits, uint32_t cr1, uint32_t cr2) {
    rig_start();
    rig_fast();
    memset(&t, 0, sizeof t);
    t.mode = mode;
    t.bits = bits;
    t.high = mode & CPOL;
    for (uint32_t i = 0; i < 8; i++)
        t.answer[i] = (0xb5c3 ^ 0x1111 * i) & (BIT(bits) - 1);
    set_bits(RCC_APB2ENR, BIT(12));
    set(AFR(A, 4), 5 << 16 | 5 << 20 | 5 << 24 | 5u << 28);
    set(MODER(A), 0xabffaaff);
    set(SPI1_ + CR2, cr2);
    set(SPI1_ + CR1, cr1 | (bits == 16 ? DFF : 0) | (uint32_t)mode | MSTR | SPE);
    CHECK(bench_level(b, SCK) == !!(mode & CPOL));
    watch(target);
    show();
    run_for(NH_US);
}

static uint32_t sr(void) {
    return get(SPI1_ + SR);
}

#define CLOCK (1e12 / 84e6)

/* Figure 248: all modes and lengths, one frame after the other */
TEST(frames) {
    for (int mode = 0; mode < 4; mode++) {
        for (int bits = 8; bits <= 16; bits += 8) {
            ready(mode, bits, SSM | SSI | 3 << 3, 0);
            for (uint32_t i = 0; i < 3; i++) {
                uint32_t word = 0x9a5b >> i & (BIT(bits) - 1);
                CHECK((sr() & (TXE | RXNE | BSY)) == TXE);
                if (bits <= 8)
                    set8(SPI1_ + DR, word);
                else
                    set16(SPI1_ + DR, word);
                CHECK(sr() & BSY);
                CHECK(wait_bits(SPI1_ + SR, RXNE, RXNE, 10 * NH_US));
                CHECK(wait_bits(SPI1_ + SR, BSY, 0, NH_US));
                CHECK((bits <= 8 ? get8(SPI1_ + DR) : get16(SPI1_ + DR)) == t.answer[i]);
                CHECK(t.frame == (int)i + 1 && t.heard[i] == word);
            }
            CHECK(t.edges == 6 * bits);
        }
    }
}

/* RM 28.5.1, BR: PCLK / 2 to PCLK / 256. Without a break as long as there is something to send. */
TEST(rates) {
    for (uint32_t br = 0; br < 8; br++) {
        ready(0, 8, SSM | SSI | br << 3, 0);
        double period = (double)(2u << br) * CLOCK;
        nh_time from = bench_now(b);
        set8(SPI1_ + DR, 0x12);
        set8(SPI1_ + DR, 0x34);
        run_for((nh_time)(15.8 * period));
        CHECK(sr() & BSY); /* the last edge is still to come */
        run_for((nh_time)(0.4 * period));
        CHECK(!(sr() & BSY));
        CHECK(t.frame == 2 && t.heard[0] == 0x12 && t.heard[1] == 0x34 && t.edges == 32);
        CHECK_NEAR((double)(t.last - t.first), 15.5 * period, 20);
        CHECK_NEAR((double)(t.last - from), 16 * period, 20);
    }
    ready(0, 8, SSM | SSI, 0);
    clear_bits(SPI1_ + CR1, SPE);
    bench_volts(b, PIN_VDD_19, 2.6);
    set_bits(SPI1_ + CR1, SPE);
    expect_fault("SCK of SPI1 runs at 42.0 MHz, but 21 MHz");
}

/* RM 28.3.5: one frame on its way and one that waits */
TEST(buffers) {
    ready(3, 8, SSM | SSI | 7 << 3, 0);
    set8(SPI1_ + DR, 0x10);
    CHECK(sr() == (TXE | BSY)); /* the first one has left at once */
    set8(SPI1_ + DR, 0x11);
    CHECK(sr() == BSY);
    set8(SPI1_ + DR, 0x99);
    expect_fault("TXE = 0");
    CHECK(wait_bits(SPI1_ + SR, RXNE, RXNE, 50 * NH_US));
    CHECK(sr() == (RXNE | TXE | BSY));
    CHECK(get16(SPI1_ + DR) == t.answer[0] && sr() == (TXE | BSY));
    CHECK(wait_bits(SPI1_ + SR, BSY, 0, 50 * NH_US));
    CHECK(sr() == (TXE | RXNE) && get(SPI1_ + DR) == t.answer[1]);
    CHECK(t.heard[0] == 0x10 && t.heard[1] == 0x99);
    /* What was written before SPE goes out with it. */
    bench_pull_up(b, SCK);
    clear_bits(SPI1_ + CR1, SPE);
    set8(SPI1_ + DR, 0x5a);
    run_for(50 * NH_US);
    CHECK(t.frame == 2);
    set_bits(SPI1_ + CR1, SPE);
    run_for(50 * NH_US);
    CHECK(t.frame == 3 && t.heard[2] == 0x5a);
}

/* RM 28.3.10: the oldest stays; read DR, then SR. */
TEST(overrun) {
    ready(1, 16, SSM | SSI | 3 << 3, ERRIE);
    enable(IRQ_SPI1);
    for (uint32_t i = 0; i < 2; i++) {
        set16(SPI1_ + DR, i);
        CHECK(entered() == NO_HANDLER);
        run_for(5 * NH_US);
    }
    CHECK(entered() == IRQ_SPI1);
    CHECK(sr() & OVR);
    CHECK(sr() & OVR);
    CHECK(get16(SPI1_ + DR) == t.answer[0]);
    CHECK(sr() & OVR);
    CHECK(!(sr() & (OVR | RXNE)));
    leave();
    CHECK(entered() == NO_HANDLER);
    set16(SPI1_ + DR, 7);
    run_for(5 * NH_US);
    CHECK((sr() & (OVR | RXNE)) == RXNE && get16(SPI1_ + DR) == t.answer[2]);
}

TEST(interrupts) {
    ready(0, 16, SSM | SSI | 3 << 3, RXNEIE);
    enable(IRQ_SPI1);
    set16(SPI1_ + DR, 0xbeef);
    CHECK(entered() == NO_HANDLER);
    run_for(5 * NH_US);
    CHECK(entered() == IRQ_SPI1);
    CHECK(get16(SPI1_ + DR) == t.answer[0] && t.heard[0] == 0xbeef);
    leave();
    CHECK(entered() == NO_HANDLER);
    set_bits(SPI1_ + CR2, TXEIE);
    CHECK(entered() == IRQ_SPI1);
    clear_bits(SPI1_ + CR2, TXEIE);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RM 28.3.1: the line made by the hardware, and the fault without one */
TEST(select_line) {
    ready(1, 8, 3 << 3, SSOE);
    CHECK(bench_drives(b, NSS) == NH_LOW);
    set(SPI1_ + CR1, get(SPI1_ + CR1) & ~(uint32_t)SPE);
    CHECK(bench_drives(b, NSS) == NH_Z && bench_drives(b, SCK) == NH_Z && bench_drives(b, MOSI) == NH_Z);
    bench_wire(b, NSS, NH_HIGH);
    clear_bits(SPI1_ + CR2, SSOE);
    set_bits(SPI1_ + CR1, SPE);
    CHECK(!(sr() & MODF));
    bench_wire(b, NSS, NH_LOW);
    run_for(NH_US);
    CHECK((get(SPI1_ + CR1) & (SPE | MSTR)) == 0);
    set_bits(SPI1_ + CR1, SPE | MSTR); /* only clears the flag after SR was read */
    CHECK(sr() & MODF);
    bench_wire(b, NSS, NH_HIGH);
    set_bits(SPI1_ + CR1, SPE | MSTR);
    CHECK(!(sr() & MODF));
    set_bits(SPI1_ + CR1, SPE | MSTR);
    CHECK((get(SPI1_ + CR1) & (SPE | MSTR)) == (SPE | MSTR) && !(sr() & MODF));
    /* The mistake of beginners: SSM without SSI */
    set(SPI1_ + CR1, 0);
    set(SPI1_ + CR1, SSM | MSTR | SPE | 3 << 3);
    CHECK(sr() & MODF && !(get(SPI1_ + CR1) & SPE));
}

TEST(lowest_bit_first) {
    ready(0, 8, SSM | SSI | 3 << 3 | LSBFIRST, 0);
    set8(SPI1_ + DR, 0x13);
    run_for(5 * NH_US);
    CHECK(t.heard[0] == 0xc8);
    CHECK(get8(SPI1_ + DR) == 0xc3); /* 0xc3 is the same from both ends */
}

TEST(misuse) {
    ready(0, 16, SSM | SSI | 3 << 3, 0);
    set8(SPI1_ + DR, 1);
    expect_fault("written 8 bits wide");
    run_for(5 * NH_US);
    set_bits(SPI1_ + CR1, CPOL);
    expect_fault("while SPE = 1");
    clear_bits(SPI1_ + CR1, CPOL);
    expect_fault("while SPE = 1");
    set16(SPI1_ + DR, 1);
    clear_bits(SPI1_ + CR1, SPE);
    expect_fault("while a frame is on its way");
    set(SPI1_ + CR1, SPE);
    expect_fault("clocked by others");
    set(SPI1_ + CR1, 1 << 13);
    expect_fault("not modelled");
    set(SPI1_ + I2SCFGR, 1 << 11);
    expect_fault("not modelled");
    CHECK(get(SPI1_ + CRCPR) == 7);
    set(SPI1_ + CR2, 1 << 4);
    expect_fault("TI mode");
    get(SPI2_ + CR1);
    expect_fault("SPI2 is used while its clock is off");
}

/* RM 28.3.9: both ways at once through streams 0 and 3 of DMA2, channel 3 */
TEST(by_dma) {
    for (int bits = 8; bits <= 16; bits += 8) {
        ready(1, bits, SSM | SSI | 2 << 3, 0);
        set_bits(RCC_AHB1ENR, BIT(22));
        uint32_t size = bits == 16 ? 1 << 11 | 1 << 13 : 0;
        for (uint32_t i = 0; i < 8; i++)
            set16(0x20000100 + 2 * i, 0x0201 + 0x0202 * i);
        for (int n = 0; n < 4; n += 3) {
            set(DMA_PAR(DMA2, n), SPI1_ + DR);
            set(DMA_MAR(DMA2, n, 0), n ? 0x20000100 : 0x20000200);
            set(DMA_NDTR(DMA2, n), 8);
            set(DMA_CR(DMA2, n), 3 << 25 | 1 << 10 | size | (n ? 1 << 6 : 0) | 1);
        }
        set_bits(SPI1_ + CR2, 3);
        run_for(20 * NH_US);
        CHECK(!(sr() & (OVR | BSY | RXNE)) && t.frame == 8);
        for (uint32_t i = 0; i < 8; i++) {
            CHECK(t.heard[i] == (bits == 16 ? 0x0201 + 0x0202 * i : i + 1));
            CHECK((bits == 16 ? get16(0x20000200 + 2 * i) : get8(0x20000200 + i)) == t.answer[i]);
        }
        /* one after the other without a gap; a message has bits of whole picoseconds */
        CHECK_NEAR((double)(t.last - t.first), (8 * bits - 0.5) * 8 * CLOCK, 8 * bits * 0.5);
    }
}

int main(void) {
    RUN(by_dma);
    RUN(frames);
    RUN(rates);
    RUN(buffers);
    RUN(overrun);
    RUN(interrupts);
    RUN(select_line);
    RUN(lowest_bit_first);
    RUN(misuse);
    return verdict();
}
