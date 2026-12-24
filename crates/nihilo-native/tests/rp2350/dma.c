/* dma.c - the DMA controller between memories and blocks. DS 12.6. */
#include "rig.h"

#include <string.h>

#define DMA_ 0x50000000u
#define CH(n) (DMA_ + 0x40 * (n))
enum { FROM = 0, TO = 4, COUNT = 8, CTRL_TRIG = 0xc };
enum { AL1_CTRL = 0x10, AL1_COUNT_TRIG = 0x1c, AL2_CTRL = 0x20, AL2_TO_TRIG = 0x2c, AL3_COUNT = 0x38 };
enum { AL3_FROM_TRIG = 0x3c, AL3_TO = 0x34 };
#define DMA_INTR (DMA_ + 0x400)
#define DMA_INTE(i) (DMA_ + 0x404 + 0x10 * (i))
#define DMA_INTF(i) (DMA_ + 0x408 + 0x10 * (i))
#define DMA_INTS(i) (DMA_ + 0x40c + 0x10 * (i))
#define TIMER(i) (DMA_ + 0x440 + 4 * (i))
#define MULTI_TRIGGER (DMA_ + 0x450)
#define SNIFF_CTRL (DMA_ + 0x454)
#define SNIFF_DATA (DMA_ + 0x458)
#define CHAN_ABORT (DMA_ + 0x464)
#define DBG_TCR(n) (DMA_ + 0x804 + 0x40 * (n))
enum { EN = 1, HIGH = 2, HALF = 1 << 2, WORD = 2 << 2, FROM_UP = 1 << 4, FROM_REV = 1 << 5, TO_UP = 1 << 6 };
enum { TO_REV = 1 << 7, RING_TO = 1 << 12, QUIET = 1 << 23, SWAP = 1 << 24, SNIFFED = 1 << 25, BUSY = 1 << 26 };
#define RING(n) ((uint32_t)(n) << 8)
#define CHAIN(n) ((uint32_t)(n) << 13)
#define TREQ(n) ((uint32_t)(n) << 17)
#define UNPACED TREQ(63)
#define TRIGGER_SELF BIT(28)
enum { IRQ_DMA_0 = 10, R_DMA = 2 };
#define RAM 0x20000000u
#define CYCLE (NH_S / 150e6)

static uint8_t *ram;
static uint32_t *words(uint32_t at) {
    return (uint32_t *)(void *)(ram + at);
}

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(BIT(R_DMA));
    ram = rig_ram();
    memset(ram, 0, 0x2000);
    for (uint32_t i = 0; i < 256; i++)
        ram[i] = (uint8_t)(i * 7 + 1);
}
static void begin(int n, uint32_t from, uint32_t to, uint32_t count, uint32_t ctrl) {
    set(CH(n) + FROM, from);
    set(CH(n) + TO, to);
    set(CH(n) + COUNT, count);
    set(CH(n) + CTRL_TRIG, ctrl | EN);
}
static bool through(int n) {
    return wait_bits(CH(n) + CTRL_TRIG, BUSY, 0, 10 * NH_MS);
}

TEST(copies) {
    ready();
    enable(IRQ_DMA_0);
    set(DMA_INTE(0), 1);
    begin(0, RAM, RAM + 0x1000, 64, WORD | FROM_UP | TO_UP | UNPACED | CHAIN(0));
    CHECK(get(CH(0) + CTRL_TRIG) & BUSY);
    CHECK(get(CH(0) + COUNT) == 64);
    nh_time start = bench_now(b);
    while (entered() == NO_HANDLER)
        run_for(NH_NS);
    /* DS 12.6.4.2: one transfer in each cycle, after a few until the first is through */
    double cycles = (double)(bench_now(b) - start) / CYCLE;
    CHECK(cycles > 64 && cycles < 90);
    CHECK(entered() == IRQ_DMA_0);
    CHECK(!memcmp(ram, ram + 0x1000, 256) && !ram[0x1100]);
    CHECK(get(CH(0) + FROM) == RAM + 256 && get(CH(0) + TO) == RAM + 0x1100 && !get(CH(0) + COUNT));
    CHECK(get(DBG_TCR(0)) == 64);
    CHECK(get(DMA_INTR) == 1 && get(DMA_INTS(0)) == 1 && !get(DMA_INTS(1)));
    set(DMA_INTS(0), 1);
    CHECK(!get(DMA_INTR));
    leave();
    CHECK(entered() == NO_HANDLER);
    /* The number is taken again with each trigger, and the addresses go on. */
    set(MULTI_TRIGGER, 1);
    CHECK(through(0));
    CHECK(get(CH(0) + TO) == RAM + 0x1200);
    set(DMA_INTR, 1);
    set(DMA_INTF(0), 4);
    CHECK(get(DMA_INTS(0)) == 4 && !get(DMA_INTR));
}

