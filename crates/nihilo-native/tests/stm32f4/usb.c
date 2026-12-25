/* usb.c - OTG_FS as a device. The computer is played here. RM chapter 34. */
#include "usb_wire.h"

#define REG(offset) (0x50000000u + (offset))
enum { GOTGCTL = 0, GOTGINT = 4, GAHBCFG = 8, GUSBCFG = 0xc, GRSTCTL = 0x10, GINTSTS = 0x14, GINTMSK = 0x18 };
enum { GRXSTSR = 0x1c, GRXSTSP = 0x20, GRXFSIZ = 0x24, DIEPTXF0 = 0x28, GCCFG = 0x38, CID = 0x3c, DIEPTXF1 = 0x104 };
enum { DCFG = 0x800, DCTL = 0x804, DSTS = 0x808, DIEPMSK = 0x810, DOEPMSK = 0x814, DAINT = 0x818, DAINTMSK = 0x81c };
enum { DIEPEMPMSK = 0x834, PCGCCTL = 0xe00 };
#define IN_(n, what) (0x900 + 0x20 * (uint32_t)(n) + (what))
#define OUT_(n, what) (0xb00 + 0x20 * (uint32_t)(n) + (what))
#define FIFO(n) (0x1000 + 0x1000 * (uint32_t)(n))
enum { CTL = 0, INT = 8, TSIZ = 0x10, TXFSTS = 0x18 };
enum { RXFLVL = 1 << 4, GONAKEFF = 1 << 7, ESUSP = 1 << 10, USBSUSP = 1 << 11, USBRST = 1 << 12, ENUMDNE = 1 << 13 };
enum { IEPINT = 1 << 18, OEPINT = 1 << 19 };
#define SRQINT BIT(30)
#define WKUPINT BIT(31)
enum { XFRC = 1, EPDISD = 2, TOC = 8, STUP = 8, ITTXFE = 16, OTEPDIS = 16, STSPHSRX = 32, INEPNE = 64, TXFE = 128 };
#define USBAEP BIT(15)
#define NAKSTS BIT(17)
#define STALL BIT(21)
#define CNAK BIT(26)
#define SNAK BIT(27)
#define SD0PID BIT(28)
#define EPDIS BIT(30)
#define EPENA BIT(31)
#define BULK (2u << 18)
#define PACKETS(n) ((uint32_t)(n) << 19)
enum { IRQ_OTG = 67 };
enum { SENSED = 1 << 19, UNSENSED = 1 << 21, WORKS = 1 << 16 };

static uint32_t reg(uint32_t offset) {
    return get(REG(offset));
}
static void put(uint32_t offset, uint32_t value) {
    set(REG(offset), value);
}

/* 168 MHz from a crystal, and 48 MHz: 8 MHz / 4 * 168 / 2 and / 7 */
static void clocks(uint32_t q) {
    rig_start_with(8e6);
    set(FLASH_ACR, 0x705);
    set_bits(RCC_CR, BIT(16));
    CHECK(wait_bits(RCC_CR, BIT(17), BIT(17), NH_S));
    set(RCC_PLLCFGR, BIT(22) | 4 | 168 << 6 | q << 24);
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_S));
    set(RCC_CFGR, 5u << 10 | 4u << 13 | 2);
    CHECK(wait_bits(RCC_CFGR, 0xc, 8, NH_S));
    set_bits(RCC_AHB1ENR, 1);
    set_bits(RCC_AHB2ENR, BIT(7));
}
static void prepare(void) {
    clocks(7);
    pin_function(A, 11, 10);
    pin_function(A, 12, 10);
    put(GUSBCFG, BIT(30) | 6 << 10);
    put(GAHBCFG, 1);
    put(GRXFSIZ, 64);
    put(DIEPTXF0, 16 << 16 | 64);
    put(DIEPTXF1, 64 << 16 | 80);
    put(DOEPMSK, XFRC | STUP | EPDISD);
    put(DIEPMSK, XFRC | EPDISD);
    put(DAINTMSK, 0x30003);
    put(DCFG, reg(DCFG) | 3);
}
static bool pulls(void) {
    return bench_tuned(b, ELEM_USB_PULL_CLOSED) == 1;
}
static void bus_reset(void) {
    line(NH_LOW, NH_LOW);
    run_for(10 * NH_MS);
    line(NH_HIGH, NH_LOW);
}
static void connect(void) {
    prepare();
    put(GCCFG, WORKS | UNSENSED);
    line(NH_HIGH, NH_LOW);
    run_for(NH_MS);
    bus_reset();
    put(GINTSTS, ~0u);
}

