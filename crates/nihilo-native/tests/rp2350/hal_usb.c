/* hal_usb.c - the serial port of hal_usb.h. The computer is played here (USB 2.0, chapters 8 and 9). */
#include "program.h"
#include "usb_wire.h"

#include "hal_usb.h"

static const hal_usb port = HAL_USBFS(USB_DP, USB_DM, USB);
enum { ADDRESS = 9, TRIES = 50 };

static uint32_t address;
static bool out_odd, in_odd; /* the next data of endpoint 1 */

/* Asks until there is an answer that is not "later". */
static int answer(uint32_t endpoint) {
    for (int i = 0; i < TRIES; i++) {
        int pid = asks(address, endpoint);
        if (pid != NH_USB_NAK)
            return pid;
        program_runs(20 * NH_US);
    }
    return NH_USB_NAK;
}

/* Sends data of a request, again as long as the answer is "later". */
static int gives_data(const uint8_t *data, int n) {
    for (int i = 0; i < TRIES; i++) {
        int pid = gives(NH_USB_OUT, address, 0, true, data, (size_t)n);
        if (pid != NH_USB_NAK)
            return pid;
        program_runs(20 * NH_US);
    }
    return NH_USB_NAK;
}

/* A request with its data and its status. Returns how many bytes came, or -1 if there is no such request. */
static int request(const uint8_t setup[8], uint8_t *data) {
    int wanted = setup[6] | setup[7] << 8, n = 0;
    bool in = setup[0] & 0x80, odd = true;
    CHECK(gives(NH_USB_SETUP, address, 0, false, setup, 8) == NH_USB_ACK);
    program_runs(50 * NH_US);
    while (in && n < wanted) {
        int pid = answer(0);
        if (pid == NH_USB_STALL)
            return -1;
        CHECK(pid == (odd ? NH_USB_DATA1 : NH_USB_DATA0) && n + said.length <= wanted);
        memcpy(data + n, said.data, said.length);
        n += said.length;
        odd = !odd;
        bool last = said.length < 64;
        agrees();
        program_runs(50 * NH_US);
        if (last)
            break;
    }
    if (in) {
        CHECK(gives(NH_USB_OUT, address, 0, true, NULL, 0) == NH_USB_ACK);
    } else {
        if (wanted)
            CHECK(gives_data(data, wanted) == NH_USB_ACK);
        program_runs(50 * NH_US);
        int pid = answer(0);
        if (pid == NH_USB_STALL)
            return -1;
        CHECK(pid == NH_USB_DATA1 && !said.length);
        agrees();
    }
    program_runs(50 * NH_US);
    return n;
}
#define REQUEST(data, ...) request((const uint8_t[8]){__VA_ARGS__}, data)

static void bus_reset(void) {
    line(NH_LOW, NH_LOW);
    program_runs(100 * NH_US);
    line(NH_HIGH, NH_LOW);
    program_runs(NH_MS);
    address = 0;
    out_odd = in_odd = false;
}
static void plug(void) {
    program_start();
    hal_usb_init(port);
    CHECK(bench_tuned(b, ELEM_USB_PULL_CLOSED) == 1);
    line(NH_HIGH, NH_LOW);
    program_runs(NH_MS);
    bus_reset();
}
static void configure(void) {
    CHECK(REQUEST(NULL, 0, 5, ADDRESS, 0, 0, 0, 0, 0) == 0);
    address = ADDRESS;
    CHECK(!hal_usb_connected(port) && REQUEST(NULL, 0, 9, 1, 0, 0, 0, 0, 0) == 0);
    says(NH_USB_SOF, 1, NULL, 0);
    CHECK(hal_usb_connected(port));
}

