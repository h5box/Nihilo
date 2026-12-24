/* usb.c - the USB device against a host that sends one packet after another, and the clock recovery
 * system that lives on its frames. RM chapters 45 and 8. */
#include "rig.h"

#include <math.h>
#include <string.h>

#define USB_ 0x40005c00u
#define EPR(n) (USB_ + 4u * (n))
#define CNTR (USB_ + 0x40)
#define ISTR (USB_ + 0x44)
#define FNR (USB_ + 0x48)
#define DADDR (USB_ + 0x4c)
#define BTABLE (USB_ + 0x50)
#define BCDR (USB_ + 0x58)
#define PMA 0x40006000u
#define CRS_ 0x40002000u
enum { CRS_CR = 0, CRS_CFGR = 4, CRS_ISR = 8, CRS_ICR = 12 };
#define CRRCR (RCC_ + 0x98)
enum { CTR = 1 << 15, ERR = 1 << 13, WKUP = 1 << 12, SUSP = 1 << 11, RESET = 1 << 10, SOF = 1 << 9, ESOF = 1 << 8 };
enum { IRQ_USB_LP = 20, IRQ_CRS = 75 };
enum { DP = PIN_PA12, DM = PIN_PA11 };

#include "usb_host.h"
static void host_waits(nh_time t) {
    run_for(t);
}

/* --------------------------------------------------------------- the program */

static void ready(double error) {
    rig_start();
    rig_fast();
    bench_stimulus(b, STIM_CLOCK_ERROR, error);
    bench_wire(b, DP, NH_LOW);
    bench_wire(b, DM, NH_LOW);
    set(CRRCR, 1);
    CHECK(wait_bits(CRRCR, 2, 2, 10 * NH_US));
    set_bits(RCC_APB1ENR, BIT(23) | BIT(8));
}

static void starts(double error) {
    ready(error);
    CHECK(get(CNTR) == 3 && get(ISTR) == 0 && get(BCDR) == 0);
    set(CNTR, 1);
    CHECK(get(ISTR) == RESET);
    set(CNTR, 0);
    set(BCDR, 1 << 15);
    CHECK(bench_tuned(b, ELEM_USB_PULL_CLOSED) == 1);
    bench_wire(b, DP, NH_HIGH);
    set(ISTR, 0);
    CHECK(get(ISTR) == 0 && get(FNR) >> 14 == 2);
}

/* Table at 0x40, endpoint `n` with its buffers at 0x100 and 0x180. `want` are the bits that it is to have. */
static void endpoint(uint32_t n, uint32_t want) {
    set(BTABLE, 0x40);
    set16(PMA + 0x40 + 8 * n, 0x100);
    set16(PMA + 0x42 + 8 * n, 0);
    set16(PMA + 0x44 + 8 * n, 0x180);
    set16(PMA + 0x46 + 8 * n, 0x8400);
    uint32_t now = get(EPR(n));
    set(EPR(n), (want & 0x070f) | 0x8080 | ((now ^ want) & 0x7070));
    CHECK(get(EPR(n)) == want);
}
enum {
    RX_VALID = 3 << 12,
    RX_NAK = 2 << 12,
    RX_STALL = 1 << 12,
    TX_VALID = 3 << 4,
    TX_NAK = 2 << 4,
    TX_STALL = 1 << 4
};
enum { CONTROL = 1 << 9, KIND = 1 << 8, SETUP = 1 << 11, DTOG_RX = 1 << 14, DTOG_TX = 1 << 6, CTR_TX = 1 << 7 };

/* USB 2.0, 7.1.7.5: both wires low for 2.5 us or longer. RM 45.6.1: what that leaves */
TEST(bus_reset) {
    starts(0);
    enable(IRQ_USB_LP);
    set(CNTR, CTR | RESET);
    endpoint(1, 1 | RX_VALID | TX_NAK);
    set(DADDR, 0x85);
    bench_wire(b, DP, NH_LOW);
    run_for(2 * NH_US);
    bench_wire(b, DP, NH_HIGH);
    run_for(10 * NH_US);
    CHECK(get(ISTR) == 0 && get(DADDR) == 0x85);
    bench_wire(b, DP, NH_LOW);
    run_for(3 * NH_US);
    CHECK(entered() == IRQ_USB_LP);
    CHECK(get(ISTR) == RESET && get(EPR(1)) == 0 && get(DADDR) == 0 && get(CNTR) == (CTR | RESET));
    bench_wire(b, DP, NH_HIGH);
    /* deaf until the program has cleared RESET */
    endpoint(0, CONTROL | RX_VALID | TX_NAK);
    set(DADDR, 0x85);
    CHECK(gives(NH_USB_SETUP, 0, false, "12345678", 8) == 0);
    set(ISTR, ~(uint32_t)RESET & 0xffff);
    leave();
    CHECK(gives(NH_USB_SETUP, 0, false, "12345678", 8) == NH_USB_ACK);
    CHECK(entered() == IRQ_USB_LP);
    leave();
}

