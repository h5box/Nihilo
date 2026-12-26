/* spi_controller.h - a chip as a target of SPI, against a controller that only moves four wires. Every STM32 is asked
 * the same; its spi_target.c says how to set it up and includes this file.
 *
 * The controller is written after the figure of the four modes in the reference manuals (RM0440 figure 612, RM0090
 * figure 248): without CPHA both sides read at the first of the two edges of a bit, with it at the second.
 *
 * What comes from the chip's file: SPI1_, FRAME8 and FRAME16 for CR2, WIDE for CR1, DEEP (frames of 8 bits that wait to
 * go out), KEPT (frames of 16 bits that wait to be read), spi_pins(), DMA_BOTH(), PCLK in Hz. */
#include <string.h>

enum { CR1 = 0, CR2 = 4, SR = 8, DR = 0xc };
enum { CPHA = 1, CPOL = 2, MSTR = 4, SPE = 64, LSBFIRST = 128, SSI = 256, SSM = 512 };
enum { ERRIE = 32, RXNEIE = 64, TXEIE = 128 };
enum { RXNE = 1, TXE = 2, MODF = 32, OVR = 64, BSY = 128 };
enum { SCK = PIN_PA5, MISO = PIN_PA6, MOSI = PIN_PA7, NSS = PIN_PA4 };

static struct {
    int mode, bits;
    bool low_first;
    nh_time half; /* of a period of SCK */
} o;

static void wire(int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
    run_for(0);
}
static void select_chip(bool on) {
    wire(NSS, !on);
    run_for(NH_US);
}

/* So many bits of a frame, from number `from` on; what the chip answered comes back. */
static uint32_t clocks(uint32_t word, int from, int count) {
    uint32_t in = 0;
    bool rest = o.mode & CPOL, late = o.mode & CPHA;
    for (int i = from; i < from + count; i++) {
        int place = o.low_first ? i : o.bits - 1 - i;
        if (late)
            wire(SCK, !rest);
        wire(MOSI, word >> place & 1);
        run_for(o.half);
        in |= (uint32_t)bench_level(b, MISO) << place;
        wire(SCK, late ? rest : !rest);
        run_for(o.half);
        if (!late)
            wire(SCK, rest);
    }
    return in;
}
static uint32_t exchange(uint32_t word) {
    return clocks(word, 0, o.bits);
}

/* The chip is set up and the controller is not talking yet. The clock runs at 1 MHz. */
static void ready(int mode, int bits, uint32_t cr1, uint32_t cr2) {
    rig_start();
    rig_fast();
    o.mode = mode;
    o.bits = bits;
    o.low_first = cr1 & LSBFIRST;
    o.half = NH_US / 2;
    wire(SCK, mode & CPOL);
    wire(MOSI, false);
    wire(NSS, true);
    spi_pins();
    set(SPI1_ + CR2, cr2 | (bits > 8 ? FRAME16 : FRAME8));
    set(SPI1_ + CR1, cr1 | (bits > 8 ? WIDE : 0) | (uint32_t)mode);
    set_bits(SPI1_ + CR1, SPE);
    run_for(NH_US);
}

static uint32_t sr(void) {
    return get(SPI1_ + SR);
}
static void put(uint32_t word) {
    if (o.bits > 8)
        set16(SPI1_ + DR, word);
    else
        set8(SPI1_ + DR, word);
}
static uint32_t take(void) {
    CHECK(sr() & RXNE);
    return o.bits > 8 ? get16(SPI1_ + DR) : get8(SPI1_ + DR);
}