static void tells_who_it_is(void) {
    uint8_t got[255];
    plug();
    CHECK(REQUEST(got, 0x80, 6, 0, 1, 0, 0, 64, 0) == 18 && got[0] == 18 && got[1] == 1 && got[7] == 64);
    CHECK((got[8] | got[9] << 8) == 0x1209 && (got[10] | got[11] << 8) == 1 && got[17] == 1);
    configure();
    CHECK(REQUEST(got, 0x80, 6, 0, 2, 0, 0, 9, 0) == 9 && (got[2] | got[3] << 8) == 67);
    CHECK(REQUEST(got, 0x80, 6, 0, 2, 0, 0, 255, 0) == 67);
    int at = 0, interfaces = 0, endpoints = 0;
    for (; at < 67; at += got[at]) {
        CHECK(got[at] >= 2);
        interfaces += got[at + 1] == 4;
        endpoints += got[at + 1] == 5;
    }
    CHECK(at == 67 && interfaces == got[4] && endpoints == 3);
    /* A whole number of packets, as much as was asked for: nothing empty behind it */
    CHECK(REQUEST(got, 0x80, 6, 0, 2, 0, 0, 64, 0) == 64);
    CHECK(REQUEST(got, 0x80, 6, 0, 3, 0, 0, 255, 0) == 4 && got[2] == 9 && got[3] == 4);
    CHECK(REQUEST(got, 0x80, 6, 2, 3, 9, 4, 255, 0) == 2 + 2 * 16);
    CHECK(REQUEST(got, 0x80, 6, 0, 6, 0, 0, 10, 0) == -1); /* no other speed */
    CHECK(REQUEST(got, 0x80, 6, 3, 3, 9, 4, 255, 0) == -1);
    CHECK(REQUEST(got, 0x80, 8, 0, 0, 0, 0, 1, 0) == 1 && got[0] == 1);
    static uint8_t slow[7] = {0x80, 0x25, 0, 0, 0, 0, 8};
    CHECK(REQUEST(slow, 0x21, 0x20, 0, 0, 0, 0, 7, 0) == 0);
    CHECK(REQUEST(got, 0xa1, 0x21, 0, 0, 0, 0, 7, 0) == 7 && !memcmp(got, slow, 7));
    /* An endpoint that was stopped */
    CHECK(REQUEST(NULL, 2, 3, 0, 0, 0x81, 0, 0, 0) == 0 && asks(address, 1) == NH_USB_STALL);
    CHECK(REQUEST(got, 0x82, 0, 0, 0, 0x81, 0, 2, 0) == 2 && got[0] == 1);
    CHECK(REQUEST(NULL, 2, 1, 0, 0, 0x81, 0, 0, 0) == 0 && asks(address, 1) == NH_USB_NAK);
    CHECK(REQUEST(got, 0x82, 0, 0, 0, 0x81, 0, 2, 0) == 2 && got[0] == 0);
    /* The same again after a reset in the middle of an answer */
    CHECK(gives(NH_USB_SETUP, address, 0, false, (const uint8_t[8]){0x80, 6, 0, 2, 0, 0, 255, 0}, 8) == NH_USB_ACK);
    program_runs(50 * NH_US);
    asks(address, 0);
    bus_reset();
    CHECK(!hal_usb_connected(port));
    configure();
}

/* What the computer has heard at endpoint 1 */
static uint8_t heard[2048];
static size_t heard_n;
static void ack(void *unused) {
    (void)unused;
    agrees();
}
/* Asks once, and agrees `late` after the answer. */
static bool fetch(nh_time late) {
    if (asks(address, 1) == NH_USB_NAK)
        return false;
    CHECK((said.id & 0xff) == (in_odd ? NH_USB_DATA1 : NH_USB_DATA0));
    CHECK(heard_n + said.length <= sizeof heard);
    memcpy(heard + heard_n, said.data, said.length);
    heard_n += said.length;
    in_odd = !in_odd;
    if (late)
        at(bench_now(b) + late, ack, NULL);
    else
        agrees();
    return true;
}

/* Without a computer nothing is taken: 20 ms, and then at once, as if it did not fetch. */
static void before_a_computer(void) {
    program_start();
    hal_usb_init(port);
    nh_time from = bench_now(b);
    CHECK(hal_usb_puts(port, "nobody") == HAL_ETIMEOUT);
    CHECK_NEAR((double)(bench_now(b) - from), 20e9, 1e9);
    from = bench_now(b);
    CHECK(hal_usb_puts(port, "nobody") == HAL_ETIMEOUT && bench_now(b) - from < 10 * NH_US);
}

/* The computer agrees at every moment of the interrupt that the next text wakes. */
static void says_each_byte_once(void) {
    plug();
    configure();
    for (nh_time late = NH_NS; late < 2 * NH_US; late += 7 * NH_NS) {
        heard_n = 0;
        CHECK(hal_usb_puts(port, "one ") == HAL_OK);
        program_runs(20 * NH_US);
        CHECK(fetch(late));
        CHECK(hal_usb_puts(port, "two ") == HAL_OK);
        program_runs(20 * NH_US);
        while (fetch(0))
            program_runs(20 * NH_US);
        CHECK(heard_n == 8 && !memcmp(heard, "one two ", 8));
    }
}

/* The computer speaks at every moment of an interrupt that began for something else. */
static uint8_t spoken;
static void speak(void *unused) {
    (void)unused;
    CHECK(gives(NH_USB_OUT, address, 1, out_odd, &spoken, 1) == NH_USB_ACK);
    out_odd = !out_odd;
}
static void hears_each_byte_once(void) {
    plug();
    configure();
    for (nh_time late = NH_NS; late < 3 * NH_US; late += 7 * NH_NS) {
        spoken++;
        at(bench_now(b) + late, speak, NULL);
        CHECK(hal_usb_puts(port, "a") == HAL_OK);
        program_runs(20 * NH_US);
        CHECK(hal_usb_get(port) == spoken && hal_usb_get(port) == -1);
        while (fetch(0))
            program_runs(20 * NH_US);
        heard_n = 0;
    }
}

