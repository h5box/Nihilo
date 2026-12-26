/* usb.c - USB as a device. The computer is played here. DS 12.7. */
#include "usb_wire.h"

#define RAM(offset) (0x50100000u + (uint32_t)(offset))
#define REG(offset) (0x50110000u + (offset))
enum { ADDRESS = 0, MAIN = 0x40, SOF_RD = 0x48, SIE_CTRL = 0x4c, STATUS = 0x50, DONE = 0x58, WHICH = 0x5c };
enum {
    INT_EP_CTRL = 0x54,
    EP_ABORT = 0x60,
    EP_ABORTED = 0x64,
    STALL_ARM = 0x68,
    STALL_NAK = 0x70,
    MUXING = 0x74,
    PWR = 0x78,
    TUNING = 0x88
};
enum { RAW = 0x8c, MASK = 0x90, FORCE = 0x94, ASKS = 0x98, STAMP_RAW = 0x100, STAMP_LAST = 0x104 };
enum { TX_ERROR = 0x10c, RX_ERROR = 0x110 };
/* MAIN_CTRL and SIE_CTRL */
enum { ENABLED = 1, HOST = 2, ISOLATED = 4 };
enum { DOWN = 1 << 15, UP = 1 << 16, WEAK = 1 << 17, OFF = 1 << 18, STOPS = 1 << 19, EP0_EACH = 1 << 29 };
/* SIE_STATUS */
enum { VBUS = 1, SUSPENDED = 1 << 4, RESUME = 1 << 11, SHORT = 1 << 12, CONNECTED = 1 << 16, SETUP = 1 << 17 };
enum { COMPLETE = 1 << 18, BUS_RESET = 1 << 19, WRONG = 1 << 23, CRC = 1 << 24, TIMEOUT = 1 << 27, ACKED = 1 << 30 };
#define SEQUENCE BIT(31)
/* Interrupts */
enum { I_BUFFER = 1 << 4, I_BUS_RESET = 1 << 12, I_CONNECTION = 1 << 13, I_SUSPEND = 1 << 14, I_RESUME = 1 << 15 };
enum { I_SETUP = 1 << 16, I_SOF = 1 << 17, I_ABORTED = 1 << 18, I_STALL_NAK = 1 << 19, IRQ_USB = 14 };
/* Endpoints */
#define ENABLE BIT(31)
#define DOUBLE BIT(30)
#define EACH BIT(29)
#define PAIRS BIT(28)
#define BULK (2u << 26)
enum { TELLS_STALL = 1 << 17, TELLS_NAK = 1 << 16 };
enum { FULL = 1 << 15, LAST = 1 << 14, DATA1 = 1 << 13, FROM_FIRST = 1 << 12, STALL = 1 << 11, READY = 1 << 10 };
#define CONTROL_IN(n) RAM(8 * (n))
#define CONTROL_OUT(n) RAM(8 * (n) + 4)
#define BUFFER_IN(n) RAM(0x80 + 8 * (n))
#define BUFFER_OUT(n) RAM(0x84 + 8 * (n))

static uint32_t reg(uint32_t offset) {
    return get(REG(offset));
}
static void put(uint32_t offset, uint32_t value) {
    set(REG(offset), value);
}
static double tuned(int element) {
    return bench_tuned(b, element);
}
static bool pulls(void) {
    return tuned(ELEM_USB_PULL_CLOSED) == 1;
}

