/* spi.c - SPI against a target that only knows the levels of its four wires. RM chapter 42. */
#include "rig.h"

#include <string.h>

#define SPI1_ 0x40013000u
#define SPI2_ 0x40003800u
enum { CR1 = 0, CR2 = 4, SR = 8, DR = 0xc, CRCPR = 0x10, I2SCFGR = 0x1c };
enum { CPHA = 1, CPOL = 2, MSTR = 4, SPE = 64, LSBFIRST = 128, SSI = 256, SSM = 512 };
enum { SSOE = 4, NSSP = 8, ERRIE = 32, RXNEIE = 64, TXEIE = 128, FRXTH = 1 << 12 };
enum { RXNE = 1, TXE = 2, MODF = 32, OVR = 64, BSY = 128 };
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
    set(AFR(A, 4), AF_SPI1 * 0x11110000u);
    set(MODER(A), 0xabffaaff);
    set(SPI1_ + CR2, cr2 | (uint32_t)(bits - 1) << 8);
    set(SPI1_ + CR1, cr1 | (uint32_t)mode | MSTR | SPE);
    CHECK(bench_level(b, SCK) == !!(mode & CPOL));
    watch(target);
    show();
    run_for(NH_US);
}

static uint32_t sr(void) {
    return get(SPI1_ + SR);
}

#define CLOCK (1e6 / MHZ)
enum { FASTEST = MHZ > 64 };

