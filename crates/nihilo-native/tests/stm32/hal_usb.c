/* hal_usb.h against requests of USB 2.0, chapter 9, and of the class for communication devices, 6.2, also
 * those that a computer rarely makes. The data are tried by the suite that all chips share. */
#include "program.h"

#include "hal_usb.h"
#include "usb_host.h"

static const hal_usb port = HAL_USBFS(PA12, PA11, USB);

static void host_waits(nh_time t) {
    program_runs(t);
}

/* A whole request as a computer makes it. `length` is what it wants or gives, the result what has come,
 * or REFUSED. */
enum { REFUSED = -1, OPEN_ENDED = 1000 };
static uint8_t got[256];
static uint32_t ask_in(uint32_t endpoint) {
    for (int i = 0; i < OPEN_ENDED; i++) {
        uint32_t what = fetches(endpoint);
        if (what != NH_USB_NAK)
            return what;
        host_waits(10 * NH_US);
    }
    return NH_USB_NAK;
}
static uint32_t ask_out(uint32_t endpoint, bool odd, const void *data, int length) {
    for (int i = 0; i < OPEN_ENDED; i++) {
        uint32_t what = gives(NH_USB_OUT, endpoint, odd, data, length);
        if (what != NH_USB_NAK)
            return what;
        host_waits(10 * NH_US);
    }
    return NH_USB_NAK;
}
static int control(uint32_t kind, uint32_t request, uint32_t value, uint32_t index, int length, const void *data) {
    uint8_t setup[8] = {(uint8_t)kind,  (uint8_t)request,      (uint8_t)value,  (uint8_t)(value >> 8),
                        (uint8_t)index, (uint8_t)(index >> 8), (uint8_t)length, (uint8_t)(length >> 8)};
    CHECK(gives(NH_USB_SETUP, 0, false, setup, 8) == NH_USB_ACK);
    int n = 0;
    if (!(kind & 0x80)) {
        if (length)
            CHECK(ask_out(0, true, data, length) == NH_USB_ACK);
        uint32_t what = ask_in(0);
        if (what == NH_USB_STALL)
            return REFUSED;
        CHECK(what == NH_USB_DATA1 && reply.length == 0);
        says(NH_USB_ACK, NULL, 0);
        host_waits(10 * NH_US);
        return 0;
    }
    memset(got, 0, sizeof got);
    for (bool odd = true;; odd = !odd) {
        uint32_t what = ask_in(0);
        if (what == NH_USB_STALL)
            return REFUSED;
        CHECK(what == (odd ? NH_USB_DATA1 : NH_USB_DATA0));
        memcpy(got + n, reply.data, reply.length);
        n += reply.length;
        says(NH_USB_ACK, NULL, 0);
        host_waits(10 * NH_US);
        if (reply.length < 64 || n >= length)
            break;
    }
    CHECK(ask_out(0, true, "", 0) == NH_USB_ACK);
    host_waits(10 * NH_US);
    return n;
}

static void bus(bool dp, bool dm) {
    bench_wire(b, PIN_PA12, dp ? NH_HIGH : NH_LOW);
    bench_wire(b, PIN_PA11, dm ? NH_HIGH : NH_LOW);
}
static void plugged(void) {
    program_start();
    bus(false, false);
    hal_usb_init(port);
    CHECK(bench_tuned(b, ELEM_USB_PULL_CLOSED) == 1);
    bus(true, false);
    program_runs(NH_MS);
    bus(false, false);
    program_runs(10 * NH_MS);
    bus(true, false);
    program_runs(NH_MS);
    address = 0;
}
static void configured(void) {
    plugged();
    CHECK(control(0x00, 5, 5, 0, 0, NULL) == 0);
    address = 5;
    CHECK(!hal_usb_connected(port));
    CHECK(control(0x00, 9, 1, 0, 0, NULL) == 0);
    CHECK(hal_usb_connected(port));
}

