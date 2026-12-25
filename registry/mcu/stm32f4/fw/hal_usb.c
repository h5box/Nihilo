/* hal_usb.c - hal_usb.h with OTG_FS (RM chapter 34): a serial port after the USB class for communication
 * devices (CDC 1.2 with the abstract control model of PSTN 1.2), which Windows, macOS and Linux know
 * without a driver.
 *
 * Only the interrupt talks to the hardware. The program fills and empties two rings and wakes it. */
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

#define USB(offset) (0x50000000u + (offset))
#define GAHBCFG USB(0x008)
#define GUSBCFG USB(0x00c)
#define FDMOD BIT(30)
#define TRDT_FAST (6u << 10) /* RM table 204, for an HCLK above 32 MHz */
#define GRSTCTL USB(0x010)
#define FLUSH_RECEIVED BIT(4)
#define FLUSH_SENT BIT(5)
#define GINTSTS USB(0x014)
#define GINTMSK USB(0x018)
#define RXFLVL BIT(4)
#define USBSUSP BIT(11)
#define USBRST BIT(12)
#define IEPINT BIT(18)
#define OEPINT BIT(19)
#define GRXSTSP USB(0x020)
enum { GOT_DATA = 2, GOT_SETUP = 6 };
#define GRXFSIZ USB(0x024)
#define DIEPTXF(n) USB((n) ? 0x100 + 4 * (n) : 0x028)
#define GCCFG USB(0x038)
#define PWRDWN BIT(16)
#define NOVBUSSENS BIT(21)
#define DCFG USB(0x800)
#define DCTL USB(0x804)
#define SDIS BIT(1)
#define DSTS USB(0x808)
#define SUSPSTS BIT(0)
#define DIEPMSK USB(0x810)
#define DOEPMSK USB(0x814)
#define XFRC BIT(0)
#define EPDISD BIT(1)
#define STUP BIT(3)
#define DAINTMSK USB(0x81c)
#define DIEPCTL(n) USB(0x900 + 0x20 * (n))
#define DIEPINT(n) USB(0x908 + 0x20 * (n))
#define DIEPTSIZ(n) USB(0x910 + 0x20 * (n))
#define DOEPCTL(n) USB(0xb00 + 0x20 * (n))
#define DOEPINT(n) USB(0xb08 + 0x20 * (n))
#define DOEPTSIZ(n) USB(0xb10 + 0x20 * (n))
#define USBAEP BIT(15)
#define TYPE_BULK (2u << 18)
#define TYPE_INTERRUPT (3u << 18)
#define STALL BIT(21)
#define TXFNUM(n) ((uint32_t)(n) << 22)
#define CNAK BIT(26)
#define SNAK BIT(27)
#define SD0PID BIT(28)
#define EPDIS BIT(30)
#define EPENA BIT(31)
#define PACKETS(n) ((uint32_t)(n) << 19)
#define THREE_SETUPS (3u << 29)
#define FIFO(n) USB(0x1000 + 0x1000 * (n))

#define RCC_AHB2RSTR (RCC_ + 0x14)
#define RCC_AHB2ENR (RCC_ + 0x34)
#define NVIC_ISPR(irq) (0xe000e200u + 4 * ((uint32_t)(irq) / 32))
#define OTG_FS BIT(7)
enum { IRQ_OTG_FS = 67 };

/* The endpoints; the third one is part of the class and never says anything. */
enum { CONTROL, SERIAL, NOTIFY };
enum { PACKET = 64, NOTIFY_PACKET = 8 };
/* Where the FIFOs lie, in words of a RAM that has 320. Received are two packets and what RM 34.13.1 wants. */
enum { RECEIVE_DEPTH = 128, CONTROL_DEPTH = 16, SERIAL_DEPTH = 128, NOTIFY_DEPTH = 16 };

#define PATIENCE_US 20000u
#define GIVEN_UP_MS 1000u /* between two attempts of a computer it is quiet for less */

typedef struct {
    uint8_t bytes[512]; /* a power of two */
    volatile uint32_t head, tail;
} ring;
static ring to_host, from_host;
static uint32_t going; /* bytes of to_host that have been given to the endpoint */
/* It has something to do, if only an empty packet. EPENA goes out before the interrupt hears of the end, so it
 * cannot tell whether `going` has been counted. */
static bool sending;
static bool last_was_full;            /* the last packet was: an empty one has to end the text */
static volatile bool open;            /* configured by the computer */
static bool deaf;                     /* the computer did not fetch in time */
static volatile bool tried;           /* the computer has begun with the device and not come to its end */
static volatile uint32_t asleep_from; /* ms */