/* All modes, both lengths and both orders: each side has what the other one sent. */
TEST(frames) {
    for (int way = 0; way < 16; way++) {
        ready(way & 3, way & 4 ? 16 : 8, way & 8 ? LSBFIRST : 0, 0);
        uint32_t mask = BIT(o.bits) - 1;
        CHECK(bench_drives(b, MISO) == NH_Z);
        for (uint32_t i = 0; i < 3; i++) {
            uint32_t question = (0x9a5b ^ 0x1357 * i) & mask, answer = (0x3ce1 ^ 0x2461 * i) & mask;
            put(answer);
            select_chip(true);
            CHECK(bench_drives(b, MISO) != NH_Z && !(sr() & (BSY | RXNE)));
            CHECK(exchange(question) == answer);
            CHECK((sr() & (BSY | OVR | TXE)) == TXE);
            CHECK(take() == question && !(sr() & RXNE));
            select_chip(false);
            CHECK(bench_drives(b, MISO) == NH_Z);
        }
        CHECK(bench_drives(b, SCK) == NH_Z && bench_drives(b, MOSI) == NH_Z && bench_drives(b, NSS) == NH_Z);
    }
}

/* TXE comes with the first edge of SCK, RXNE with the last one that reads; BSY is between the two. */
TEST(moments) {
    for (int mode = 0; mode < 4; mode++) {
        ready(mode, 8, 0, 0);
        for (int i = 0; i < DEEP; i++) {
            CHECK(sr() & TXE);
            put(0x80 >> i);
        }
        CHECK(!(sr() & TXE));
        select_chip(true);
        CHECK(!(sr() & (TXE | BSY)));
        clocks(0x5a, 0, 1);
        CHECK((sr() & (TXE | BSY | RXNE)) == (TXE | BSY));
        clocks(0x5a, 1, 6);
        CHECK((sr() & (BSY | RXNE)) == BSY);
        clocks(0x5a, 7, 1);
        CHECK((sr() & (BSY | RXNE)) == RXNE && take() == 0x5a);
    }
}

/* The next answer may be written until the next frame begins, also while the chip stays selected. */
TEST(late_answers) {
    for (int mode = 0; mode < 4; mode++) {
        ready(mode, 8, 0, 0);
        put(0x11);
        select_chip(true);
        CHECK(exchange(1) == 0x11);
        CHECK(take() == 1);
        for (uint32_t i = 0; i < 4; i++) {
            put(0x9d ^ i);
            run_for(NH_US);
            CHECK(exchange(i) == (0x9d ^ i));
            CHECK(take() == i);
        }
    }
}

/* RM: SSM = 1 leaves the pin alone, and SSI selects. */
TEST(selected_by_software) {
    ready(0, 8, SSM | SSI, 0);
    put(0xa7);
    wire(NSS, false);
    exchange(0x33);
    CHECK(bench_drives(b, MISO) == NH_Z && !(sr() & (RXNE | BSY)));
    clear_bits(SPI1_ + CR1, SSI);
    wire(NSS, true);
    CHECK(exchange(0x34) == 0xa7 && take() == 0x34);
    set_bits(SPI1_ + CR1, SSI);
    CHECK(bench_drives(b, MISO) == NH_Z);
}

/* What is not read in time is lost, and the first ones stay. */
TEST(overrun) {
    ready(0, 16, 0, ERRIE);
    enable(IRQ_SPI1);
    select_chip(true);
    for (uint32_t i = 0; i < KEPT; i++) {
        put(i);
        exchange(0x100 + i);
        CHECK(entered() == NO_HANDLER);
    }
    put(0);
    exchange(0x200);
    CHECK(entered() == IRQ_SPI1 && (sr() & OVR));
    for (uint32_t i = 0; i < KEPT; i++)
        CHECK(get16(SPI1_ + DR) == 0x100 + i); /* SR is not read in between: the two together clear OVR */
    CHECK(sr() & OVR);
    CHECK(!(sr() & (OVR | RXNE)));
    leave();
    put(7);
    CHECK(exchange(0x300) == 7 && take() == 0x300);
}