/* 9.4.3: as much as there is and as is wanted; 5.5.3: an end that everybody sees */
static void descriptors(void) {
    plugged();
    CHECK(control(0x80, 6, 0x100, 0, 64, NULL) == 18 && got[0] == 18 && got[1] == 1 && got[7] == 64);
    CHECK((got[8] | got[9] << 8) == 0x1209 && (got[10] | got[11] << 8) == 1);
    CHECK(control(0x80, 6, 0x100, 0, 8, NULL) == 8);
    CHECK(control(0x00, 5, 5, 0, 0, NULL) == 0);
    CHECK(fetches(0) == 0);
    address = 5;
    CHECK(control(0x80, 6, 0x200, 0, 9, NULL) == 9 && got[2] == 67);
    CHECK(control(0x80, 6, 0x200, 0, 255, NULL) == 67);
    /* The parts are as long as they say and fill the whole; two interfaces and three endpoints. */
    int kinds[256] = {0}, at = 0;
    for (; at < 67; at += got[at]) {
        CHECK(got[at] >= 2);
        kinds[got[at + 1]]++;
    }
    CHECK(at == 67 && kinds[2] == 1 && kinds[4] == 2 && kinds[5] == 3 && kinds[0x24] == 4);
    CHECK(control(0x80, 6, 0x300, 0, 255, NULL) == 4 && got[2] == 0x09 && got[3] == 0x04);
    CHECK(control(0x80, 6, 0x301, 0x409, 255, NULL) == 12 && !memcmp(got, "\x0c\3b\0e\0n\0c\0h", 12));
    CHECK(control(0x80, 6, 0x302, 0x409, 255, NULL) == 50 && got[1] == 3);
    /* 9.6.2: only a device that knows high speed has one of these. */
    CHECK(control(0x80, 6, 0x600, 0, 10, NULL) == REFUSED);
    CHECK(control(0x80, 6, 0x303, 0x409, 255, NULL) == REFUSED);
    CHECK(control(0xc0, 1, 0, 0, 4, NULL) == REFUSED);
    CHECK(control(0x40, 1, 0, 0, 0, NULL) == REFUSED);
    CHECK(control(0x80, 6, 0x100, 0, 18, NULL) == 18);
}

/* 9.4, and 9.4.5 for what a halted endpoint does */
static void requests(void) {
    configured();
    CHECK(control(0x80, 8, 0, 0, 1, NULL) == 1 && got[0] == 1);
    CHECK(control(0x80, 0, 0, 0, 2, NULL) == 2 && !got[0] && !got[1]);
    CHECK(control(0x81, 10, 0, 1, 1, NULL) == 1 && !got[0]);
    CHECK(control(0x01, 11, 0, 1, 0, NULL) == 0);
    CHECK(control(0x01, 11, 1, 1, 0, NULL) == REFUSED);
    CHECK(control(0x00, 9, 2, 0, 0, NULL) == REFUSED);
    CHECK(control(0x02, 3, 0, 5, 0, NULL) == REFUSED);

    CHECK(control(0x02, 3, 0, 0x81, 0, NULL) == 0);
    CHECK(control(0x82, 0, 0, 0x81, 2, NULL) == 2 && got[0] == 1);
    CHECK(control(0x82, 0, 0, 0x01, 2, NULL) == 2 && got[0] == 0);
    CHECK(fetches(1) == NH_USB_STALL);
    CHECK(control(0x02, 1, 0, 0x81, 0, NULL) == 0);
    CHECK(fetches(1) == NH_USB_NAK);
    CHECK(ask_out(1, false, "a", 1) == NH_USB_ACK);
    CHECK(control(0x02, 3, 0, 0x01, 0, NULL) == 0);
    CHECK(gives(NH_USB_OUT, 1, true, "b", 1) == NH_USB_STALL);
    CHECK(control(0x02, 1, 0, 0x01, 0, NULL) == 0);
    CHECK(hal_usb_get(port) == 'a' && hal_usb_get(port) == -1);
    /* counts from DATA0 again */
    CHECK(ask_out(1, false, "c", 1) == NH_USB_ACK);
    program_runs(10 * NH_US);
    CHECK(hal_usb_get(port) == 'c');

    CHECK(control(0x00, 9, 0, 0, 0, NULL) == 0);
    CHECK(!hal_usb_connected(port) && fetches(1) == 0);
}