/* RM 34.5.2 */
TEST(states) {
    clocks(7);
    CHECK(reg(GINTSTS) == 0x04000020 && reg(GUSBCFG) == 0xa40 && reg(GRSTCTL) == BIT(31) && reg(CID) == 0x1200);
    CHECK(reg(GRXFSIZ) == 0x200 && reg(DIEPTXF0) == 0x200 && reg(DIEPTXF1) == 0x02000200);
    CHECK(reg(DCFG) == 0x02200000 && reg(IN_(1, INT)) == TXFE && reg(IN_(1, CTL)) == 0);
    CHECK(reg(0x40) == 0x4f54281a && reg(0x48) == 0x229dcd20); /* a core of Synopsys, version 2.81a */
    prepare();
    put(GINTMSK, USBRST | ENUMDNE | ESUSP | USBSUSP | WKUPINT);
    enable(IRQ_OTG);
    /* VBUS makes it appear, and its end makes it go. */
    bench_wire(b, PIN_PA9, NH_LOW);
    put(GCCFG, WORKS | SENSED);
    CHECK(!pulls() && !(reg(GOTGCTL) & BIT(19)));
    bench_wire(b, PIN_PA9, NH_HIGH);
    CHECK(pulls() && (reg(GOTGCTL) & BIT(19)) && (reg(GINTSTS) & SRQINT));
    bench_wire(b, PIN_PA9, NH_LOW);
    CHECK(!pulls() && reg(GOTGINT) == 4);
    put(GCCFG, WORKS | UNSENSED);
    CHECK(pulls());
    put(DCTL, 2);
    CHECK(!pulls());
    put(DCTL, 0);
    CHECK(pulls());
    line(NH_HIGH, NH_LOW);

    nh_time from = bench_now(b);
    CHECK(run_until(rig_runs, NH_S));
    CHECK(wait_bits(REG(GINTSTS), ESUSP, ESUSP, 10 * NH_MS));
    CHECK_NEAR((double)(bench_now(b) - from), 3e9, 1e7);
    CHECK(!(reg(DSTS) & 1) && entered() == IRQ_OTG);
    put(GINTSTS, ESUSP);
    leave();
    CHECK(wait_bits(REG(GINTSTS), USBSUSP, USBSUSP, 10 * NH_MS));
    CHECK_NEAR((double)(bench_now(b) - from), 6e9, 1e7);
    CHECK((reg(DSTS) & 1) && entered() == IRQ_OTG);
    put(GINTSTS, USBSUSP);
    leave();
    /* A reset brings the clock back, as the code of the maker expects, which never clears STPPCLK. */
    put(PCGCCTL, 1);
    CHECK(reg(PCGCCTL) == 0x11);
    line(NH_LOW, NH_LOW);
    run_for(2 * NH_US);
    CHECK(!(reg(GINTSTS) & WKUPINT));
    run_for(NH_US);
    CHECK((reg(GINTSTS) & (WKUPINT | USBRST | ENUMDNE)) == (WKUPINT | USBRST) && entered() == IRQ_OTG);
    CHECK(!(reg(DSTS) & 1) && !reg(PCGCCTL));
    put(GINTSTS, WKUPINT | USBRST);
    leave();
    line(NH_HIGH, NH_LOW);
    CHECK((reg(GINTSTS) & ENUMDNE) && (reg(DSTS) & 6) == 6);
    put(GINTSTS, ENUMDNE);
    leave();
    says(NH_USB_SOF, 0x123, NULL, 0);
    CHECK((reg(DSTS) >> 8 & 0x3fff) == 0x123 && (reg(GINTSTS) & 8));
    /* A reset of the core leaves the transceiver alone, one of the block does not. */
    put(DCTL, 2);
    put(GRSTCTL, 1);
    CHECK(pulls() && reg(GRXFSIZ) == 0x200 && reg(GCCFG) == (WORKS | UNSENSED));
    set(RCC_AHB2RSTR, BIT(7));
    set(RCC_AHB2RSTR, 0);
    CHECK(!pulls() && !reg(GCCFG));
}

