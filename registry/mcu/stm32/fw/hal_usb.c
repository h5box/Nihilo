/* hal_usb.c - hal_usb.h: a serial port as a computer knows them (USB 2.0, and the class specification
 * for communication devices, abstract control model), on the USB device of RM chapter 45.
 *
 * What the computer wants to know is answered in the interrupt, whatever the program does meanwhile.
 * Data go through the packet memory only: one packet waits to be fetched, one to be read. */
#include "hal_usb.h"

#include "board.h"
#include "stm32.h"

/* What the source does not tell with `usb-vendor` and `usb-product`: numbers for trials,
 * https://pid.codes/1209/0001/ */
#ifndef BOARD_CHIP_USB_VENDOR
#define BOARD_CHIP_USB_VENDOR 0x1209
#endif
#ifndef BOARD_CHIP_USB_PRODUCT
#define BOARD_CHIP_USB_PRODUCT 0x0001
#endif

#define USB_ 0x40005c00u
#define EPR(n) (USB_ + 4 * (uint32_t)(n))
#define CNTR (USB_ + 0x40)
#define ISTR (USB_ + 0x44)
#define DADDR (USB_ + 0x4c)
#define BTABLE (USB_ + 0x50)
#define BCDR (USB_ + 0x58)
#define PACKETS 0x40006000u
#define CRS_CR 0x40002000u
#define CRS_ISR (CRS_CR + 8)
#define CRS_ICR (CRS_CR + 12)
#define AUTOTRIMEN BIT(6)
#define CEN BIT(5)
#define SYNCWARN BIT(1) /* also its enable and its clear */
#define RCC_CRRCR (RCC_ + 0x98)

/* EPR */
#define CTR_RX BIT(15)
#define DTOG_RX BIT(14)
#define STAT_RX(s) ((uint32_t)(s) << 12)
#define SETUP BIT(11)
#define TYPE_BULK (0u << 9)
#define TYPE_CONTROL (1u << 9)
#define TYPE_INTERRUPT (3u << 9)
#define PLAIN (15u << 8 | 15)
#define CTR_TX BIT(7)
#define DTOG_TX BIT(6)
#define STAT_TX(s) ((uint32_t)(s) << 4)
enum { DISABLED, STALL, NAK, VALID };
#define RX_BITS (DTOG_RX | STAT_RX(3))
#define TX_BITS (DTOG_TX | STAT_TX(3))
/* CNTR and ISTR */
#define CTR BIT(15)
#define WKUP BIT(12)
#define SUSP BIT(11)
#define RESET BIT(10)
#define FSUSP BIT(3)
#define PDWN BIT(1)
#define FRES BIT(0)
#define EVENTS (CTR | WKUP | SUSP | RESET)

enum { IRQ_USB_LP = 20, IRQ_CRS = 75 };
enum { CONTROL, DATA, NOTIFY, ENDPOINTS };
enum { PACKET = 64 };
#define PATIENCE_US 20000u
#define GIVEN_UP_MS 1000u /* between two attempts of a computer it is quiet for less */

/* The packet memory: first the table of the buffers, four halves for each endpoint */
enum { TX_ADDR = 0, TX_COUNT = 2, RX_ADDR = 4, RX_COUNT = 6 };
#define ENTRY(n, what) (PACKETS + 8 * (uint32_t)(n) + (uint32_t)(what))
#define TX_BUFFER(n) (64u + 128 * (uint32_t)(n))
#define RX_BUFFER(n) (128u + 128 * (uint32_t)(n))
#define ROOM_64 (BIT(15) | 1u << 10) /* RM table 431 */

/* ------------------------------------------------------------- what it says */