/* DS table 1259: how addresses go on, items are swapped, and rings close */
TEST(addresses) {
    ready();
    for (uint32_t i = 0; i < 4; i++)
        words(0)[i] = 0x03020100 + 0x04040404 * i;
    begin(0, RAM + 14, RAM + 0x100, 8, HALF | FROM_UP | FROM_REV | TO_UP | UNPACED);
    CHECK(through(0));
    CHECK(words(0x100)[0] == 0x0d0c0f0e && words(0x100)[3] == 0x01000302);
    begin(0, RAM, RAM + 0x200, 4, WORD | FROM_UP | TO_REV | SWAP | UNPACED);
    CHECK(through(0));
    CHECK(words(0x200)[0] == 0x00010203 && words(0x200)[2] == 0x04050607 && !words(0x200)[1]);
    CHECK(get(CH(0) + TO) == RAM + 0x220);
    begin(0, RAM, RAM + 0x300, 4, HALF | FROM_UP | TO_UP | SWAP | UNPACED);
    CHECK(through(0));
    CHECK(words(0x300)[0] == 0x02030001);
    begin(0, RAM + 2, RAM + 0x400, 10, FROM_UP | TO_UP | RING(2) | UNPACED);
    CHECK(through(0));
    CHECK(!memcmp(ram + 0x400, "\2\3\0\1\2\3\0\1\2\3", 11));
    begin(0, RAM, RAM + 0x50c, 4, WORD | FROM_UP | TO_UP | RING(4) | RING_TO | UNPACED);
    CHECK(through(0));
    CHECK(words(0x500)[3] == 0x03020100 && words(0x500)[0] == 0x07060504 && get(CH(0) + TO) == RAM + 0x50c);
    CHECK(!words(0x500)[4]);
}

/* DS 12.6.3: a control block for each piece, which one channel writes into the registers of another. With IRQ_QUIET
 * only the empty one at the end raises the interrupt. */
TEST(gathers) {
    ready();
    enable(IRQ_DMA_0 + 1);
    set(DMA_INTE(1), BIT(5));
    const uint32_t list[] = {3, RAM + 1, 1, RAM + 10, 4, RAM + 20, 0, 0};
    memcpy(ram + 0x800, list, sizeof list);
    set(CH(5) + TO, RAM + 0x900);
    set(CH(5) + AL1_CTRL, EN | FROM_UP | TO_UP | UNPACED | CHAIN(9) | QUIET);
    /* Two words each time to AL3_TRANS_COUNT and AL3_READ_ADDR_TRIG: the ring brings the address back. */
    begin(9, RAM + 0x800, CH(5) + AL3_COUNT, 2, WORD | FROM_UP | TO_UP | RING(3) | RING_TO | UNPACED | CHAIN(9));
    run_for(NH_US);
    CHECK(entered() == IRQ_DMA_0 + 1);
    CHECK(get(DMA_INTS(1)) == BIT(5));
    uint8_t want[9] = {0};
    memcpy(want, ram + 1, 3), memcpy(want + 3, ram + 10, 1), memcpy(want + 4, ram + 20, 4);
    CHECK(!memcmp(ram + 0x900, want, 9));
    CHECK(get(CH(9) + FROM) == RAM + 0x820);
}

/* One buffer after the other and round again, for ever */
TEST(goes_round) {
    ready();
    unreset(BIT(0));
    set(TIMER(0), 1u << 16 | 150); /* 1 MHz */
    begin(2, RAM, RAM + 0x103, 4 | TRIGGER_SELF, FROM_UP | RING(2) | TREQ(59) | CHAIN(2));
    run_for(4 * NH_US + 100 * NH_NS);
    CHECK(get(DMA_INTR) == BIT(2) && get(CH(2) + CTRL_TRIG) & BUSY);
    CHECK(get(CH(2) + COUNT) == (4 | TRIGGER_SELF));
    set(DMA_INTR, BIT(2));
    run_for(2 * NH_US);
    CHECK(!get(DMA_INTR) && get(CH(2) + COUNT) == (2 | TRIGGER_SELF) && ram[0x103] == ram[1]);
    /* EN stops it for as long as it is off, CHAN_ABORT for good. */
    clear_bits(CH(2) + AL1_CTRL, EN);
    run_for(5 * NH_US);
    CHECK(get(CH(2) + COUNT) == (2 | TRIGGER_SELF) && get(CH(2) + CTRL_TRIG) & BUSY);
    set(CHAN_ABORT, BIT(2));
    CHECK(!get(CHAN_ABORT) && !(get(CH(2) + CTRL_TRIG) & BUSY));
    /* MODE 15 does not count. */
    begin(3, RAM, RAM + 0x200, ~0u, TREQ(59) | CHAIN(3));
    run_for(10 * NH_US);
    CHECK(get(CH(3) + COUNT) == ~0u && get(CH(3) + CTRL_TRIG) & BUSY && !(get(DMA_INTR) & BIT(3)));
    CHECK(ram[0x200] == ram[0]);
}