static const uint8_t get_descriptor[8] = {0x80, 6, 0, 1, 0, 0, 18, 0};
static const uint8_t set_address[8] = {0, 5, 5, 0, 0, 0, 0, 0};
#define ENTRY(what, bytes, endpoint) ((uint32_t)(what) << 17 | (uint32_t)(bytes) << 4 | (endpoint))
static uint32_t pop(void) {
    return reg(GRXSTSP) & 0x1fffff;
}
static void pop_setup(const uint8_t *was) {
    uint32_t words[2];
    CHECK(reg(GINTSTS) & RXFLVL);
    CHECK((reg(GRXSTSR) & 0x1fffff) == ENTRY(6, 8, 0) && pop() == ENTRY(6, 8, 0));
    words[0] = reg(FIFO(0));
    words[1] = reg(FIFO(0));
    CHECK(!memcmp(words, was, 8));
}

/* RM 34.17.6 */
TEST(control) {
    connect();
    put(OUT_(0, TSIZ), 3u << 29);
    CHECK(gives(NH_USB_SETUP, 0, 0, false, get_descriptor, 8) == NH_USB_ACK);
    CHECK((reg(OUT_(0, TSIZ)) >> 29) == 2);
    CHECK((reg(IN_(0, CTL)) & NAKSTS) && (reg(OUT_(0, CTL)) & NAKSTS));
    pop_setup(get_descriptor);
    /* The end of the stage is told when the computer goes on. */
    CHECK(!(reg(GINTSTS) & RXFLVL) && !(reg(OUT_(0, INT)) & STUP));
    CHECK(asks(0, 0) == NH_USB_NAK);
    CHECK((reg(GINTSTS) & RXFLVL) && !(reg(OUT_(0, INT)) & STUP));
    CHECK(pop() == ENTRY(4, 0, 0) && (reg(OUT_(0, INT)) & STUP));
    CHECK(reg(DAINT) == BIT(16) && (reg(GINTSTS) & OEPINT));
    put(OUT_(0, INT), STUP);
    CHECK(!(reg(GINTSTS) & OEPINT));

    /* 18 bytes: DATA1, and until the acknowledge the same again */
    put(IN_(0, TSIZ), PACKETS(1) | 18);
    put(IN_(0, CTL), EPENA | CNAK);
    CHECK(asks(0, 0) == NH_USB_NAK && (reg(IN_(0, INT)) & ITTXFE)); /* the data are not there yet */
    uint32_t words[5] = {0x03020100, 0x07060504, 0x0b0a0908, 0x0f0e0d0c, 0xffff1110};
    for (int i = 0; i < 5; i++)
        put(FIFO(0), words[i]);
    CHECK((reg(IN_(0, TSIZ)) & 0x7f) == 0 && reg(IN_(0, TXFSTS)) == 11);
    for (int i = 0; i < 2; i++) {
        CHECK(asks(0, 0) == NH_USB_DATA1 && said.length == 18 && !memcmp(said.data, words, 18));
        CHECK(!(reg(IN_(0, INT)) & XFRC));
    }
    CHECK(reg(IN_(0, INT)) & TOC);
    agrees();
    CHECK((reg(IN_(0, INT)) & XFRC) && !(reg(IN_(0, CTL)) & EPENA) && reg(IN_(0, TXFSTS)) == 16);
    CHECK(reg(IN_(0, TSIZ)) == 0 && (reg(GINTSTS) & IEPINT));
    put(IN_(0, INT), ~0u);
    /* Status */
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_NAK && (reg(OUT_(0, INT)) & OTEPDIS));
    put(OUT_(0, TSIZ), 3u << 29 | PACKETS(1) | 64);
    put(OUT_(0, CTL), EPENA | CNAK);
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_ACK);
    CHECK(pop() == (ENTRY(2, 0, 0) | 2 << 15) && pop() == ENTRY(3, 0, 0) && (reg(OUT_(0, INT)) & XFRC));

    /* The address counts after the status that the old one still gets. */
    CHECK(gives(NH_USB_SETUP, 0, 0, false, set_address, 8) == NH_USB_ACK);
    CHECK(asks(0, 0) == NH_USB_NAK);
    pop_setup(set_address);
    CHECK(pop() == ENTRY(4, 0, 0));
    put(DCFG, 5 << 4 | 3);
    put(IN_(0, TSIZ), PACKETS(1));
    put(IN_(0, CTL), EPENA | CNAK);
    CHECK(asks(5, 0) == SILENCE && asks(0, 0) == NH_USB_DATA1 && !said.length);
    agrees();
    CHECK((reg(IN_(0, INT)) & XFRC) && asks(0, 0) == SILENCE && asks(5, 0) == NH_USB_NAK);

    /* STALL lasts until the next SETUP, which is always taken. */
    put(IN_(0, CTL), STALL);
    put(OUT_(0, CTL), STALL);
    CHECK(asks(5, 0) == NH_USB_STALL && gives(NH_USB_OUT, 5, 0, true, "x", 1) == NH_USB_STALL);
    put(IN_(0, CTL), 0);
    CHECK(asks(5, 0) == NH_USB_STALL);
    CHECK(gives(NH_USB_SETUP, 5, 0, false, get_descriptor, 8) == NH_USB_ACK && asks(5, 0) == NH_USB_NAK);
    CHECK(!(reg(IN_(0, CTL)) & STALL));
    says(NH_USB_SETUP, to(5, 1), NULL, 0); /* no other endpoint takes one */
    says(NH_USB_DATA0, 0, get_descriptor, 8);
    CHECK(hears() == SILENCE);
}