static void prepare(void) {
    rig_start();
    rig_ram();
    rig_fast();
    set(CLK_USB_CTRL, BIT(11)); /* PLL_USB */
    set(CLK_USB_DIV, BIT(16));
    unreset(BIT(6) | BIT(9) | BIT(28));
}
static void bus_reset(void) {
    line(NH_LOW, NH_LOW);
    run_for(10 * NH_MS);
    line(NH_HIGH, NH_LOW);
}
static void connect(void) {
    prepare();
    put(MUXING, 1 | 8);
    put(PWR, 4 | 8);
    put(MAIN, ENABLED);
    put(SIE_CTRL, EP0_EACH | UP);
    line(NH_HIGH, NH_LOW);
    run_for(NH_MS);
    bus_reset();
    put(STATUS, ~0u);
}
static void fill(uint32_t offset, const void *data, size_t n) {
    for (size_t i = 0; i < n; i++)
        set8(RAM(offset + i), ((const uint8_t *)data)[i]);
}
static bool holds(uint32_t offset, const void *data, size_t n) {
    for (size_t i = 0; i < n; i++)
        if (get8(RAM(offset + i)) != ((const uint8_t *)data)[i])
            return false;
    return true;
}

TEST(states) {
    prepare();
    CHECK(reg(MAIN) == ISOLATED && reg(SIE_CTRL) == DOWN && reg(MUXING) == 1 && reg(TUNING) == 0xf8);
    CHECK(reg(0x6c) == 0x00100010 && reg(0x84) == 0x1f1f);
    /* DS 12.7.2.2.1: the wires are held down until the latches open. */
    CHECK(tuned(ELEM_USB_DP_DOWN_CLOSED) == 1 && tuned(ELEM_USB_DM_DOWN_CLOSED) == 1);
    put(MASK, I_BUS_RESET | I_SUSPEND | I_RESUME | I_CONNECTION);
    enable(IRQ_USB);
    CHECK(run_until(rig_runs, NH_S));

    /* The pull-up needs open latches and VBUS, here at GPIO1. */
    set(PADS_GPIO(1), 0x40);
    set(IO_CTRL(1), 10);
    put(SIE_CTRL, UP);
    CHECK(!pulls() && tuned(ELEM_USB_DP_DOWN_CLOSED) == 1);
    put(MAIN, ENABLED);
    CHECK(!pulls() && tuned(ELEM_USB_DP_DOWN_CLOSED) == 0 && !(reg(STATUS) & (VBUS | CONNECTED)));
    bench_wire(b, PIN_GPIO1, NH_HIGH);
    CHECK(pulls() && (reg(STATUS) & (VBUS | CONNECTED)) == (VBUS | CONNECTED));
    CHECK(reg(ASKS) == I_CONNECTION && entered() == IRQ_USB);
    put(STATUS, CONNECTED);
    CHECK(!reg(ASKS));
    leave();
    /* The other of the two resistors, and none */
    on(REG(SIE_CTRL), WEAK);
    CHECK(!pulls() && tuned(ELEM_USB_WEAK_PULL_CLOSED) == 1);
    off(REG(SIE_CTRL), WEAK);
    on(REG(SIE_CTRL), OFF);
    CHECK(!pulls());
    off(REG(SIE_CTRL), OFF);
    CHECK(pulls());
    bench_wire(b, PIN_GPIO1, NH_LOW);
    CHECK(!pulls() && !(reg(STATUS) & CONNECTED));
    put(PWR, 4 | 8); /* the program says so */
    CHECK(pulls());
    put(STATUS, CONNECTED);
    (void)entered();
    leave();

    /* USB 2.0, 7.1.7.6 */
    line(NH_HIGH, NH_LOW);
    nh_time from = bench_now(b);
    CHECK((reg(STATUS) >> 2 & 3) == 1);
    CHECK(wait_bits(REG(STATUS), SUSPENDED, SUSPENDED, 10 * NH_MS));
    CHECK_NEAR((double)(bench_now(b) - from), 3e9, 1e7);
    CHECK(reg(ASKS) == I_SUSPEND && entered() == IRQ_USB);
    put(STATUS, SUSPENDED); /* that only clears the interrupt */
    CHECK((reg(STATUS) & SUSPENDED) && !reg(ASKS));
    leave();
    /* 7.1.7.5: a reset, which wakes it first */
    line(NH_LOW, NH_LOW);
    CHECK(!(reg(STATUS) & SUSPENDED) && reg(ASKS) == (I_SUSPEND | I_RESUME));
    run_for(2 * NH_US);
    CHECK(!(reg(STATUS) & BUS_RESET));
    run_for(NH_US);
    CHECK((reg(STATUS) & BUS_RESET) && !(reg(STATUS) >> 2 & 3));
    put(STATUS, BUS_RESET | SUSPENDED | RESUME);
    CHECK(!reg(ASKS));
    run_for(20 * NH_MS); /* once, however long it lasts, and that is no rest */
    CHECK(!reg(ASKS));
    line(NH_HIGH, NH_LOW);
    /* A frame a millisecond keeps it awake. */
    for (uint32_t i = 0; i < 6; i++) {
        says(NH_USB_SOF, 0x123 + i, NULL, 0);
        CHECK(reg(RAW) & I_SOF);
        CHECK(reg(SOF_RD) == 0x123 + i && !(reg(RAW) & I_SOF));
        run_for(NH_MS);
    }
    CHECK(!(reg(STATUS) & SUSPENDED));
    CHECK_NEAR(reg(STAMP_RAW) - reg(STAMP_LAST) & 0x1fffff, 48000, 20);

    /* A reset of the block takes the pull-up away. */
    on(RESETS_RESET, BIT(28));
    CHECK(!pulls() && tuned(ELEM_USB_DP_DOWN_CLOSED) == 1);
    unreset(BIT(28));
    CHECK(!pulls() && reg(SIE_CTRL) == DOWN && !reg(PWR));
}