/* RM 45.5.2: "When the STAT_RX bits are set to '01 (STALL) or '10 (NAK) and a SETUP token is received, the
 * USB accepts the data". RM 45.6.1 says otherwise of NAK, but TinyUSB lives on it. */
TEST(setup_at_nak) {
    starts(0);
    endpoint(0, CONTROL | RX_NAK | TX_NAK);
    set(DADDR, 0x85);
    CHECK(gives(NH_USB_OUT, 0, true, "", 0) == NH_USB_NAK);
    CHECK(gives(NH_USB_SETUP, 0, false, "12345678", 8) == NH_USB_ACK);
    CHECK(get(EPR(0)) == (CTR | DTOG_RX | RX_NAK | SETUP | CONTROL | DTOG_TX | TX_NAK));
    CHECK(get(PMA + 0x180) == 0x34333231 && get16(PMA + 0x46) == 0x8408);
}

/* RM 45.5.2, "Control transfers" */
TEST(setup) {
    starts(0);
    endpoint(0, CONTROL | RX_VALID | TX_STALL);
    set(DADDR, 0x85);
    says(token(NH_USB_SETUP, 6, 0), NULL, 0); /* for somebody else */
    says(NH_USB_DATA0, "12345678", 8);
    CHECK(!bench_sending(b, PORT));
    CHECK(gives(NH_USB_SETUP, 0, false, "12345678", 8) == NH_USB_ACK);
    CHECK(get(EPR(0)) == (CTR | DTOG_RX | RX_NAK | SETUP | CONTROL | DTOG_TX | TX_NAK));
    CHECK(get(ISTR) == (CTR | 1 << 4));
    CHECK(get(PMA + 0x180) == 0x34333231 && get16(PMA + 0x186) == 0x3837 && get16(PMA + 0x46) == 0x8408);
    CHECK(fetches(0) == NH_USB_NAK);
    CHECK(gives(NH_USB_OUT, 0, true, "", 0) == NH_USB_NAK);
    /* the one before has not been looked at */
    set(EPR(0), CONTROL | 0x8080 | (RX_NAK ^ RX_VALID));
    CHECK(gives(NH_USB_SETUP, 0, false, "abcdefgh", 8) == 0);
    CHECK(get(PMA + 0x180) == 0x34333231);
    set(EPR(0), CONTROL | 0x0080);
    CHECK(get(ISTR) == 0 && !(get(EPR(0)) & CTR));
    /* with an empty table 70 bytes would fit, but a control packet with data is no status */
    set(EPR(0), CONTROL | KIND | 0x8080);
    CHECK(gives(NH_USB_OUT, 0, true, "x", 1) == NH_USB_STALL);
    CHECK(gives(NH_USB_OUT, 0, true, "", 0) == NH_USB_ACK);
    CHECK(get(ISTR) == (CTR | 1 << 4) && !(get(EPR(0)) & (SETUP | DTOG_RX)));
}

/* Data to the computer: both parities, odd lengths, and nobody who says thank you */
TEST(in) {
    starts(0);
    endpoint(3, 2 | TX_NAK); /* register 3 for endpoint 2 */
    set(DADDR, 0x85);
    CHECK(fetches(2) == NH_USB_NAK && fetches(3) == 0);
    set(PMA + 0x100, 0x64636261);
    set16(PMA + 0x104, 0xff65);
    set16(PMA + 0x5a, 5);
    set(EPR(3), 2 | 0x8080 | (TX_NAK ^ TX_VALID));
    CHECK(fetches(2) == NH_USB_DATA0 && reply.length == 5 && !memcmp(reply.data, "abcde", 5));
    CHECK(get(ISTR) == 0);
    CHECK(fetches(2) == NH_USB_DATA0); /* the same once more */
    CHECK(get(ISTR) == ERR);
    says(NH_USB_ACK, NULL, 0);
    CHECK(get(EPR(3)) == (2 | CTR_TX | DTOG_TX | TX_NAK) && get(ISTR) == (CTR | ERR | 3));
    set(EPR(3), 2 | 0x8000 | (TX_NAK ^ TX_VALID));
    CHECK(fetches(2) == NH_USB_DATA1);
    set(EPR(3), 2 | 0x8080 | (TX_VALID ^ TX_STALL));
    CHECK(fetches(2) == NH_USB_STALL);
}