/* Class specification for abstract control models, 6.3.10 to 6.3.12 */
static void line_coding(void) {
    configured();
    CHECK(control(0xa1, 0x21, 0, 0, 7, NULL) == 7 && !memcmp(got, "\x00\xc2\x01\x00\0\0\x08", 7));
    CHECK(control(0x21, 0x20, 0, 0, 7, "\x80\x25\0\0\0\0\x08") == 0);
    CHECK(control(0xa1, 0x21, 0, 0, 7, NULL) == 7 && !memcmp(got, "\x80\x25\0\0\0\0\x08", 7));
    CHECK(control(0x21, 0x22, 3, 0, 0, NULL) == 0);
}

static void data(void) {
    configured();
    CHECK(hal_usb_write(port, "abc", 3) == HAL_OK);
    CHECK(ask_in(1) == NH_USB_DATA0 && reply.length == 3 && !memcmp(reply.data, "abc", 3));
    says(NH_USB_ACK, NULL, 0);
    program_runs(10 * NH_US);
    CHECK(fetches(1) == NH_USB_NAK);
    /* Nobody fetches: 20 ms, then at once, until somebody does. */
    CHECK(hal_usb_write(port, "de", 2) == HAL_OK);
    uint32_t start = hal_micros();
    CHECK(hal_usb_write(port, "f", 1) == HAL_ETIMEOUT);
    CHECK(hal_micros() - start >= 20000 && hal_micros() - start < 20100);
    start = hal_micros();
    CHECK(hal_usb_write(port, "g", 1) == HAL_ETIMEOUT && hal_micros() - start < 50);
    CHECK(ask_in(1) == NH_USB_DATA1 && !memcmp(reply.data, "de", 2));
    says(NH_USB_ACK, NULL, 0);
    program_runs(10 * NH_US);
    CHECK(hal_usb_write(port, "h", 1) == HAL_OK);
    CHECK(hal_usb_write(port, "", 0) == HAL_OK);
}

/* 7.1.7.6: 3 ms without a frame; the computer sleeps, and wakes up with a K */
static void sleep(void) {
    configured();
    for (uint32_t n = 0; n < 5; n++) {
        frame(n);
        program_runs(NH_MS);
    }
    CHECK(hal_usb_connected(port));
    program_runs(4 * NH_MS);
    CHECK(!hal_usb_connected(port));
    bus(false, true);
    program_runs(20 * NH_MS);
    bus(true, false);
    frame(5);
    program_runs(10 * NH_US);
    CHECK(hal_usb_connected(port));
    CHECK(ask_out(1, false, "z", 1) == NH_USB_ACK);
    program_runs(10 * NH_US);
    CHECK(hal_usb_get(port) == 'z');
}

/* USB 2.0, 7.1.7.5: a computer leaves 10 ms after a reset before it asks. By then the frames have to have trimmed an
 * oscillator that is as far off as it may be, for what the device says has to be exact to 0.25 % from the start. */
static void first_answer(void) {
    static const double errors[] = {-0.029, 0, 0.021};
    for (int i = 0; i < 3; i++) {
        program_start();
        bench_stimulus(b, STIM_CLOCK_ERROR, errors[i]);
        bus(false, false);
        hal_usb_init(port);
        program_runs(12 * NH_MS);
        bus(true, false);
        for (uint32_t n = 0; n < 10; n++) {
            frame(n);
            program_runs(NH_MS);
        }
        address = 0;
        CHECK(control(0x80, 6, 0x100, 0, 18, NULL) == 18);
        rig_end();
    }
}

int main(void) {
    RUN(first_answer);
    RUN(descriptors);
    RUN(requests);
    RUN(line_coding);
    RUN(data);
    RUN(sleep);
    return verdict();
}