/* DS 12.7.3.7: bytes, halves and words */
TEST(memory) {
    prepare();
    set(RAM(0x200), 0x03020100);
    set8(RAM(0x201), 0xaa);
    set16(RAM(0x202), 0xbbcc);
    CHECK(get(RAM(0x200)) == 0xbbccaa00 && get8(RAM(0x203)) == 0xbb && get16(RAM(0x200)) == 0xaa00);
    set(RAM(0xffc), 7);
    CHECK(get(RAM(0xffc)) == 7);
    set(RAM(0x2200), 1);
    expect_fault("no addresses that set or clear bits");
    prepare();
    set(RAM(0x201), 1);
    expect_fault("not aligned");
}

static const uint8_t get_descriptor[8] = {0x80, 6, 0, 1, 0, 0, 18, 0};

/* DS 12.7.3.8.1 */
TEST(control) {
    connect();
    CHECK(asks(0, 0) == NH_USB_NAK && asks(5, 0) == SILENCE);
    CHECK(gives(NH_USB_SETUP, 0, 0, false, get_descriptor, 8) == NH_USB_ACK);
    CHECK((reg(STATUS) & SETUP) && (reg(RAW) & I_SETUP) && holds(0, get_descriptor, 8));
    off(REG(STATUS), SETUP); /* any way to write it clears */
    CHECK(!(reg(RAW) & I_SETUP));
    CHECK(gives(NH_USB_SETUP, 0, 0, true, get_descriptor, 8) == SILENCE && (reg(STATUS) & SEQUENCE));
    CHECK(gives(NH_USB_SETUP, 0, 1, false, get_descriptor, 8) == SILENCE);

    /* 18 bytes: DATA1, and until the acknowledge the same again */
    uint8_t data[18];
    for (uint8_t i = 0; i < 18; i++)
        data[i] = (uint8_t)(i * 5);
    fill(0x100, data, 18);
    set(BUFFER_IN(0), FULL | LAST | DATA1 | 18);
    CHECK(asks(0, 0) == NH_USB_NAK);
    set(BUFFER_IN(0), FULL | LAST | DATA1 | READY | 18);
    for (int i = 0; i < 2; i++) {
        CHECK(asks(0, 0) == NH_USB_DATA1 && said.length == 18 && !memcmp(said.data, data, 18));
        CHECK(!reg(DONE) && !(reg(STATUS) & COMPLETE));
    }
    /* The first one ended in silence. */
    CHECK((reg(STATUS) & (TIMEOUT | WRONG)) == (TIMEOUT | WRONG) && reg(TX_ERROR) == 1);
    agrees();
    CHECK(reg(DONE) == 1 && (reg(STATUS) & (COMPLETE | ACKED)) == (COMPLETE | ACKED));
    CHECK(get(BUFFER_IN(0)) == (LAST | DATA1 | 18));
    put(DONE, 1);
    put(TX_ERROR, 1);
    CHECK(!reg(DONE) && !reg(TX_ERROR) && asks(0, 0) == NH_USB_NAK);
    /* Without another word the silence ends by itself. */
    set(BUFFER_IN(0), FULL | DATA1 | READY);
    CHECK(asks(0, 0) == NH_USB_DATA1 && !said.length && !reg(TX_ERROR));
    run_for(5 * NH_US);
    CHECK(reg(TX_ERROR) == 1);
    agrees(); /* too late */
    CHECK(!reg(DONE) && (get(BUFFER_IN(0)) & READY));

    /* Status, with the shortest packet of all */
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_NAK);
    set(BUFFER_OUT(0), LAST | DATA1 | READY | 64);
    CHECK(gives(NH_USB_OUT, 0, 0, true, NULL, 0) == NH_USB_ACK);
    CHECK(reg(DONE) == 2 && get(BUFFER_OUT(0)) == (FULL | LAST | DATA1) && (reg(STATUS) & SHORT));
    put(DONE, 2);

    /* A STALL needs its second bit, which the next SETUP takes away. */
    set(BUFFER_IN(0), STALL);
    set(BUFFER_OUT(0), STALL);
    CHECK(asks(0, 0) == NH_USB_NAK);
    put(STALL_ARM, 3);
    CHECK(asks(0, 0) == NH_USB_STALL && gives(NH_USB_OUT, 0, 0, true, "x", 1) == NH_USB_STALL);
    CHECK(!reg(STALL_NAK));
    on(REG(SIE_CTRL), BIT(31));
    CHECK(asks(0, 0) == NH_USB_STALL && reg(STALL_NAK) == 1 && (reg(RAW) & I_STALL_NAK));
    put(STALL_NAK, 1);
    CHECK(gives(NH_USB_SETUP, 0, 0, false, get_descriptor, 8) == NH_USB_ACK && !reg(STALL_ARM));
    CHECK(asks(0, 0) == NH_USB_NAK && !reg(STALL_NAK));
    on(REG(SIE_CTRL), BIT(27));
    CHECK(asks(0, 0) == NH_USB_NAK && reg(STALL_NAK) == 1);

    put(ADDRESS, 5);
    CHECK(asks(0, 0) == SILENCE && asks(5, 0) == NH_USB_NAK);
    nh_msg bad = {.id = NH_USB_IN | 5 << 8, .bit_ps = NH_USB_BIT_PS, .flags = NH_BAD};
    bench_tell(b, USB_PORT, &bad);
    CHECK(hears() == SILENCE && (reg(STATUS) & CRC));
}