/* Data from the computer. CRC-16/USB of "123456789" is 0xb4c8 (reveng.sourceforge.io/crc-catalogue). */
TEST(out) {
    starts(0);
    endpoint(1, 1 | RX_VALID);
    set(DADDR, 0x85);
    set16(PMA + 0x18e, 0x5555);
    CHECK(gives(NH_USB_OUT, 1, false, "123456789", 9) == NH_USB_ACK);
    CHECK(get(EPR(1)) == (CTR | DTOG_RX | RX_NAK | 1) && get16(PMA + 0x4e) == 0x8409);
    CHECK(get8(PMA + 0x188) == '9' && get8(PMA + 0x189) == 0xc8 && get8(PMA + 0x18a) == 0xb4);
    CHECK(get16(PMA + 0x18e) == 0x5555);
    CHECK(gives(NH_USB_OUT, 1, true, "a", 1) == NH_USB_NAK);
    set(EPR(1), 1 | (RX_NAK ^ RX_VALID));
    /* its acknowledge was lost: once more, and forgotten */
    CHECK(gives(NH_USB_OUT, 1, false, "123456789", 9) == NH_USB_ACK && get(ISTR) == 0);
    /* RM table 431: a buffer of 6 bytes */
    set16(PMA + 0x4e, 3 << 10);
    CHECK(gives(NH_USB_OUT, 1, true, "ABCDEFGH", 8) == NH_USB_STALL);
    CHECK(get(ISTR) == 0 && get16(PMA + 0x184) == 0x4645 && get16(PMA + 0x186) == 0x3837);
    CHECK(gives(NH_USB_OUT, 1, true, "abcdef", 6) == NH_USB_ACK && get16(PMA + 0x186) == 0x3837);
    set(EPR(1), 1 | (RX_NAK ^ RX_VALID));
    nh_msg bad = {.id = NH_USB_DATA0, .bit_ps = NH_USB_BIT_PS, .flags = NH_BAD, .length = 1};
    says(token(NH_USB_OUT, 5, 1), NULL, 0);
    bench_tell(b, PORT, &bad);
    CHECK(!bench_sending(b, PORT) && get(ISTR) == ERR);
}

/* RM 45.5.5 and the description of ESOF, SUSP and LCK */
TEST(silence) {
    starts(0);
    for (uint32_t i = 0; i < 4; i++) {
        frame(0x7fe + i);
        CHECK(get(ISTR) & SOF && (get(FNR) & 0x3fff) == (((0x7fe + i) & 0x7ff) | (i ? 1 << 13 : 0)));
        set(ISTR, 0);
        run_for(NH_MS);
    }
    CHECK(get(ISTR) == 0);
    run_for(100 * NH_US);
    CHECK(get(ISTR) == ESOF && (get(FNR) >> 11 & 3) == 1);
    run_for(NH_MS);
    CHECK(get(ISTR) == ESOF && (get(FNR) >> 11 & 3) == 2);
    run_for(NH_MS);
    CHECK(get(ISTR) == (ESOF | SUSP));
    set(ISTR, 0);
    set(CNTR, 8 | 4);
    run_for(20 * NH_MS);
    CHECK(get(ISTR) == 0);
    bench_wire(b, DP, NH_LOW);
    bench_wire(b, DM, NH_HIGH);
    CHECK(get(ISTR) == WKUP && get(CNTR) == 8);
}

