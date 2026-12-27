/* buses.c - SPI with its two lines joined, and I2C with a target on the bench. RM chapters 13 and 11. */
#include "bus.h"

#define SPI1 0x40013000u
#define SPI2 0x40003800u
enum { SCTRL1 = 0, SCTRL2 = 4, SSTS = 8, SDT = 0xc };
enum { MSTEN = 4, SPIEN = 64, SWCSIL = 256, SWCSEN = 512, FBN = 1 << 11, MDIV3 = 1 << 8, MDIV3EN = 1 << 9 };
enum { SRDBF = 1, STDBE = 2, BF = 128, RDBFIE = 64 };
enum { IRQ_SPI1 = 35, IRQ_SPI2, IRQ_I2C1_EVT = 31, IRQ_I2C2_EVT = 33 };

static int sck, mosi, miso, edges;
static nh_time first, last;

static void joined(int pin, bool high) {
    if (pin == mosi)
        bench_wire(b, miso, high ? NH_HIGH : NH_LOW);
    if (pin != sck)
        return;
    if (!edges++)
        first = bench_now(b);
    last = bench_now(b);
}

static void spi(uint32_t port, uint32_t ctrl1, uint32_t ctrl2) {
    rig_start();
    rig_fast();
    if (ctrl2 & MDIV3EN) /* 60 MHz would be more than DS table 40 allows: buses with half the clock */
        set_bits(CRM_CFG, 4u << 10 | 4u << 13);
    if (port == SPI1) {
        sck = PIN_PA5, mosi = PIN_PA7, miso = PIN_PA6;
        set_bits(CRM_APB2EN, BIT(12));
        for (int bit = 5; bit < 8; bit++)
            pin_function(A, bit, 5);
    } else {
        sck = PIN_PB13, mosi = PIN_PB15, miso = PIN_PB14;
        set_bits(CRM_APB1EN, BIT(14));
        for (int bit = 13; bit < 16; bit++)
            pin_function(B, bit, 5);
    }
    watch(joined);
    set(port + SCTRL2, ctrl2);
    set(port + SCTRL1, ctrl1 | MSTEN | SWCSEN | SWCSIL | SPIEN);
    edges = 0;
}

/* RM 13.4.1 and 13.4.2: PCLK / 2 to PCLK / 1024, and PCLK / 3 */
TEST(rates) {
    for (uint32_t code = 2; code <= 10; code++) {
        uint32_t port = code & 1 ? SPI1 : SPI2;
        bool thirds = code == 10;
        double divider = thirds ? 6 : 2u << code;
        spi(port, (code & 7) << 3 | FBN, thirds ? MDIV3EN : code & 8 ? MDIV3 : 0);
        set(port + SDT, 0xb5c3);
        CHECK(get(port + SSTS) & BF);
        CHECK(wait_bits(port + SSTS, SRDBF, SRDBF, 200 * NH_US));
        CHECK(get(port + SDT) == 0xb5c3 && edges == 32);
        CHECK_NEAR((double)(last - first), 15.5 * divider * 1e12 / FAST, 40);
        rig_end();
    }
    spi(SPI1, 0, 0);
    set(SPI1 + SDT, 1);
    expect_fault("SCK of SPI1 runs at 90.0 MHz, but 40 MHz");
}

TEST(spi_interrupts) {
    spi(SPI2, 3 << 3, RDBFIE);
    enable(IRQ_SPI2);
    set(SPI2 + SDT, 0x77);
    run_for(5 * NH_US);
    CHECK(entered() == IRQ_SPI2 && get(SPI2 + SDT) == 0x77);
    leave();
    spi(SPI1, 3 << 3, RDBFIE);
    enable(IRQ_SPI1);
    set(SPI1 + SDT, 0x78);
    run_for(5 * NH_US);
    CHECK(entered() == IRQ_SPI1 && get(SPI1 + SDT) == 0x78);
    leave();
}

/* Requests 10 to 13 of RM table 9-3 */
TEST(spi_by_dma) {
    enum { MINCM = 128, DTD = 16 };
    for (uint32_t p = 0; p < 2; p++) {
        uint32_t port = p ? SPI2 : SPI1;
        spi(port, 2 << 3, 3);
        for (uint32_t i = 0; i < 8; i++)
            set8(0x20000100 + i, 0x81 + 9 * i);
        channel(1, 10 + 2 * p, port + SDT, 0x20000200, 8, MINCM);
        channel(2, 11 + 2 * p, port + SDT, 0x20000100, 8, MINCM | DTD);
        run_for(10 * NH_US);
        for (uint32_t i = 0; i < 8; i++)
            CHECK(get8(0x20000200 + i) == 0x81 + 9 * i);
        rig_end();
    }
}

/* ------------------------------------------------------------------- I2C */