/* DS 12.7.3.8.2, with one buffer and with two */
TEST(sending) {
    connect();
    uint8_t data[128];
    for (int i = 0; i < 128; i++)
        data[i] = (uint8_t)(i * 3);
    CHECK(asks(0, 3) == SILENCE);
    set(CONTROL_IN(3), ENABLE | EACH | BULK | 0x340);
    CHECK(asks(0, 3) == NH_USB_NAK && !reg(STALL_NAK));
    set(CONTROL_IN(3), ENABLE | EACH | BULK | TELLS_NAK | TELLS_STALL | 0x340);
    CHECK(asks(0, 3) == NH_USB_NAK && reg(STALL_NAK) == 1 << 6);
    put(STALL_NAK, ~0u);
    set(BUFFER_IN(3), STALL);
    CHECK(asks(0, 3) == NH_USB_STALL && reg(STALL_NAK) == 1 << 6);
    fill(0x340, data, 64);
    set(BUFFER_IN(3), FULL | READY | 64);
    CHECK(asks(0, 3) == NH_USB_DATA0 && said.length == 64 && !memcmp(said.data, data, 64));
    put(MASK, I_BUFFER);
    enable(IRQ_USB);
    agrees();
    CHECK(run_until(rig_runs, NH_S) && entered() == IRQ_USB);
    CHECK(reg(DONE) == 1 << 6 && !(reg(WHICH) & 1 << 6) && !(reg(STATUS) & COMPLETE));
    off(REG(DONE), 1 << 6);
    CHECK(!reg(ASKS));
    leave();

    /* Both buffers at once: they go out in turns, and the second one is told once the first has been cleared. */
    set(CONTROL_IN(3), ENABLE | DOUBLE | EACH | BULK | 0x340);
    fill(0x340, data, 128);
    set(BUFFER_IN(3), (uint32_t)(FULL | LAST | DATA1 | READY | 60) << 16 | FULL | FROM_FIRST | READY | 64);
    CHECK(asks(0, 3) == NH_USB_DATA0 && said.length == 64 && !memcmp(said.data, data, 64));
    agrees();
    CHECK(get(BUFFER_IN(3)) == ((uint32_t)(FULL | LAST | DATA1 | READY | 60) << 16 | 64));
    CHECK(asks(0, 3) == NH_USB_DATA1 && said.length == 60 && !memcmp(said.data, data + 64, 60));
    agrees();
    CHECK(get(BUFFER_IN(3)) == ((uint32_t)(LAST | DATA1 | 60) << 16 | 64) && (reg(STATUS) & COMPLETE));
    CHECK(reg(DONE) == 1 << 6 && !(reg(WHICH) & 1 << 6));
    put(DONE, 1 << 6);
    CHECK(reg(DONE) == 1 << 6 && (reg(WHICH) & 1 << 6));
    put(DONE, 1 << 6);
    CHECK(!reg(DONE) && asks(0, 3) == NH_USB_NAK);
    /* An interrupt for every two */
    set(CONTROL_IN(3), ENABLE | DOUBLE | PAIRS | BULK | 0x340);
    set(BUFFER_IN(3), (uint32_t)(FULL | DATA1 | READY) << 16 | FULL | FROM_FIRST | READY);
    CHECK(asks(0, 3) == NH_USB_DATA0);
    agrees();
    CHECK(!reg(DONE) && asks(0, 3) == NH_USB_DATA1);
    agrees();
    CHECK(reg(DONE) == 1 << 6);

    /* Taken back: at once, or when what is under way is over */
    put(DONE, ~0u);
    set(BUFFER_IN(3), FULL | FROM_FIRST | READY);
    put(EP_ABORT, 1 << 6);
    CHECK(reg(EP_ABORTED) == 1 << 6 && (reg(RAW) & I_ABORTED) && asks(0, 3) == NH_USB_NAK);
    put(EP_ABORTED, 1 << 6);
    put(EP_ABORT, 0);
    CHECK(!reg(EP_ABORTED) && asks(0, 3) == NH_USB_DATA0);
    on(REG(EP_ABORT), 1 << 6);
    CHECK(!reg(EP_ABORTED));
    agrees();
    CHECK(reg(EP_ABORTED) == 1 << 6 && !(get(BUFFER_IN(3)) & READY));
}