/* DS 12.6.8.1: X / Y of the clock */
TEST(paces) {
    ready();
    set(TIMER(3), 3u << 16 | 1000);
    enable(IRQ_DMA_0);
    set(DMA_INTE(0), BIT(1));
    nh_time start = bench_now(b);
    begin(1, RAM, RAM + 0x100, 60, FROM_UP | TO_UP | TREQ(62) | CHAIN(1));
    while (entered() == NO_HANDLER)
        run_for(10 * NH_NS);
    CHECK_NEAR((double)(bench_now(b) - start) / CYCLE, 20000, 10);
}

/* Published check values of the CRCs for the text 123456789 */
static uint32_t sniffs(uint32_t calc, uint32_t seed, uint32_t more) {
    set(SNIFF_CTRL, 1 | 4 << 1 | calc << 5 | more);
    set(SNIFF_DATA, seed);
    begin(4, RAM + 0x600, RAM + 0x700, 9, FROM_UP | UNPACED | SNIFFED | CHAIN(4));
    CHECK(through(4));
    return get(SNIFF_DATA);
}
TEST(sniffs_checksums) {
    enum { REV = 1 << 10, INV = 1 << 11 };
    ready();
    memcpy(ram + 0x600, "123456789", 9);
    CHECK(sniffs(0, ~0u, INV) == 0xfc891918);       /* CRC-32/BZIP2 */
    CHECK(sniffs(0, ~0u, 0) == 0x0376e6e7);         /* CRC-32/MPEG-2 */
    CHECK(sniffs(1, ~0u, REV | INV) == 0xcbf43926); /* CRC-32 of Ethernet and zlib */
    CHECK(sniffs(2, 0xffff, 0) == 0x29b1);          /* CRC-16/CCITT-FALSE */
    CHECK(sniffs(3, 0xffff, REV) >> 16 == 0x6f91);  /* CRC-16/MCRF4XX */
    CHECK(sniffs(14, 0, 0) == 1);                   /* 33 ones */
    CHECK(sniffs(15, 5, 0) == 5 + 9 * '0' + 45);
    /* The same bytes as words */
    set(SNIFF_CTRL, 1 | 4 << 1 | 1 << 5 | REV | INV);
    set(SNIFF_DATA, ~0u);
    begin(4, RAM + 0x600, RAM + 0x700, 2, WORD | FROM_UP | UNPACED | SNIFFED | CHAIN(4));
    CHECK(through(4));
    CHECK(get(SNIFF_DATA) == 0x9ae0daaf); /* CRC-32 of 12345678 */
}

/* Sixteen bytes through the loop inside SPI0, and more than its FIFOs hold: neither may overflow. */
TEST(feeds_spi) {
    ready();
    unreset(BIT(18));
    set(0x40080010, 2);
    set(0x40080000, 7);
    set(0x40080024, 3);
    set(0x40080004, 3); /* LBM, SSE */
    set(CH(0) + FROM, RAM);
    set(CH(0) + TO, 0x40080008);
    set(CH(0) + COUNT, 200);
    set(CH(0) + AL1_CTRL, EN | FROM_UP | TREQ(24) | CHAIN(0));
    set(CH(1) + FROM, 0x40080008);
    set(CH(1) + TO, RAM + 0x300);
    set(CH(1) + COUNT, 200);
    set(CH(1) + AL1_CTRL, EN | TO_UP | TREQ(25) | CHAIN(1));
    nh_time start = bench_now(b);
    set(MULTI_TRIGGER, 3);
    while (!(get(DMA_INTR) & 2) && bench_now(b) - start < NH_MS)
        run_for(10 * NH_NS);
    CHECK(get(DMA_INTR) == 3);
    CHECK(!memcmp(ram, ram + 0x300, 200) && !ram[0x300 + 200]);
    /* A frame of 8 bits takes 9.5 periods of SCK at most, of 2 cycles each: without a gap. */
    double cycles = (double)(bench_now(b) - start) / CYCLE;
    CHECK(cycles > 200 * 16 && cycles < 200 * 20);
}

TEST(feeds_uart) {
    ready();
    unreset(BIT(26));
    set(0x40070024, 9);
    set(0x40070028, 24);
    set(0x4007002c, 0x70);
    set(0x40070030, 0x101); /* transmits */
    begin(7, RAM, 0x40070000, 100, FROM_UP | TREQ(28) | CHAIN(7));
    run_for(100 * NH_US);
    CHECK(!get(DMA_INTR)); /* DMACR does not ask yet. */
    CHECK(get(CH(7) + COUNT) == 100);
    set(0x40070048, 2);
    run_for(NH_US);
    /* The FIFO holds 32, and one is on its way out. */
    CHECK(get(CH(7) + COUNT) == 100 - 33);
    /* 100 bytes of 10 bits at 1 MBd, of which 33 are still to come when the last is handed over */
    run_for((670 - 2) * NH_US);
    CHECK(!get(DMA_INTR));
    run_for(12 * NH_US);
    CHECK(get(DMA_INTR) == BIT(7));
}