/* Table and figures of 42.5.6: all modes and lengths, one frame after the other */
TEST(frames) {
    for (int mode = 0; mode < 4; mode++) {
        for (int bits = 4; bits <= 16; bits++) {
            ready(mode, bits, SSM | SSI | 3 << 3, bits <= 8 ? FRXTH : 0);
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

/* RM 42.9.1, BR: PCLK / 2 to PCLK / 256. Without a break as long as there is something to send. */
TEST(rates) {
    for (uint32_t br = FASTEST; br < 8; br++) {
        ready(0, 8, SSM | SSI | br << 3, FRXTH);
        double period = (double)(2u << br) * CLOCK;
        set16(SPI1_ + DR, 0x3412); /* two frames, the lower one first (RM 42.5.9) */
        nh_time from = bench_now(b);
        run_for((nh_time)(15.8 * period));
        CHECK((sr() & (BSY | 3 << 9)) == (BSY | 1 << 9)); /* the last edge is still to come */
        run_for((nh_time)(0.4 * period));
        CHECK((sr() & (BSY | 3 << 9)) == 2 << 9);
        CHECK(t.frame == 2 && t.heard[0] == 0x12 && t.heard[1] == 0x34 && t.edges == 32);
        CHECK_NEAR((double)(t.last - t.first), 15.5 * period, 20);
        CHECK_NEAR((double)(t.last - from), 16 * period, 20);
    }
#ifndef STM32G031 /* 32 MHz at most, which is what it can do: DS12992 table 70 */
    /* DS table 83: 75 MHz at most */
    ready(0, 8, SSM | SSI, FRXTH);
    expect_fault("85.0 MHz");
#endif
}

/* RM 42.5.9 and 42.5.10 */
TEST(fifos) {
    ready(3, 8, SSM | SSI | 7 << 3, 0);
    for (uint32_t i = 0; i < 4; i++) {
        CHECK(sr() & TXE);
        set8(SPI1_ + DR, 0x10 + i);
        uint32_t level = i; /* the first one has left at once */
        CHECK((sr() >> 11 & 3) == level && !(sr() & TXE) == (level == 3));
    }
    set8(SPI1_ + DR, 0x99);
    expect_fault("TXE = 0");
    CHECK(wait_bits(SPI1_ + SR, 3 << 9, 1 << 9, 50 * NH_US));
    CHECK(!(sr() & RXNE)); /* one byte is less than half */
    CHECK(wait_bits(SPI1_ + SR, 3 << 9, 2 << 9, 50 * NH_US));
    CHECK(sr() & RXNE);
    CHECK(get16(SPI1_ + DR) == (t.answer[0] | t.answer[1] << 8));
    CHECK(!(sr() & RXNE));
    CHECK(wait_bits(SPI1_ + SR, BSY, 0, 100 * NH_US));
    CHECK(get16(SPI1_ + DR) == (t.answer[2] | t.answer[3] << 8));
    set8(SPI1_ + DR, 0x77);
    run_for(50 * NH_US);
    get16(SPI1_ + DR);
    expect_fault("read 16 bits wide");
}

/* RM 42.5.11: the oldest stay; read DR, then SR. */
TEST(overrun) {
    ready(1, 16, SSM | SSI | 3 << 3, ERRIE);
    enable(IRQ_SPI1);
    for (uint32_t i = 0; i < 3; i++) {
        set16(SPI1_ + DR, i);
        CHECK(entered() == NO_HANDLER);
        run_for(5 * NH_US);
    }
    CHECK(entered() == IRQ_SPI1);
    CHECK(sr() & OVR);
    CHECK(sr() & OVR);
    CHECK(get16(SPI1_ + DR) == t.answer[0]);
    CHECK(get16(SPI1_ + DR) == t.answer[1]);
    CHECK(sr() & OVR);
    CHECK(!(sr() & (OVR | RXNE)));
    leave();
    CHECK(entered() == NO_HANDLER);
    set16(SPI1_ + DR, 7);
    run_for(5 * NH_US);
    CHECK((sr() & (OVR | RXNE)) == RXNE && get16(SPI1_ + DR) == t.answer[3]);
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

/* RM 42.5.5: the line made by the hardware, and the fault without one */
TEST(select_line) {
    ready(1, 8, 3 << 3, SSOE | FRXTH);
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

/* RM 42.5.12, figure 619: from the edge that reads the last bit to the rise of NSS, from there to its fall, and from
 * there to the edge that reads the first bit of the next frame it is a period of SCK each. */
static struct {
    nh_time read, rose, fell, first;
    int rises;
} pulse;
static void pulses(int pin, bool high) {
    nh_time now = bench_now(b);
    if (pin == NSS) {
        *(high ? &pulse.rose : &pulse.fell) = now;
        pulse.rises += high;
    }
    target(pin, high);
    if (pin == SCK && high != !!(t.mode & CPOL)) {
        pulse.first = t.edges == 17 ? now : pulse.first;
        pulse.read = t.edges <= 16 ? now : pulse.read;
    }
}
TEST(pulses_of_the_select_line) {
    double period = 16 * CLOCK;
    for (int mode = 0; mode < 4; mode++) {
        for (int soft = 0; soft < 2; soft++) {
            memset(&pulse, 0, sizeof pulse);
            ready(mode, 8, (soft ? SSM | SSI : 0) | 3 << 3, NSSP | FRXTH | (soft ? 0 : SSOE));
            watch(pulses);
            CHECK(bench_drives(b, NSS) == (soft ? NH_Z : NH_LOW)); /* RM 42.5.5: as soon as SPE = 1 */
            set16(SPI1_ + DR, 0x3412);
            run_for(5 * NH_US);
            CHECK(t.frame == 2 && t.heard[0] == 0x12 && t.heard[1] == 0x34 && !(sr() & BSY));
            CHECK(get8(SPI1_ + DR) == t.answer[0] && get8(SPI1_ + DR) == t.answer[1]);
            if (mode & CPHA) { /* RM 42.9.2: the bit has no meaning then */
                CHECK(pulse.rises == 0 && bench_drives(b, NSS) == (soft ? NH_Z : NH_LOW));
                CHECK_NEAR((double)(t.last - t.first), 15.5 * period, 20);
                continue;
            }
            CHECK_NEAR((double)(pulse.first - pulse.read), 3 * period, 20);
            if (soft)
                continue;
            CHECK(pulse.rises == 2 && bench_drives(b, NSS) == NH_HIGH); /* and once more behind the last */
            CHECK_NEAR((double)(pulse.first - pulse.fell), period, 20);
            CHECK_NEAR((double)(pulse.rose - t.last), period / 2, 20);
            pulse.rises = 0;
            set8(SPI1_ + DR, 0x56);
            CHECK(bench_drives(b, NSS) == NH_LOW && sr() & BSY);
            /* Another one that comes during the pulse waits for its end. */
            CHECK(wait_bits(SPI1_ + SR, RXNE, RXNE, 5 * NH_US));
            run_for((nh_time)period);
            CHECK(bench_drives(b, NSS) == NH_HIGH);
            nh_time high = pulse.rose;
            set8(SPI1_ + DR, 0x78);
            CHECK(bench_drives(b, NSS) == NH_HIGH && sr() & BSY);
            run_for(5 * NH_US);
            CHECK_NEAR((double)(pulse.fell - high), period, 20);
            CHECK(t.frame == 4 && t.heard[2] == 0x56 && t.heard[3] == 0x78 && pulse.rises == 2);
            clear_bits(SPI1_ + CR1, SPE);
            CHECK(bench_drives(b, NSS) == NH_Z);
            clear_bits(SPI1_ + CR2, NSSP);
            set_bits(SPI1_ + CR1, SPE);
            set_bits(SPI1_ + CR2, NSSP);
            expect_fault("while SPE = 1");
        }
    }
}

TEST(lowest_bit_first) {
    ready(0, 8, SSM | SSI | 3 << 3 | LSBFIRST, FRXTH);
    set8(SPI1_ + DR, 0x13);
    run_for(5 * NH_US);
    CHECK(t.heard[0] == 0xc8);
    CHECK(get8(SPI1_ + DR) == 0xc3); /* 0xc3 is the same from both ends */
}

TEST(misuse) {
    ready(0, 16, SSM | SSI | 3 << 3, 0);
    set8(SPI1_ + DR, 1);
    expect_fault("written 8 bits wide");
    set_bits(SPI1_ + CR1, CPOL);
    expect_fault("while SPE = 1");
    clear_bits(SPI1_ + CR1, CPOL);
    expect_fault("while SPE = 1");
    set16(SPI1_ + DR, 1);
    clear_bits(SPI1_ + CR1, SPE);
    expect_fault("while a frame is on its way");
    set(SPI1_ + CR1, 1 << 13);
    expect_fault("not modelled");
    set(SPI1_ + I2SCFGR, 1 << 11);
    expect_fault("not modelled");
    CHECK(get(SPI1_ + CRCPR) == 7);
    get(SPI2_ + CR1);
    expect_fault("SPI2 is used while its clock is off");
}

/* RM 42.5.9: bytes one by one, bytes in pairs, and words */
TEST(by_dma) {
    enum { EN = 1, DIR = 16, MINC = 128, HALF = 1 << 8 | 1 << 10 };
    for (int way = 0; way < 3; way++) {
        int bits = way == 2 ? 16 : 8, wide = way != 0;
        ready(1, bits, SSM | SSI | 2 << 3, wide ? 0 : FRXTH);
        set_bits(RCC_AHB1ENR, DMA_CLOCKS);
        for (uint32_t i = 0; i < 8; i++)
            set16(0x20000100 + 2 * i, 0x0201 + 0x0202 * i);
        set(DMAMUX(DMA2_MUX), DMA_SPI1_RX);
        set(DMAMUX(DMA2_MUX + 1), DMA_SPI1_RX + 1);
        uint32_t ccr = MINC | EN | (wide ? HALF : 0), transfers = way == 1 ? 4 : 8;
        set(CPAR(DMA2, 1), SPI1_ + DR);
        set(CPAR(DMA2, 2), SPI1_ + DR);
        set(CMAR(DMA2, 1), 0x20000200);
        set(CMAR(DMA2, 2), 0x20000100);
        set(CNDTR(DMA2, 1), transfers);
        set(CNDTR(DMA2, 2), transfers);
        set(CCR_(DMA2, 1), ccr);
        set(CCR_(DMA2, 2), ccr | DIR);
        set_bits(SPI1_ + CR2, 3);
        run_for(40 * NH_US);
        CHECK(!(sr() & (OVR | BSY | RXNE)) && t.frame == 8);
        for (uint32_t i = 0; i < 8; i++) {
            CHECK(t.heard[i] == (way == 2 ? 0x0201 + 0x0202 * i : i + 1));
            CHECK((way == 2 ? get16(0x20000200 + 2 * i) : get8(0x20000200 + i)) == t.answer[i]);
        }
        /* one after the other without a gap; a message has bits of whole picoseconds */
        CHECK_NEAR((double)(t.last - t.first), (8 * bits - 0.5) * 8 * CLOCK, 8 * bits * 0.5);
    }
}

int main(void) {
    RUN(by_dma);
    RUN(frames);
    RUN(rates);
    RUN(fifos);
    RUN(overrun);
    RUN(interrupts);
    RUN(select_line);
    RUN(pulses_of_the_select_line);
    RUN(lowest_bit_first);
    RUN(misuse);
    return verdict();
}