/* DS 12.7.3.8.3 */
TEST(receiving) {
    connect();
    uint8_t data[64];
    for (int i = 0; i < 64; i++)
        data[i] = (uint8_t)(200 - i);
    CHECK(gives(NH_USB_OUT, 0, 2, false, data, 64) == SILENCE);
    set(CONTROL_OUT(2), ENABLE | DOUBLE | EACH | BULK | 0x400);
    CHECK(gives(NH_USB_OUT, 0, 2, false, data, 64) == NH_USB_NAK);
    set(BUFFER_OUT(2), (uint32_t)(DATA1 | READY | 64) << 16 | FROM_FIRST | READY | 64);
    CHECK(gives(NH_USB_OUT, 0, 2, false, data, 64) == NH_USB_ACK && holds(0x400, data, 64));
    CHECK(get(BUFFER_OUT(2)) == ((uint32_t)(DATA1 | READY | 64) << 16 | FULL | 64) && !(reg(STATUS) & SHORT));
    /* The same again, because its acknowledge was lost */
    CHECK(gives(NH_USB_OUT, 0, 2, false, data, 64) == NH_USB_ACK);
    CHECK((reg(STATUS) & SEQUENCE) && reg(RX_ERROR) == 1 << 5 && !(reg(WHICH) & 1 << 5));
    put(RX_ERROR, ~0u);
    CHECK(!reg(RX_ERROR));
    CHECK(gives(NH_USB_OUT, 0, 2, true, data + 1, 63) == NH_USB_ACK && holds(0x440, data + 1, 63));
    CHECK(get(BUFFER_OUT(2)) == ((uint32_t)(FULL | DATA1 | 63) << 16 | FULL | 64) && (reg(STATUS) & SHORT));
    put(DONE, 1 << 5);
    CHECK(reg(DONE) == 1 << 5 && (reg(WHICH) & 1 << 5));
    put(DONE, 1 << 5);
    /* After a short packet the next one waits for the program, even if the other buffer is free. */
    set(BUFFER_OUT(2), (uint32_t)(DATA1 | READY | 64) << 16 | FROM_FIRST | READY | 64);
    CHECK(gives(NH_USB_OUT, 0, 2, false, data, 3) == NH_USB_ACK);
    CHECK(gives(NH_USB_OUT, 0, 2, true, data, 3) == NH_USB_NAK);
    set(BUFFER_OUT(2), READY | FROM_FIRST | DATA1 | 8);
    CHECK(gives(NH_USB_OUT, 0, 2, true, data, 9) == NH_USB_ACK);
    expect_fault("9 bytes come to the OUT endpoint 2");
    CHECK(get(BUFFER_OUT(2)) == (FULL | DATA1 | 8));
    set(BUFFER_OUT(2), STALL);
    CHECK(gives(NH_USB_OUT, 0, 2, true, data, 9) == NH_USB_STALL);
}