TEST(empties_the_adc) {
    ready();
    unreset(BIT(0));
    bench_volts(b, PIN_GPIO26, 1.1);
    set(ADC_CS, 1);
    CHECK(wait_bits(ADC_CS, 1 << 8, 1 << 8, 10 * NH_US));
    set(ADC_DIV, 479 << 8); /* 100 kHz */
    set(ADC_FCS, 1u << 24 | 8 | 1);
    begin(0, ADC_FIFO, RAM + 0x100, 20, HALF | TO_UP | TREQ(48) | CHAIN(0));
    set(ADC_CS, 1 | 8);
    run_for(185 * NH_US);
    CHECK(get(CH(0) + COUNT) == 1);
    run_for(20 * NH_US);
    CHECK(get(DMA_INTR) == 1);
    for (int i = 0; i < 20; i++)
        CHECK_NEAR(((uint16_t *)(void *)(ram + 0x100))[i], 1.1 / 3.3 * 4096, 1.01);
    CHECK(!(get(ADC_FCS) & BIT(11)));
}

/* A new duty with each period of PWM, DS 12.5.2.6 */
TEST(follows_pwm) {
    ready();
    unreset(BIT(16));
    set(PWM_TOP(3), 1499);
    set(PWM_CSR(3), 1);
    run_for(NH_MS);
    begin(6, RAM, RAM + 0x100, 10, FROM_UP | TO_UP | TREQ(35) | CHAIN(6));
    run_for(95 * NH_US);
    uint32_t left = get(CH(6) + COUNT);
    CHECK(left == 0 || left == 1);
    run_for(10 * NH_US);
    CHECK(get(DMA_INTR) == BIT(6));
    begin(6, RAM, RAM + 0x100, 10, FROM_UP | TO_UP | TREQ(35) | CHAIN(6));
    run_for(51 * NH_US);
    left = get(CH(6) + COUNT);
    CHECK(left == 4 || left == 5);
}

/* DS 12.6.7 and 3.1: SIO is there for the cores alone. */
TEST(stops_at_errors) {
    ready();
    enable(IRQ_DMA_0 + 3);
    set(DMA_INTE(3), 1);
    begin(0, RAM, 0xd0000010, 4, WORD | FROM_UP | UNPACED | CHAIN(1));
    run_for(NH_US);
    expect_fault("channel 0 of the DMA writes to 0xd0000010");
    CHECK(entered() == IRQ_DMA_0 + 3);
    CHECK(get(CH(0) + CTRL_TRIG) >> 26 == (32 | 8));
    set(CH(0) + TO, RAM + 0x100);
    set(MULTI_TRIGGER, 1);
    CHECK(!(get(CH(0) + CTRL_TRIG) & BUSY)); /* not before the error is taken back */
    set_bits(CH(0) + AL1_CTRL, BIT(29));
    CHECK(!(get(CH(0) + CTRL_TRIG) >> 29));
    set(MULTI_TRIGGER, 1);
    CHECK(through(0));
    CHECK(words(0x100)[0]);
}

TEST(complains) {
    ready();
    begin(0, RAM, RAM + 0x100, 4, TREQ(28) | CHAIN(0));
    begin(1, RAM, RAM + 0x100, 4, TREQ(28) | CHAIN(1));
    expect_fault("waits for the request 28 like another one");
    begin(2, RAM + 2, RAM + 0x100, 1, WORD | UNPACED | CHAIN(2));
    expect_fault("do not fit items of 4 bytes");
    begin(3, RAM, RAM + 0x100, 0, WORD | UNPACED | CHAIN(4));
    expect_fault("RP2350-E8");
    begin(5, RAM, RAM + 0x100, 1, TREQ(52) | CHAIN(5)); /* HSTX */
    expect_fault("TREQ_SEL");
    begin(6, RAM, RAM + 0x100, 4, TREQ(30) | CHAIN(7));
    set(CHAN_ABORT, BIT(6));
    expect_fault("RP2350-E5");
}

int main(void) {
    RUN(copies);
    RUN(addresses);
    RUN(gathers);
    RUN(goes_round);
    RUN(paces);
    RUN(sniffs_checksums);
    RUN(feeds_spi);
    RUN(feeds_uart);
    RUN(empties_the_adc);
    RUN(follows_pwm);
    RUN(stops_at_errors);
    RUN(complains);
    return verdict();
}