static struct {
    uint32_t setup[2];
    const uint8_t *data;
    uint32_t left;
    bool then_empty; /* the answer is shorter than asked and ends with a full packet */
    bool takes;      /* data for the request are to come */
} control;
static uint8_t line_coding[7] = {0x00, 0xc2, 0x01, 0, 0, 0, 8}; /* 115200 8N1, which nobody acts on */
static uint32_t scratch[PACKET / 4];

static uint32_t least(uint32_t a, uint32_t b) {
    return a < b ? a : b;
}

/* ------------------------------------------------------------ descriptors */

#define LOW(n) ((n) & 0xff)
#define HIGH(n) ((n) >> 8 & 0xff)
/* clang-format off */
static const uint8_t device_descriptor[] = {
    18, 1, 0x00, 0x02, 2, 0, 0, PACKET,
    LOW(BOARD_CHIP_USB_VENDOR), HIGH(BOARD_CHIP_USB_VENDOR), LOW(BOARD_CHIP_USB_PRODUCT), HIGH(BOARD_CHIP_USB_PRODUCT),
    0x00, 0x01, 0, 1, 2, 1,
};
/* The device is allowed all that a port gives, 500 mA: what the board takes nobody tells here. */
static const uint8_t config_descriptor[] = {
    9, 2, 67, 0, 2, 1, 0, 0x80, 250,
    9, 4, 0, 0, 1, 2, 2, 0, 0,              /* the abstract control model */
    5, 0x24, 0, 0x10, 0x01,
    5, 0x24, 1, 0, 1,
    4, 0x24, 2, 2,                          /* knows the settings of the line */
    5, 0x24, 6, 0, 1,
    7, 5, 0x80 | NOTIFY, 3, NOTIFY_PACKET, 0, 255,
    9, 4, 1, 0, 2, 10, 0, 0, 0,             /* its data */
    7, 5, SERIAL, 2, PACKET, 0, 0,
    7, 5, 0x80 | SERIAL, 2, PACKET, 0, 0,
};
/* clang-format on */
_Static_assert(sizeof config_descriptor == 67, "the length in it");

/* RM 39.1: the number of this chip, by which a computer finds the port again */
#define UNIQUE_ID 0x1fff7a10u

/* A text becomes a descriptor in `scratch`; returns its length. */
static uint32_t describe(const char *text) {
    uint8_t *to = (uint8_t *)scratch;
    uint32_t n = 2;
    for (; *text && n + 1 < sizeof scratch; n += 2) {
        to[n] = (uint8_t)*text++;
        to[n + 1] = 0;
    }
    to[0] = (uint8_t)n;
    to[1] = 3;
    return n;
}

static uint32_t string(uint32_t index) {
    char number[25] = "";
    if (!index) { /* the languages: English */
        scratch[0] = 0x04090304;
        return 4;
    }
    if (index == 1)
        return describe(BOARD_NAME);
    if (index > 2)
        return 0;
    for (uint32_t i = 0; i < 24; i++)
        number[i] = "0123456789ABCDEF"[io_get(UNIQUE_ID + 4 * (i / 8)) >> (28 - 4 * (i % 8)) & 15];
    return describe(number);
}

/* -------------------------------------------------------------- endpoints */

static void put_packet(uint32_t endpoint, const uint8_t *data, uint32_t n) {
    for (uint32_t i = 0; i < n; i += 4) {
        uint32_t word = 0;
        for (uint32_t k = i; k < i + 4 && k < n; k++)
            word |= (uint32_t)data[k] << 8 * (k - i);
        io_put(FIFO(endpoint), word);
    }
}

/* The next packet of an answer */
static void answer(void) {
    uint32_t n = least(control.left, PACKET);
    io_put(DIEPTSIZ(CONTROL), PACKETS(1) | n);
    io_put(DIEPCTL(CONTROL), EPENA | CNAK);
    put_packet(CONTROL, control.data, n);
    control.data += n;
    control.left -= n;
    if (!control.left && n < PACKET)
        control.then_empty = false;
}

/* For a packet of a control transfer, or its status, and for the next request */
static void await_control(void) {
    io_put(DOEPTSIZ(CONTROL), THREE_SETUPS | PACKETS(1) | PACKET);
    io_put(DOEPCTL(CONTROL), EPENA | CNAK);
}

/* An endpoint that still has something to send forgets it. RM 34.17.6 */
static void stop_sending(uint32_t endpoint) {
    if (io_get(DIEPCTL(endpoint)) & EPENA) {
        io_set(DIEPCTL(endpoint), EPDIS | SNAK);
        if (!turns(DIEPINT(endpoint), EPDISD, EPDISD, 100))
            io_give_up();
    }
    io_put(DIEPINT(endpoint), EPDISD | XFRC);
    io_put(GRSTCTL, FLUSH_SENT | endpoint << 6);
    if (!turns(GRSTCTL, FLUSH_SENT, 0, 100))
        io_give_up();
}