#define LOW(half) ((half) & 0xff)
#define HIGH(half) ((half) >> 8)
/* clang-format off */
static const uint8_t device[] = {
    18, 1, 0x00, 0x02, 2, 0, 0, PACKET,
    LOW(BOARD_CHIP_USB_VENDOR), HIGH(BOARD_CHIP_USB_VENDOR), LOW(BOARD_CHIP_USB_PRODUCT), HIGH(BOARD_CHIP_USB_PRODUCT),
    0, 1, 0, 1, 2, 1,
};
enum { CONFIG_BYTES = 67, NOTIFY_BYTES = 8 };
static const uint8_t config[CONFIG_BYTES] = {
    9, 2, CONFIG_BYTES, 0, 2, 1, 0, 0x80, 50, /* 100 mA from the cable at the most */
    9, 4, 0, 0, 1, 2, 2, 0, 0,                /* control, abstract model */
    5, 0x24, 0, 0x10, 0x01,
    5, 0x24, 1, 0, 1,
    4, 0x24, 2, 2,                            /* knows line coding and line state */
    5, 0x24, 6, 0, 1,
    7, 5, 0x80 | NOTIFY, 3, NOTIFY_BYTES, 0, 255,
    9, 4, 1, 0, 2, 10, 0, 0, 0,               /* data */
    7, 5, DATA, 2, PACKET, 0, 0,
    7, 5, 0x80 | DATA, 2, PACKET, 0, 0,
};
/* clang-format on */

static uint8_t text[2 + 2 * 31];

static uint32_t text_is(const char *from, uint32_t n) {
    uint32_t at = 2;
    for (uint32_t i = 0; i < n && from[i] && at < sizeof text; i++) {
        text[at++] = (uint8_t)from[i];
        text[at++] = 0;
    }
    text[0] = (uint8_t)at;
    text[1] = 3;
    return at;
}

/* Two of the same device can be told apart. RM 48.1 */
static uint32_t text_is_number(void) {
    char digits[24];
    for (uint32_t i = 0; i < sizeof digits; i++)
        digits[i] = "0123456789ABCDEF"[io_get(0x1fff7590u + 4 * (i / 8)) >> (28 - 4 * (i % 8)) & 15];
    return text_is(digits, sizeof digits);
}

/* ---------------------------------------------------------------- endpoints */

static volatile bool configured, asleep, unfetched;
static volatile bool tried;           /* the computer has begun with the device and not come to its end */
static volatile uint32_t asleep_from; /* ms */
static volatile uint32_t came, taken; /* bytes of the packet that waits for hal_usb_get() */
static bool deaf;                     /* the computer has not fetched the last packet in time */

/* Some bits of an endpoint. The others are written with what leaves them alone, for the hardware may
 * change them meanwhile (RM 45.6.1). */
static void endpoint(int n, uint32_t mask, uint32_t to) {
    uint32_t now = io_get(EPR(n));
    io_put(EPR(n), (now & PLAIN) | CTR_RX | CTR_TX | ((now ^ to) & mask));
}

static void put_packet(int n, const uint8_t *from, uint32_t count) {
    for (uint32_t i = 0; i < count; i += 2)
        io_put16(PACKETS + TX_BUFFER(n) + i, from[i] | (i + 1 < count ? (uint32_t)from[i + 1] << 8 : 0));
    io_put16(ENTRY(n, TX_COUNT), count);
    endpoint(n, STAT_TX(3), STAT_TX(VALID));
}
static uint32_t packet_byte(int n, uint32_t at) {
    return io_get16(PACKETS + RX_BUFFER(n) + (at & ~1u)) >> 8 * (at & 1) & 0xff;
}

static void set_up(int n, uint32_t type, uint32_t rx, uint32_t tx) {
    io_put16(ENTRY(n, TX_ADDR), TX_BUFFER(n));
    io_put16(ENTRY(n, TX_COUNT), 0);
    io_put16(ENTRY(n, RX_ADDR), RX_BUFFER(n));
    io_put16(ENTRY(n, RX_COUNT), ROOM_64);
    io_put(EPR(n), type | (uint32_t)n | CTR_RX | CTR_TX);
    endpoint(n, RX_BITS | TX_BITS, STAT_RX(rx) | STAT_TX(tx));
}