static void configured(void) {
    connect();
    put(IN_(1, CTL), USBAEP | BULK | SD0PID | SNAK | 1 << 22 | 64);
    put(OUT_(1, CTL), USBAEP | BULK | SD0PID | SNAK | 64);
    CHECK(reg(IN_(1, CTL)) == (USBAEP | BULK | NAKSTS | 1 << 22 | 64));
}

TEST(sending) {
    configured();
    CHECK(asks(0, 1) == NH_USB_NAK && asks(0, 2) == SILENCE && asks(1, 1) == SILENCE);
    uint32_t words[33];
    for (uint32_t i = 0; i < 33; i++)
        words[i] = 0x01010101 * i;
    put(IN_(1, TSIZ), PACKETS(3) | 130);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    put(DIEPEMPMSK, 2);
    CHECK(reg(DAINT) == 2); /* there is room */
    for (int i = 0; i < 33; i++)
        put(FIFO(1), words[i]);
    CHECK(reg(DAINT) == 0 && reg(IN_(1, TXFSTS)) == 31);
    static const uint8_t sizes[] = {64, 64, 2};
    for (int i = 0; i < 3; i++) {
        CHECK((int)(reg(IN_(1, TSIZ)) >> 19) == 3 - i);
        CHECK(asks(0, 1) == (i & 1 ? NH_USB_DATA1 : NH_USB_DATA0));
        CHECK(said.length == sizes[i] && !memcmp(said.data, words + 16 * i, sizes[i]));
        CHECK(!(reg(IN_(1, INT)) & XFRC));
        agrees();
        /* TXFELVL = 0: half empty is enough */
        CHECK(!!(reg(IN_(1, INT)) & TXFE) == (reg(IN_(1, TXFSTS)) >= 32));
    }
    CHECK((reg(IN_(1, INT)) & XFRC) && asks(0, 1) == NH_USB_NAK);
    put(IN_(1, INT), XFRC);
    /* Nothing at all; global NAK; taken back */
    put(IN_(1, TSIZ), PACKETS(1));
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    put(DCTL, 1 << 7);
    CHECK((reg(GINTSTS) & 1 << 6) && asks(0, 1) == NH_USB_NAK);
    put(DCTL, 1 << 8);
    CHECK(!(reg(GINTSTS) & 1 << 6) && asks(0, 1) == NH_USB_DATA1 && !said.length);
    agrees();
    put(IN_(1, TSIZ), PACKETS(1) | 4);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    put(FIFO(1), 7);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | SNAK);
    CHECK((reg(IN_(1, INT)) & INEPNE) && asks(0, 1) == NH_USB_NAK);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPDIS);
    CHECK((reg(IN_(1, INT)) & EPDISD) && !(reg(IN_(1, CTL)) & (EPENA | EPDIS)));
    put(GRSTCTL, 1 << 6 | 1 << 5);
    CHECK(reg(IN_(1, TXFSTS)) == 64);
    /* STALL, and DATA0 again after it */
    put(IN_(1, CTL), reg(IN_(1, CTL)) | STALL);
    CHECK(asks(0, 1) == NH_USB_STALL);
    put(IN_(1, CTL), (reg(IN_(1, CTL)) & ~STALL) | SD0PID);
    put(IN_(1, TSIZ), PACKETS(1) | 1);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    put(FIFO(1), 'x');
    CHECK(asks(0, 1) == NH_USB_DATA0 && said.length == 1 && said.data[0] == 'x');
    /* After a reset of the bus the endpoint does not exist. */
    bus_reset();
    CHECK(!(reg(IN_(1, CTL)) & USBAEP) && asks(0, 1) == SILENCE);
}