#define I2C1 0x40005400u
#define I2C2 0x40005800u
enum { ICTRL1 = 0, ICTRL2 = 4, CLKCTRL = 0x10, ISTS_ = 0x18, ICLR = 0x1c, RXDT = 0x24, TXDT = 0x28 };
enum { TDIS = 2, IRDBF = 4, STOPF = 32, ITDC = 64, DIR = 1 << 10, GENSTART = 1 << 13, ASTOPEN = 1 << 25 };
enum { STOPIEN = 32, IDMATEN = 1 << 14, IDMAREN = 1 << 15 };
/* 400 kHz from 180 MHz: DIV = 8, so steps of 50 ns; SCLD 3, SDAD 2, SCLH 14, SCLL 31 */
#define FAST_MODE (8u << 28 | 3 << 20 | 2 << 16 | 14 << 8 | 31)

static void i2c(uint32_t port) {
    rig_start();
    rig_fast();
    bool one = port == I2C1;
    set_bits(CRM_APB1EN, one ? BIT(21) : BIT(22));
    if (one) {
        bus_connect(PIN_PB6, PIN_PB7, 100 * NH_NS);
        set_bits(OMODE(B), 3 << 6);
        pin_function(B, 6, 4);
        pin_function(B, 7, 4);
    } else {
        bus_connect(PIN_PB10, PIN_PB11, 100 * NH_NS);
        set_bits(OMODE(B), 3 << 10);
        pin_function(B, 10, 4);
        pin_function(B, 11, 4);
    }
    bus_target_at(0x44);
    set(port + CLKCTRL, FAST_MODE);
    set(port + ICTRL1, 1);
    CHECK(get(port + ISTS_) == 1);
}

TEST(i2c_by_hand) {
    for (int p = 0; p < 2; p++) {
        uint32_t port = p ? I2C2 : I2C1;
        i2c(port);
        nh_time from = bench_now(b);
        set(port + ICTRL2, 0x44 << 1 | 2 << 16 | GENSTART);
        for (uint32_t i = 0; i < 2; i++) {
            CHECK(wait_bits(port + ISTS_, TDIS, TDIS, NH_MS));
            set(port + TXDT, 0x2c + i);
        }
        CHECK(wait_bits(port + ISTS_, ITDC, ITDC, NH_MS));
        target.gives[0] = 0xe1, target.gives[1] = 0x07;
        set(port + ICTRL1, 1 | STOPIEN);
        enable(p ? IRQ_I2C2_EVT : IRQ_I2C1_EVT);
        set(port + ICTRL2, 0x44 << 1 | 2 << 16 | DIR | ASTOPEN | GENSTART);
        for (uint32_t i = 0; i < 2; i++) {
            CHECK(wait_bits(port + ISTS_, IRDBF, IRDBF, NH_MS));
            CHECK(get(port + RXDT) == target.gives[i]);
        }
        run_for(100 * NH_US);
        CHECK(entered() == (p ? IRQ_I2C2_EVT : IRQ_I2C1_EVT));
        CHECK(get(port + ISTS_) & STOPF);
        set(port + ICLR, STOPF);
        leave();
        bus_saw(from, "S 88+ 2c+ 2d+ S 89+ e1+ 07- P");
        bus_check(from, 400);
        /* RM 11.4.1: SCLL and SCLH count from when the block has seen the edges, which come late. */
        CHECK(bus_measure(from).period > 46 * 50 && bus_measure(from).period < 46 * 50 + 500);
        rig_end();
    }
}

/* Requests 16 to 19 of RM table 9-3 */
TEST(i2c_by_dma) {
    enum { MINCM = 128, DTD = 16 };
    for (uint32_t p = 0; p < 2; p++) {
        uint32_t port = p ? I2C2 : I2C1;
        i2c(port);
        nh_time from = bench_now(b);
        for (uint32_t i = 0; i < 4; i++)
            set8(0x20000100 + i, 0x10 + i), target.gives[i] = (uint8_t)(0xa0 + i);
        set(port + ICTRL1, 1 | IDMATEN | IDMAREN);
        channel(6, 17 + 2 * p, port + TXDT, 0x20000100, 4, MINCM | DTD);
        channel(7, 16 + 2 * p, port + RXDT, 0x20000200, 4, MINCM);
        set(port + ICTRL2, 0x44 << 1 | 4 << 16 | ASTOPEN | GENSTART);
        CHECK(wait_bits(port + ISTS_, STOPF, STOPF, NH_MS));
        set(port + ICLR, STOPF);
        set(port + ICTRL2, 0x44 << 1 | 4 << 16 | DIR | ASTOPEN | GENSTART);
        CHECK(wait_bits(port + ISTS_, STOPF, STOPF, NH_MS));
        run_for(NH_US); /* SDA has to rise */
        bus_saw(from, "S 88+ 10+ 11+ 12+ 13+ P S 89+ a0+ a1+ a2+ a3- P");
        for (uint32_t i = 0; i < 4; i++)
            CHECK(get8(0x20000200 + i) == 0xa0 + i);
        rig_end();
    }
}

int main(void) {
    RUN(rates);
    RUN(spi_interrupts);
    RUN(spi_by_dma);
    RUN(i2c_by_hand);
    RUN(i2c_by_dma);
    return verdict();
}