static void configure(bool on) {
    configured = false;
    unfetched = false;
    came = taken = 0;
    set_up(DATA, TYPE_BULK, on ? VALID : DISABLED, on ? NAK : DISABLED);
    set_up(NOTIFY, TYPE_INTERRUPT, DISABLED, on ? NAK : DISABLED);
    configured = on;
    tried = tried && !on;
}

/* --------------------------------------------------- questions of the computer */

static struct {
    const uint8_t *from; /* the answer, and how much of it is left */
    uint32_t left;
    bool sends, ends_short; /* an empty packet has to say that this is all */
    bool takes_coding;
    uint8_t address; /* counts from the end of the request on */
} asked;
static uint8_t coding[7] = {0x00, 0xc2, 0x01, 0, 0, 0, 8}; /* 115200 8N1, until somebody says otherwise */
static uint8_t small[2];

static void send_more(void) {
    uint32_t n = asked.left < PACKET ? asked.left : PACKET;
    asked.sends = asked.left > n || (n == PACKET && asked.ends_short);
    put_packet(CONTROL, asked.from, n);
    asked.from += n;
    asked.left -= n;
}

static uint32_t descriptor(uint32_t kind, uint32_t index) {
    static const uint8_t english[] = {4, 3, 0x09, 0x04};
    asked.from = text;
    switch (kind << 8 | index) {
    case 0x100:
        asked.from = device;
        return sizeof device;
    case 0x200:
        asked.from = config;
        return sizeof config;
    case 0x300:
        asked.from = english;
        return sizeof english;
    case 0x301:
        return text_is(BOARD_NAME, sizeof BOARD_NAME);
    case 0x302:
        return text_is_number();
    default:
        return 0;
    }
}

/* Endpoint `which` as the computer names it: with bit 7 for the way to it. */
static bool halt(uint32_t which, bool on) {
    uint32_t n = which & 15;
    if (!configured || (n != DATA && which != (0x80 | NOTIFY)))
        return n == CONTROL;
    if (which & 0x80)
        endpoint((int)n, TX_BITS, STAT_TX(on ? STALL : NAK));
    else
        endpoint((int)n, RX_BITS, STAT_RX(on ? STALL : came ? NAK : VALID));
    if (which == (0x80 | DATA))
        unfetched = false;
    return true;
}
static bool halted(uint32_t which) {
    uint32_t e = io_get(EPR(which & 3));
    return which & 15 && (which & 0x80 ? e >> 4 & 3 : e >> 12 & 3) == STALL;
}

/* False: it knows nothing of the kind. `count` is the length of its answer. */
static bool answer(uint32_t request, uint32_t value, uint32_t index, uint32_t *count) {
    asked.from = small;
    small[0] = small[1] = 0;
    *count = 0;
    switch (request) {
    case 0x8006:
        *count = descriptor(value >> 8, value & 0xff);
        return *count;
    case 0x0005: /* SET_ADDRESS */
        asked.address = (uint8_t)(value & 127);
        return true;
    case 0x0009: /* SET_CONFIGURATION */
        if (value > 1)
            return false;
        configure(value);
        return true;
    case 0x8008:
        small[0] = configured;
        *count = 1;
        return true;
    case 0x8200: /* GET_STATUS */
        small[0] = halted(index);
        *count = 2;
        return true;
    case 0x8000:
    case 0x8100:
        *count = 2;
        return true;
    case 0x0201: /* CLEAR_FEATURE and SET_FEATURE of an endpoint */
    case 0x0203:
        return !value && halt(index, (request & 0xff) == 3);
    case 0x810a: /* GET_INTERFACE and SET_INTERFACE: each has one setting */
        *count = 1;
        return true;
    case 0x010b:
        return !value;
    case 0x2120: /* SET_LINE_CODING */
        asked.takes_coding = true;
        return true;
    case 0xa121:
        asked.from = coding;
        *count = sizeof coding;
        return true;
    case 0x2122: /* SET_CONTROL_LINE_STATE */
        return true;
    default:
        return false;
    }
}