TEST(receiving) {
    configured();
    put(GRXFSIZ, 48);
    uint8_t data[64];
    for (int i = 0; i < 64; i++)
        data[i] = (uint8_t)(3 * i);
    CHECK(gives(NH_USB_OUT, 0, 1, false, data, 64) == NH_USB_NAK);
    put(OUT_(1, TSIZ), PACKETS(3) | 192);
    put(OUT_(1, CTL), reg(OUT_(1, CTL)) | EPENA | CNAK);
    put(GINTMSK, RXFLVL);
    enable(IRQ_OTG);
    says(NH_USB_SOF, 0x7f5, NULL, 0);
    CHECK(gives(NH_USB_OUT, 0, 1, false, data, 64) == NH_USB_ACK && entered() == IRQ_OTG);
    leave();
    put(GINTMSK, 0);
    /* The acknowledge was not heard: the same again is dropped. */
    CHECK(gives(NH_USB_OUT, 0, 1, false, data, 64) == NH_USB_ACK);
    CHECK((reg(OUT_(1, TSIZ)) >> 19) == 2 && (reg(OUT_(1, TSIZ)) & 0x7ffff) == 192);
    CHECK(gives(NH_USB_OUT, 0, 1, true, data, 64) == NH_USB_ACK);
    /* 48 words, of which 2 * 17 are taken: no third */
    CHECK(gives(NH_USB_OUT, 0, 1, false, data, 64) == NH_USB_NAK);
    CHECK(reg(GRXSTSP) == (5u << 21 | ENTRY(2, 64, 1)));
    for (uint32_t i = 0; i < 16; i++)
        CHECK(reg(FIFO(1)) == (0x09060300 + 0x0c0c0c0c * i) % (1ull << 32) || i > 6);
    CHECK((reg(OUT_(1, TSIZ)) & 0x7ffff) == 128);
    CHECK(gives(NH_USB_OUT, 0, 1, false, data, 5) == NH_USB_ACK);
    CHECK(gives(NH_USB_OUT, 0, 1, true, data, 5) == NH_USB_NAK); /* a short one ends the transfer */
    CHECK(pop() == (ENTRY(2, 64, 1) | 2 << 15));
    for (int i = 0; i < 16; i++)
        reg(FIFO(0));
    CHECK(pop() == ENTRY(2, 5, 1) && reg(FIFO(0)) == 0x09060300 && (reg(FIFO(0)) & 0xff) == 12);
    CHECK((reg(OUT_(1, TSIZ)) & 0x7ffff) == 59 && !(reg(OUT_(1, INT)) & XFRC) && (reg(OUT_(1, CTL)) & EPENA));
    CHECK(pop() == ENTRY(3, 0, 1) && (reg(OUT_(1, INT)) & XFRC) && !(reg(OUT_(1, CTL)) & EPENA));
    CHECK(!(reg(GINTSTS) & RXFLVL));

    /* Disabled the way the manual wants it */
    put(OUT_(1, TSIZ), PACKETS(1) | 64);
    put(OUT_(1, CTL), reg(OUT_(1, CTL)) | EPENA | CNAK);
    put(DCTL, 1 << 9);
    CHECK(gives(NH_USB_OUT, 0, 1, true, data, 5) == NH_USB_NAK && !(reg(GINTSTS) & GONAKEFF));
    CHECK(pop() == ENTRY(1, 0, 0) && (reg(GINTSTS) & GONAKEFF));
    put(OUT_(1, CTL), reg(OUT_(1, CTL)) | EPDIS | SNAK);
    CHECK((reg(OUT_(1, INT)) & EPDISD) && !(reg(OUT_(1, CTL)) & EPENA));
    put(DCTL, 1 << 10);
    CHECK(!(reg(GINTSTS) & GONAKEFF));

    /* Room for just what comes, and a reset that ends the transfer */
    put(OUT_(1, TSIZ), PACKETS(1) | 5);
    put(OUT_(1, CTL), reg(OUT_(1, CTL)) | EPENA | CNAK);
    CHECK(gives(NH_USB_OUT, 0, 1, true, data, 6) == SILENCE);
    expect_fault("6 bytes come to the OUT endpoint 1, which has been enabled for 5");
    CHECK(gives(NH_USB_OUT, 0, 1, true, data, 5) == NH_USB_ACK);
    CHECK(pop() == (ENTRY(2, 5, 1) | 2 << 15) && (reg(FIFO(0)), reg(FIFO(0)) & 0xff) == 12 && pop() == ENTRY(3, 0, 1));
    put(OUT_(1, TSIZ), PACKETS(1) | 64);
    put(OUT_(1, CTL), reg(OUT_(1, CTL)) | EPENA | CNAK);
    bus_reset();
    CHECK(!(reg(OUT_(1, CTL)) & (EPENA | USBAEP)));
    put(OUT_(1, TSIZ), PACKETS(1) | 64);

    /* Data for a request, and the turn to its status */
    static const uint8_t coding[8] = {0x21, 0x20, 0, 0, 0, 0, 7, 0};
    CHECK(gives(NH_USB_SETUP, 0, 0, false, coding, 8) == NH_USB_ACK);
    pop_setup(coding);
    put(OUT_(0, TSIZ), PACKETS(1) | 64);
    put(OUT_(0, CTL), EPENA | CNAK);
    CHECK(gives(NH_USB_OUT, 0, 0, true, data, 7) == NH_USB_ACK && !(reg(OUT_(0, INT)) & STSPHSRX));
    CHECK(asks(0, 0) == NH_USB_NAK && (reg(OUT_(0, INT)) & STSPHSRX));
    while (reg(GINTSTS) & RXFLVL)
        for (uint32_t words_left = (reg(GRXSTSP) >> 4 & 0x7ff) + 3; words_left > 3; words_left -= 4)
            reg(FIFO(0));
    /* The empty packet of a status needs no room. */
    put(OUT_(0, TSIZ), 3u << 29 | PACKETS(1));
    put(OUT_(0, CTL), EPENA | CNAK);
    CHECK(gives(NH_USB_SETUP, 0, 0, false, get_descriptor, 8) == NH_USB_ACK);
    put(OUT_(0, CTL), EPENA | CNAK);
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_ACK);
}