/* The last packet that there is room for comes at every moment of an interrupt: the next one has to wait. */
static uint8_t eighth[64];
static void fills(void *unused) {
    (void)unused;
    CHECK(gives(NH_USB_OUT, address, 1, out_odd, eighth, 64) == NH_USB_ACK);
    out_odd = !out_odd;
}
static void takes_no_more_than_fits(void) {
    memset(eighth, 8, sizeof eighth);
    plug();
    configure();
    for (nh_time late = NH_NS; late < 3 * NH_US; late += 7 * NH_NS) {
        for (int i = 0; i < 7; i++) {
            uint8_t data[64];
            memset(data, i, sizeof data);
            CHECK(gives(NH_USB_OUT, address, 1, out_odd, data, 64) == NH_USB_ACK);
            out_odd = !out_odd;
            program_runs(20 * NH_US);
        }
        at(bench_now(b) + late, fills, NULL);
        CHECK(hal_usb_puts(port, "a") == HAL_OK);
        program_runs(20 * NH_US);
        CHECK(gives(NH_USB_OUT, address, 1, out_odd, "x", 1) == NH_USB_NAK);
        for (int i = 0; i < 512; i++)
            CHECK(hal_usb_get(port) == (i < 448 ? i / 64 : 8));
        program_runs(20 * NH_US);
        while (fetch(0))
            program_runs(20 * NH_US);
        heard_n = 0;
    }
}

static void sends_and_receives(void) {
    uint8_t text[600];
    for (size_t i = 0; i < sizeof text; i++)
        text[i] = (uint8_t)(i * 7);
    plug();
    configure();
    /* A full packet is followed by an empty one, which ends the text. */
    heard_n = 0;
    CHECK(hal_usb_write(port, text, 128) == HAL_OK);
    program_runs(20 * NH_US);
    int packets = 0;
    for (; fetch(0); packets++)
        program_runs(20 * NH_US);
    CHECK(packets == 3 && heard_n == 128 && !memcmp(heard, text, 128));

    /* What the program does not fetch waits at the computer. 512 bytes are 8 packets. */
    CHECK(hal_usb_get(port) == -1);
    packets = 0;
    while (gives(NH_USB_OUT, address, 1, out_odd, text + 64 * (packets % 8), 64) == NH_USB_ACK) {
        out_odd = !out_odd;
        packets++;
        program_runs(20 * NH_US);
        CHECK(packets <= 8);
    }
    CHECK(packets == 8);
    for (int i = 0; i < 512; i++)
        CHECK(hal_usb_get(port) == text[i]);
    CHECK(hal_usb_get(port) == -1);
    program_runs(20 * NH_US);
    CHECK(gives(NH_USB_OUT, address, 1, out_odd, "x", 1) == NH_USB_ACK);
    program_runs(20 * NH_US);
    CHECK(hal_usb_get(port) == 'x');

    /* Nobody fetches: 20 ms, and then at once */
    nh_time from = bench_now(b);
    CHECK(hal_usb_write(port, text, sizeof text) == HAL_ETIMEOUT);
    CHECK_NEAR((double)(bench_now(b) - from), 20e9, 1e9);
    from = bench_now(b);
    CHECK(hal_usb_write(port, text, 1) == HAL_ETIMEOUT && bench_now(b) - from < 10 * NH_US);
    heard_n = 0;
    while (fetch(0))
        program_runs(20 * NH_US);
    CHECK(heard_n == 512 && !memcmp(heard, text, 512));
    CHECK(hal_usb_write(port, text, 5) == HAL_OK);
    /* Another plug: what was fetched does not come again, what was not does. */
    CHECK(hal_usb_write(port, text + 5, 100) == HAL_OK);
    program_runs(20 * NH_US);
    heard_n = 0;
    CHECK(fetch(0) && heard_n == 5);
    program_runs(20 * NH_US);
    CHECK(fetch(0) && heard_n == 69);
    bus_reset();
    configure();
    while (fetch(0))
        program_runs(20 * NH_US);
    CHECK(heard_n == 105 && !memcmp(heard, text, 105));
    /* No frames: the computer is gone. */
    program_runs(7 * NH_MS);
    CHECK(!hal_usb_connected(port));
}

int main(void) {
    RUN(tells_who_it_is);
    RUN(before_a_computer);
    RUN(says_each_byte_once);
    RUN(hears_each_byte_once);
    RUN(takes_no_more_than_fits);
    RUN(sends_and_receives);
    return verdict();
}