TEST(interrupts) {
    ready(3, 8, 0, RXNEIE);
    enable(IRQ_SPI1);
    put(0x42);
    select_chip(true);
    clocks(0xc1, 0, 7);
    CHECK(entered() == NO_HANDLER);
    clocks(0xc1, 7, 1);
    CHECK(entered() == IRQ_SPI1 && take() == 0xc1);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* Without an underrun flag in the manuals: nothing is told to the program, and the log says it once. */
TEST(nothing_to_say) {
    ready(0, 8, 0, 0);
    put(0x5c);
    select_chip(true);
    CHECK(exchange(1) == 0x5c && !strstr(bench_log(b), "nothing to answer") && take() == 1);
    CHECK(exchange(2) == 0x5c && strstr(bench_log(b), "nothing to answer") && take() == 2);
    CHECK(!(sr() & (OVR | MODF)));
}

TEST(by_dma) {
    enum { FRAMES = 32 };
    ready(1, 8, 0, 0);
    clear_bits(SPI1_ + CR1, SPE);
    for (uint32_t i = 0; i < FRAMES; i++)
        set8(0x20000100 + i, 0xe0 - 3 * i);
    DMA_BOTH(FRAMES, 0x20000100, 0x20000200);
    set_bits(SPI1_ + CR2, 3);
    set_bits(SPI1_ + CR1, SPE);
    run_for(10 * NH_US);
    o.half = 100 * NH_US / 1000;
    select_chip(true);
    for (uint32_t i = 0; i < FRAMES; i++)
        CHECK(exchange(i * 5) == 0xe0 - 3 * i);
    select_chip(false);
    CHECK(!(sr() & (OVR | RXNE | BSY)));
    for (uint32_t i = 0; i < FRAMES; i++)
        CHECK(get8(0x20000200 + i) == i * 5);
}

/* From controller to target and back, as a program may that shares the bus */
TEST(changes_sides) {
    ready(0, 8, 0, 0);
    set(SPI1_ + CR1, SSM | SSI | MSTR | 3 << 3);
    bench_wire(b, SCK, NH_Z);
    bench_wire(b, MOSI, NH_Z);
    bench_wire(b, MISO, NH_HIGH);
    set_bits(SPI1_ + CR1, SPE);
    CHECK(bench_drives(b, SCK) == NH_LOW);
    put(0x99);
    run_for(20 * NH_US);
    CHECK(take() == 0xff);
    clear_bits(SPI1_ + CR1, SPE);
    set(SPI1_ + CR1, 0);
    bench_wire(b, MISO, NH_Z);
    wire(SCK, false);
    wire(MOSI, false);
    set_bits(SPI1_ + CR1, SPE);
    put(0x66);
    select_chip(true);
    CHECK(exchange(0x3d) == 0x66 && take() == 0x3d);
}

TEST(misuse) {
    ready(0, 8, 0, 0);
    put(1);
    select_chip(true);
    clocks(0xff, 0, 3);
    select_chip(false);
    expect_fault("after 3 of the 8 bits");
    put(0x21);
    select_chip(true);
    CHECK(exchange(0x77) == 0x21 && take() == 0x77);
    clocks(0xff, 0, 2);
    clear_bits(SPI1_ + CR1, SPE);
    expect_fault("while a frame is on its way");

    /* The controller rests at the other level. */
    ready(0, 8, 0, 0);
    clear_bits(SPI1_ + CR1, SPE);
    set_bits(SPI1_ + CR1, CPOL);
    set_bits(SPI1_ + CR1, SPE);
    put(1);
    select_chip(true);
    select_chip(false); /* nothing happens as long as there is no clock */
    select_chip(true);
    clocks(0, 0, 1);
    expect_fault("CPOL");

    /* 4 periods of PCLK from NSS to SCK */
    ready(0, 8, 0, 0);
    put(1);
    wire(NSS, false);
    run_for((nh_time)(3.5e12 / PCLK));
    o.half = 0;
    wire(SCK, true);
    expect_fault("4 periods of PCLK");

    ready(0, 8, 0, 0);
    put(1);
    select_chip(true);
    o.half = (nh_time)(0.5e12 / TOO_FAST);
    clocks(0x55, 0, 2);
    expect_fault("is the most");
}

int main(void) {
    RUN(frames);
    RUN(moments);
    RUN(late_answers);
    RUN(selected_by_software);
    RUN(overrun);
    RUN(interrupts);
    RUN(nothing_to_say);
    RUN(by_dma);
    RUN(changes_sides);
    RUN(misuse);
    return verdict();
}