/* Whatever the manual forbids or the model leaves out is told. */
TEST(mistakes) {
    clocks(8);
    pin_function(A, 11, 10);
    pin_function(A, 12, 10);
    no_fault();
    put(GCCFG, WORKS | UNSENSED);
    expect_fault("42.00 MHz");
    rig_start();
    rig_fast();
    set_bits(RCC_AHB2ENR, BIT(7));
    pin_function(A, 11, 10);
    pin_function(A, 12, 10);
    put(GCCFG, WORKS | UNSENSED);
    expect_fault("a crystal is needed");

    configured();
    put(GUSBCFG, BIT(30) | 5 << 10);
    put(IN_(1, TSIZ), PACKETS(1));
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    no_fault();
    asks(0, 1);
    expect_fault("TRDT");
    agrees();
    put(IN_(1, TSIZ), PACKETS(1) | 65);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    expect_fault("65 bytes in 1 packets of at most 64");
    put(IN_(1, TSIZ), PACKETS(1));
    put(FIFO(1), 1);
    expect_fault("is written, but has got all bytes");
    reg(GRXSTSP);
    expect_fault("RXFLVL = 0");
    reg(FIFO(0));
    expect_fault("has no more data");
    put(OUT_(1, CTL), reg(OUT_(1, CTL)) | EPDIS);
    expect_fault("GONAKEFF = 0");
    put(DIEPTXF1, 64 << 16 | 70);
    put(IN_(1, TSIZ), PACKETS(1));
    put(IN_(0, TSIZ), PACKETS(1));
    put(IN_(0, CTL), EPENA | CNAK);
    no_fault();
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    expect_fault("FIFOs 2 and 1 of OTG_FS overlap");
    get16(REG(GCCFG));
    expect_fault("only 32 are allowed");
    put(GUSBCFG, BIT(29));
    expect_fault("as a host");
    put(OUT_(2, CTL), USBAEP | 1u << 18 | 64);
    expect_fault("isochronous");
}