/* What the computer has fetched of the last lot is done with. */
static void sent(uint32_t bytes) {
    to_host.tail += bytes;
    going = 0;
    sending = false;
}

/* Connection lost: the packets that were not fetched are sent again on the next one. */
static void hang_up(void) {
    if (sending) {
        uint32_t left = io_get(DIEPTSIZ(SERIAL)) >> 19 & 0x3ff, all = (going + PACKET - 1) / PACKET;
        sent(least((all - left) * PACKET, going));
    }
    last_was_full = false;
    open = false;
}

static void send_more(void) {
    uint32_t waiting = to_host.head - to_host.tail;
    if (!open || sending || (!waiting && !last_was_full))
        return;
    uint32_t n = least(waiting, sizeof to_host.bytes);
    io_put(DIEPTSIZ(SERIAL), PACKETS(n ? (n + PACKET - 1) / PACKET : 1) | n);
    io_set(DIEPCTL(SERIAL), EPENA | CNAK);
    for (uint32_t i = 0; i < n; i += 4) {
        uint32_t word = 0;
        for (uint32_t k = i; k < i + 4 && k < n; k++)
            word |= (uint32_t)to_host.bytes[(to_host.tail + k) % sizeof to_host.bytes] << 8 * (k - i);
        io_put(FIFO(SERIAL), word);
    }
    going = n;
    sending = true;
    last_was_full = n && n % PACKET == 0;
}

/* While there is no room for a packet the computer has to wait. */
static void receive_more(void) {
    if (!open || io_get(DOEPCTL(SERIAL)) & EPENA || sizeof from_host.bytes - (from_host.head - from_host.tail) < PACKET)
        return;
    io_put(DOEPTSIZ(SERIAL), PACKETS(1) | PACKET);
    io_set(DOEPCTL(SERIAL), EPENA | CNAK);
}

/* --------------------------------------------------------------- requests */

static void configure(uint32_t value) {
    if (open)
        hang_up();
    stop_sending(SERIAL);
    uint32_t on = value ? USBAEP | SD0PID | SNAK : SNAK;
    io_put(DIEPCTL(SERIAL), on | TYPE_BULK | TXFNUM(SERIAL) | PACKET);
    io_put(DIEPCTL(NOTIFY), on | TYPE_INTERRUPT | TXFNUM(NOTIFY) | NOTIFY_PACKET);
    io_put(DOEPCTL(SERIAL), on | TYPE_BULK | PACKET);
    open = value;
    tried = tried && !value;
}

/* Stops an endpoint, or starts it anew. */
static bool halt(uint32_t endpoint, bool on) {
    uint32_t n = endpoint & 15, at = endpoint & 0x80 ? DIEPCTL(n) : DOEPCTL(n);
    if (n > NOTIFY || (n == NOTIFY && !(endpoint & 0x80)))
        return false;
    if (n)
        io_change(at, STALL, on ? STALL : SD0PID);
    return true;
}

/* The answer to a request into `control`; false if there is no such request. Its first two bytes make
 * the case: what kind it is, and which. */
static bool request(uint32_t what, uint32_t value, uint32_t index) {
    static const uint8_t zeros[2];
    control.data = (const uint8_t *)scratch;
    control.left = 0;
    switch (what) {
    case 0x8000: /* GET_STATUS */
    case 0x8100:
        control.data = zeros;
        control.left = 2;
        return true;
    case 0x8200:
        if ((index & 15) > NOTIFY)
            return false;
        scratch[0] = (io_get(index & 0x80 ? DIEPCTL(index & 15) : DOEPCTL(index & 15)) & STALL) != 0;
        control.left = 2;
        return true;
    case 0x0201: /* CLEAR_FEATURE and SET_FEATURE of an endpoint */
    case 0x0203:
        return !value && halt(index, what == 0x0203);
    case 0x0005: /* SET_ADDRESS; the core waits for the status by itself */
        io_change(DCFG, 0x7fu << 4, (value & 0x7f) << 4);
        return true;
    case 0x8006: /* GET_DESCRIPTOR */
        if (value >> 8 == 1) {
            control.data = device_descriptor;
            control.left = sizeof device_descriptor;
        } else if (value == 0x200) {
            control.data = config_descriptor;
            control.left = sizeof config_descriptor;
        } else if (value >> 8 == 3) {
            control.left = string(value & 0xff);
        }
        return control.left;
    case 0x8008: /* GET_CONFIGURATION */
        scratch[0] = open;
        control.left = 1;
        return true;
    case 0x0009: /* SET_CONFIGURATION */
        if (value > 1)
            return false;
        configure(value);
        return true;
    case 0x810a: /* GET_INTERFACE and SET_INTERFACE: each has one setting */
        control.data = zeros;
        control.left = 1;
        return open;
    case 0x010b:
        return open && !value;
    case 0x2120: /* SET_LINE_CODING; the data are put into its place as they come */
    case 0x2122: /* SET_CONTROL_LINE_STATE */
    case 0x2123: /* SEND_BREAK */
        return true;
    case 0xa121: /* GET_LINE_CODING */
        control.data = line_coding;
        control.left = sizeof line_coding;
        return true;
    }
    return false;
}