TEST(says_what_is_wrong) {
    prepare();
    put(MAIN, ENABLED | HOST);
    expect_fault("USB as a host");
    put(MAIN, 0);
    put(SIE_CTRL, 1 << 12);
    expect_fault("waking the host");
    put(MUXING, 0x10);
    expect_fault("its pins as GPIO");
    put(MUXING, 1);
    put(TUNING, 0);
    expect_fault("LINESTATE_TUNING");
    put(TUNING, 0xf8);
    /* DS 12.7: only a host asks these endpoints. */
    put(INT_EP_CTRL, 0xfffe);
    CHECK(reg(INT_EP_CTRL) == 0xfffe);
    no_fault();
    get(REG(0x120));
    expect_fault("no such register at offset 0x120");
    connect();
    set(CONTROL_IN(1), ENABLE | EACH | BULK | 0xfc0);
    set(BUFFER_IN(1), FULL | READY | 65);
    CHECK(asks(0, 1) == SILENCE);
    expect_fault("a buffer of 65 bytes");
    set(CONTROL_IN(1), ENABLE | EACH | 1 << 26 | 0xfc0);
    CHECK(asks(0, 1) == SILENCE);
    expect_fault("isochronous");
    set(CLK_USB_DIV, 2 << 16);
    CHECK(asks(0, 0) == NH_USB_NAK);
    expect_fault("clk_usb is 24.00 MHz");
    set(CLK_USB_DIV, 1 << 16);
    set(CLK_SYS_DIV, 3 << 16);
    CHECK(asks(0, 0) == NH_USB_NAK);
    expect_fault("RP2350-E12");
}

int main(void) {
    RUN(states);
    RUN(memory);
    RUN(control);
    RUN(sending);
    RUN(receiving);
    RUN(says_what_is_wrong);
    return verdict();
}