/* What ST's library does on its way: it clears more sizes of FIFOs than there are, and says the speed last. */
TEST(as_the_library_of_the_maker) {
    configured();
    /* The FIFO is filled before the endpoint is enabled. */
    put(IN_(1, TSIZ), PACKETS(1) | 6);
    put(FIFO(1), 0x64636261);
    put(FIFO(1), 0x6665);
    put(IN_(1, CTL), reg(IN_(1, CTL)) | EPENA | CNAK);
    asks(0, 1);
    CHECK(said.length == 6 && !memcmp(said.data, "abcdef", 6));
    agrees();
    CHECK(reg(IN_(1, INT)) & XFRC);
    /* The endpoint 0 gets another size while it waits. */
    put(OUT_(0, TSIZ), 3u << 29 | PACKETS(1) | 64);
    put(OUT_(0, CTL), EPENA | CNAK);
    put(OUT_(0, TSIZ), 0);
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_NAK);
    put(OUT_(0, TSIZ), 3u << 29 | PACKETS(1) | 24);
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_ACK);
    no_fault();

    prepare();
    put(0x110, 0);
    put(0x13c, 0);
    put(0x110, 1);
    expect_fault("no such register at offset 0x110");
    CHECK(reg(IN_(5, CTL)) == 0);
    put(IN_(5, TSIZ), 0);
    put(IN_(5, INT), 0xfb7f);
    put(OUT_(4, CTL), 0);
    put(OUT_(4, CTL), USBAEP);
    expect_fault("no such register at offset 0xb80");
    /* 08-14: STM32CubeF4 stm32f4xx_ll_usb.c USB_DeactivateEndpoint() clears DEACHMSK (0x83c) on OTG_FS. */
    prepare();
    CHECK(reg(0x83c) == 0);
    put(0x83c, reg(0x83c) & ~(1u << 1));
    no_fault();
    put(0x83c, 1u);
    expect_fault("no such register at offset 0x83c");
    put(DCFG, 0);
    put(GCCFG, WORKS | UNSENSED);
    line(NH_HIGH, NH_LOW);
    bus_reset();
    expect_fault("DSPD in OTG_FS_DCFG");
}

/* RM 5.3.4: the clock of 48 MHz stands still then, and what the computer says would be lost. */
TEST(no_stop) {
    connect();
    set_bits(RCC_APB1ENR, BIT(28));
    set(0xe000ed10u, 4); /* SLEEPDEEP */
    wfi();
    expect_fault("USB in a Stop mode");
}

int main(void) {
    RUN(no_stop);
    RUN(as_the_library_of_the_maker);
    RUN(states);
    RUN(control);
    RUN(sending);
    RUN(receiving);
    RUN(mistakes);
    return verdict();
}