/* A frame every millisecond trims HSI48. FELIM is half a step: RM 8.4.6 */
static double hsi48_error(void) {
    nh_time from = bench_now(b);
    set(CRS_ + CRS_ICR, 15);
    CHECK(wait_bits(CRS_ + CRS_ISR, 8, 8, 2 * NH_MS));
    return 1e-3 / ((double)(bench_now(b) - from) * 1e-12) - 1;
}
TEST(recovery) {
    static const double errors[] = {-0.029, -0.011, 0, 0.004, 0.021};
    for (int i = 0; i < 5; i++) {
        starts(errors[i]);
        CHECK(get(CRS_ + CRS_CR) == 0x4000 && get(CRS_ + CRS_CFGR) == 0x2022bb7f);
        set(CRS_ + CRS_CR, 0x4060);
        for (uint32_t n = 0; n < 20; n++) {
            frame(n);
            run_for(NH_MS / 2);
            if (n == 1) {
                uint32_t isr = get(CRS_ + CRS_ISR);
                CHECK_NEAR(isr >> 16, fabs(errors[i]) * 48000, 2);
                CHECK(!(isr & 0x8000) == (errors[i] >= 0));
                CHECK((isr & 3) == (fabs(errors[i]) * 48000 < 3 * 0x22 ? 1 : 2));
            }
            run_for(NH_MS / 2);
        }
        frame(20);
        double left = hsi48_error();
        CHECK(fabs(left) < 0.0015);
        CHECK_NEAR(((int)(get(CRS_ + CRS_CR) >> 8 & 127) - 64) * 0.0011, -errors[i], 0.0025);
        set(CRS_ + CRS_CFGR, 0);
        expect_fault("CEN = 1");
    }
}

/* Counts to RELOAD, and to 128 times FELIM behind it: RM 8.4.4 */
TEST(missed_frames) {
    starts(0);
    enable(IRQ_CRS);
    set(CRS_ + CRS_CR, 0x4060 | 12);
    frame(1);
    run_for(NH_MS + NH_US);
    CHECK(entered() == IRQ_CRS && get(CRS_ + CRS_ISR) == 8);
    set(CRS_ + CRS_ICR, 8);
    leave();
    run_for(89 * NH_US);
    CHECK(get(CRS_ + CRS_ISR) == 0);
    run_for(2 * NH_US); /* 4352 periods */
    CHECK(entered() == IRQ_CRS && get(CRS_ + CRS_ISR) == (1 << 9 | 4));
    set(CRS_ + CRS_ICR, 4);
    leave();
    CHECK(get(CRS_ + CRS_ISR) == 0);
    frame(2);
    run_for(800 * NH_US);
    frame(3); /* far too early */
    CHECK((get(CRS_ + CRS_ISR) & 0x870f) == (0x8000 | 1 << 8 | 4) && get(CRS_ + CRS_CR) >> 8 == 64);
    set(CRS_ + CRS_ICR, 4);
    leave();
}

/* What a real computer would not bear, or a real chip */
TEST(mistakes) {
    ready(0);
    clear_bits(CRRCR, 1);
    set(CNTR, 1);
    set(CNTR, 0);
    expect_fault("without its clock");
    starts(-0.02);
    endpoint(1, 1 | RX_NAK);
    set(DADDR, 0x85);
    says(token(NH_USB_OUT, 5, 1), NULL, 0);
    says(NH_USB_DATA0, "a", 1);
    expect_fault("-2.00 % off");
    answer();
    starts(0);
    endpoint(1, 1 | TX_VALID);
    set(DADDR, 0x85);
    set16(PMA + 0x4a, 65);
    CHECK(fetches(1) == 0);
    expect_fault("64 bytes at the most");
    set16(PMA + 0x4a, 64);
    set16(PMA + 0x48, 0x3f0);
    CHECK(fetches(1) == 0);
    expect_fault("not within the packet memory");
    set16(PMA + 0x48, 0x100);
    endpoint(2, 1 | TX_NAK);
    fetches(1);
    expect_fault("both enabled");
    set8(DADDR, 1);
    expect_fault("8 bits wide");
    /* the pads belong to USB */
    set(MODER(A), (0xabffffff & ~(3u << 24)) | 1u << 24);
    expect_fault("PA12 belongs to");
}

int main(void) {
    RUN(bus_reset);
    RUN(setup_at_nak);
    RUN(setup);
    RUN(in);
    RUN(out);
    RUN(silence);
    RUN(recovery);
    RUN(missed_frames);
    RUN(mistakes);
    return verdict();
}