static void begin_request(void) {
    uint32_t first = control.setup[0], asked = control.setup[1] >> 16;
    bool in = first & 0x80;
    uint32_t what = LOW(first) << 8 | HIGH(first);
    stop_sending(CONTROL); /* an answer that the computer did not want to hear to its end */
    control.takes = false;
    if (!request(what, first >> 16, control.setup[1] & 0xffff) || (!in && asked > PACKET)) {
        io_set(DIEPCTL(CONTROL), STALL);
        io_put(DOEPTSIZ(CONTROL), THREE_SETUPS);
        io_set(DOEPCTL(CONTROL), STALL);
        return;
    }
    control.then_empty = control.left < asked;
    control.left = least(control.left, asked);
    control.takes = !in && asked;
    await_control();
    if (!control.takes)
        answer();
}

/* -------------------------------------------------------------- interrupt */

/* One entry of the receive FIFO */
static void fetch(void) {
    uint32_t entry = io_get(GRXSTSP), n = entry >> 4 & 0x7ff, what = entry >> 17 & 15;
    bool serial = what == GOT_DATA && (entry & 15) == SERIAL;
    bool coding = what == GOT_DATA && !serial && control.takes && LOW(control.setup[0] >> 8) == 0x20;
    for (uint32_t i = 0; i < n; i += 4) {
        uint32_t word = io_get(FIFO(CONTROL));
        if (what == GOT_SETUP)
            control.setup[i / 4 & 1] = word;
        for (uint32_t k = i; k < i + 4 && k < n; k++, word >>= 8) {
            if (serial)
                from_host.bytes[from_host.head++ % sizeof from_host.bytes] = (uint8_t)word;
            else if (coding && k < sizeof line_coding)
                line_coding[k] = (uint8_t)word;
        }
    }
}

static void bus_reset(void) {
    hang_up();
    for (uint32_t n = CONTROL; n <= NOTIFY; n++)
        stop_sending(n);
    io_set(DOEPCTL(CONTROL), SNAK);
    io_put(GRSTCTL, FLUSH_RECEIVED);
    io_clear(DCFG, 0x7fu << 4);
    if (!(io_get(DOEPCTL(CONTROL)) & EPENA)) /* else await_control() has done it, and it must not change */
        io_put(DOEPTSIZ(CONTROL), THREE_SETUPS);
    control.takes = control.then_empty = false;
    control.left = 0;
}

void OTG_FS_IRQHandler(void);
void OTG_FS_IRQHandler(void) {
    uint32_t why = io_get(GINTSTS);
    if (why & USBRST) {
        io_put(GINTSTS, USBRST);
        tried = true;
        bus_reset();
    }
    if (why & USBSUSP) {
        io_put(GINTSTS, USBSUSP);
        asleep_from = hal_millis();
    }
    while (io_get(GINTSTS) & RXFLVL)
        fetch();
    uint32_t ended = io_get(DOEPINT(CONTROL)), answered = io_get(DIEPINT(CONTROL));
    io_put(DOEPINT(CONTROL), ended & (XFRC | STUP));
    io_put(DIEPINT(CONTROL), answered & XFRC);
    if (ended & STUP) {
        begin_request();
    } else if (ended & XFRC && control.takes) {
        control.takes = false;
        answer();
    } else if (answered & XFRC && (control.left || control.then_empty)) {
        control.then_empty = control.left ? control.then_empty : false;
        answer();
    }
    uint32_t done = io_get(DIEPINT(SERIAL)) & XFRC;
    if (done) {
        io_put(DIEPINT(SERIAL), done);
        sent(going);
    }
    io_put(DOEPINT(SERIAL), XFRC);
    send_more();
    receive_more();
}

/* -------------------------------------------------------- for the program */