static void request(void) {
    uint32_t half[4], count;
    for (uint32_t i = 0; i < COUNT(half); i++)
        half[i] = io_get16(PACKETS + RX_BUFFER(CONTROL) + 2 * i);
    asked.sends = asked.takes_coding = false;
    asked.address = 0;
    if (!answer(LOW(half[0]) << 8 | HIGH(half[0]), half[1], half[2], &count)) {
        endpoint(CONTROL, STAT_RX(3) | STAT_TX(3), STAT_RX(STALL) | STAT_TX(STALL));
        return;
    }
    asked.ends_short = count < half[3];
    asked.left = count < half[3] ? count : half[3];
    if (!asked.takes_coding)
        send_more(); /* with nothing to say that is the agreement */
    endpoint(CONTROL, STAT_RX(3), STAT_RX(VALID));
}

static void control_took(uint32_t was) {
    if (was & SETUP) {
        request();
        return;
    }
    if (asked.takes_coding) {
        asked.takes_coding = false;
        for (uint32_t i = 0; i < sizeof coding; i++)
            coding[i] = (uint8_t)packet_byte(CONTROL, i);
        put_packet(CONTROL, NULL, 0);
    }
    endpoint(CONTROL, STAT_RX(3), STAT_RX(VALID));
}

static void control_sent(void) {
    if (asked.address)
        io_put(DADDR, BIT(7) | asked.address);
    asked.address = 0;
    if (asked.sends)
        send_more();
}

/* --------------------------------------------------------------- interrupts */

static void bus_reset(void) {
    configured = asleep = unfetched = false;
    came = taken = 0;
    asked.sends = asked.takes_coding = false;
    asked.address = 0;
    io_put(CNTR, EVENTS);
    io_put(BTABLE, 0);
    set_up(CONTROL, TYPE_CONTROL, VALID, NAK);
    io_put(DADDR, BIT(7));
}

void USB_LP_IRQHandler(void);
void USB_LP_IRQHandler(void) {
    uint32_t status = io_get(ISTR);
    /* Only those that are written as 0 are cleared. */
    if (status & RESET) {
        io_put(ISTR, ~RESET);
        bus_reset();
        tried = true;
    }
    if (status & WKUP) {
        io_put(ISTR, ~WKUP);
        io_clear(CNTR, FSUSP);
        asleep = false;
    }
    if (status & SUSP) {
        io_put(ISTR, ~SUSP);
        io_set(CNTR, FSUSP);
        asleep = true;
        asleep_from = hal_millis();
    }
    while ((status = io_get(ISTR)) & CTR) {
        int n = (int)(status & 15);
        uint32_t was = io_get(EPR(n));
        /* What was sent comes first: a new request may have come after it. */
        if (was & CTR_TX) {
            io_put(EPR(n), (was & PLAIN) | CTR_RX);
            if (n == CONTROL)
                control_sent();
            else if (n == DATA)
                unfetched = false;
        }
        if (was & CTR_RX) {
            io_put(EPR(n), (was & PLAIN) | CTR_TX);
            if (n == CONTROL) {
                control_took(was);
            } else {
                taken = 0;
                came = io_get16(ENTRY(n, RX_COUNT)) & 0x3ff;
                if (!came)
                    endpoint(n, STAT_RX(3), STAT_RX(VALID));
            }
        }
    }
    io_barrier();
}

/* CRS trims two steps with a frame at the most, 0.2 %, and a computer that leaves the 10 ms of USB 2.0, 7.1.7.5,
 * would be answered by a clock that is still wrong. The counter of HSI48 tells how far off it is, of 48000 (RM 8.4.5).
 */
void CRS_IRQHandler(void);
void CRS_IRQHandler(void) {
    enum { STEP = 48000 * 18 / 10000 }; /* 0.18 % at the most (DS12589 table 43), so that it never goes too far */
    uint32_t isr = io_get(CRS_ISR), cr = io_get(CRS_CR), steps = (isr >> 16) / STEP;
    io_put(CRS_ICR, SYNCWARN);
    if (isr & SYNCWARN && steps > 2) { /* which two are done */
        uint32_t trim = cr >> 8 & 127, more = steps - 2, room = isr & BIT(15) ? 127 - trim : trim;
        more = more < room ? more : room;
        cr &= ~(127u << 8 | AUTOTRIMEN);
        io_clear(CRS_CR, AUTOTRIMEN); /* while it is set TRIM is read-only */
        io_put(CRS_CR, cr | (isr & BIT(15) ? trim + more : trim - more) << 8);
        io_set(CRS_CR, AUTOTRIMEN);
    }
    io_barrier();
}

/* ----------------------------------------------------------------- hal_usb.h */

void hal_usb_init(hal_usb port) {
    (void)port; /* there is only this pair of pins */
    io_set(RCC_CRRCR, BIT(0));
    turns(RCC_CRRCR, BIT(1), BIT(1), 1000);
    io_change(RCC_CCIPR, 3u << 26, 0);
    clocks_on(RCC_APB1ENR1, BIT(8) | BIT(23));
    /* HSI48 may be 3 % off (DS12589 table 43), and 0.25 % are allowed: the frames of the computer trim it. */
    io_put(CRS_CR, 64u << 8 | AUTOTRIMEN | CEN | SYNCWARN);
    irq_enable(IRQ_CRS, FIRST_BUSES);
    io_put(CNTR, FRES);
    hal_delay_us(1); /* for the transceiver to start; no document of this chip gives a time */
    io_put(CNTR, 0);
    io_put(ISTR, 0);
    deaf = false;
    bus_reset();
    irq_enable(IRQ_USB_LP, FIRST_BUSES);
    io_put(BCDR, BIT(15)); /* the pull-up that tells the computer of the device */
}

bool hal_usb_given_up(hal_usb port) {
    (void)port;
    uint32_t old = irqs_off();
    bool alone = tried && asleep && hal_millis() - asleep_from > GIVEN_UP_MS;
    irqs_back(old);
    return alone;
}

void hal_usb_replug(hal_usb port) {
    (void)port;
    io_put(BCDR, 0);
    tried = false;
    hal_delay_us(10000);
    io_put(BCDR, BIT(15));
}

static bool room(void) {
    uint32_t since = hal_micros();
    while (!configured || unfetched) {
        if (deaf || hal_micros() - since > PATIENCE_US) {
            deaf = true;
            return false;
        }
    }
    deaf = false;
    return true;
}

int hal_usb_write(hal_usb port, const void *data, size_t n) {
    (void)port;
    const uint8_t *from = data;
    /* The computer takes only a packet that is not full for the end of a text. */
    for (uint32_t count = n ? PACKET : 0; count == PACKET;) {
        if (!room())
            return HAL_ETIMEOUT;
        count = n < PACKET ? (uint32_t)n : PACKET;
        uint32_t old = irqs_off(); /* a reset of the bus must not come in between */
        if (configured) {
            unfetched = true;
            put_packet(DATA, from, count);
        }
        irqs_back(old);
        from += count;
        n -= count;
    }
    return HAL_OK;
}

int hal_usb_puts(hal_usb port, const char *string) {
    size_t n = 0;
    while (string[n])
        n++;
    return hal_usb_write(port, string, n);
}

int hal_usb_get(hal_usb port) {
    (void)port;
    int byte = -1;
    uint32_t old = irqs_off();
    if (taken < came) {
        byte = (int)packet_byte(DATA, taken++);
        if (taken == came) {
            came = taken = 0;
            endpoint(DATA, STAT_RX(3), STAT_RX(VALID));
        }
    }
    irqs_back(old);
    return byte;
}

bool hal_usb_connected(hal_usb port) {
    (void)port;
    return configured && !asleep;
}