static void wake_interrupt(void) {
    io_barrier();
    io_put(NVIC_ISPR(IRQ_OTG_FS), BIT(IRQ_OTG_FS & 31));
}

void hal_usb_init(hal_usb port) {
#if BOARD_CHIP_HSE_HERTZ
    to_host.head = to_host.tail = from_host.head = from_host.tail = 0;
    going = 0;
    last_was_full = sending = open = deaf = tried = false;
    clocks_on(RCC_AHB2ENR, OTG_FS);
    io_set(RCC_AHB2RSTR, OTG_FS);
    io_clear(RCC_AHB2RSTR, OTG_FS);
    pin_signal(port.dp, PUSH_PULL, NO_PULL);
    pin_signal(port.dm, PUSH_PULL, NO_PULL);
    io_put(GUSBCFG, FDMOD | TRDT_FAST);
    hal_sleep_ms(25); /* RM 34.16.2, before the core is a device */
    io_set(DCTL, SDIS);
    io_set(DCFG, 3); /* full speed */
    io_put(GRXFSIZ, RECEIVE_DEPTH);
    uint32_t start = RECEIVE_DEPTH;
    io_put(DIEPTXF(CONTROL), (uint32_t)CONTROL_DEPTH << 16 | start);
    start += CONTROL_DEPTH;
    io_put(DIEPTXF(SERIAL), (uint32_t)SERIAL_DEPTH << 16 | start);
    start += SERIAL_DEPTH;
    io_put(DIEPTXF(NOTIFY), (uint32_t)NOTIFY_DEPTH << 16 | start);
    io_put(DIEPMSK, XFRC);
    io_put(DOEPMSK, XFRC | STUP);
    io_put(DAINTMSK, BIT(CONTROL) | BIT(SERIAL) | BIT(16 + CONTROL) | BIT(16 + SERIAL));
    io_put(DOEPTSIZ(CONTROL), THREE_SETUPS);
    io_put(GINTSTS, ~0u);
    io_put(GINTMSK, RXFLVL | USBSUSP | USBRST | IEPINT | OEPINT);
    io_put(GAHBCFG, BIT(0)); /* interrupts */
    irq_enable(IRQ_OTG_FS, FIRST_BUSES);
    io_put(GCCFG, PWRDWN | NOVBUSSENS);
    io_clear(DCTL, SDIS);
#else
    (void)port; /* the oscillator inside is too far off for USB */
#endif
}

bool hal_usb_given_up(hal_usb port) {
    (void)port;
#if BOARD_CHIP_HSE_HERTZ
    uint32_t old = irqs_off();
    bool alone = tried && io_get(DSTS) & SUSPSTS && hal_millis() - asleep_from > GIVEN_UP_MS;
    irqs_back(old);
    return alone;
#else
    return false;
#endif
}

void hal_usb_replug(hal_usb port) {
    (void)port;
#if BOARD_CHIP_HSE_HERTZ
    io_set(DCTL, SDIS); /* takes the pull-up off, by which the computer sees the device */
    tried = false;
    hal_delay_us(10000);
    io_clear(DCTL, SDIS);
#endif
}

int hal_usb_write(hal_usb port, const void *data, size_t n) {
    (void)port;
    const uint8_t *bytes = data;
    uint32_t since = hal_micros(), fetched = to_host.tail;
    for (size_t i = 0; i < n;) {
        if (open && to_host.head - to_host.tail < sizeof to_host.bytes) {
            to_host.bytes[to_host.head % sizeof to_host.bytes] = bytes[i++];
            io_barrier(); /* the byte before the count that tells of it */
            to_host.head++;
            deaf = false;
            continue;
        }
        wake_interrupt();
        if (to_host.tail != fetched) {
            fetched = to_host.tail;
            since = hal_micros();
        } else if (deaf || hal_micros() - since > PATIENCE_US) {
            deaf = true;
            return HAL_ETIMEOUT;
        }
    }
    wake_interrupt();
    return HAL_OK;
}

int hal_usb_puts(hal_usb port, const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    return hal_usb_write(port, text, n);
}

int hal_usb_get(hal_usb port) {
    (void)port;
    if (from_host.head == from_host.tail)
        return -1;
    uint8_t byte = from_host.bytes[from_host.tail % sizeof from_host.bytes];
    io_barrier();
    from_host.tail++;
    if (sizeof from_host.bytes - (from_host.head - from_host.tail) == PACKET)
        wake_interrupt();
    return byte;
}

/* A computer begins a frame every millisecond; after 6 ms without one the core counts as suspended. */
bool hal_usb_connected(hal_usb port) {
    (void)port;
    return open && !(io_get(DSTS) & SUSPSTS);
}
