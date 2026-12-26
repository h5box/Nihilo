/* hal_usb.c - hal_usb.h for the RP2350 (DS 12.7) and the RP2040: a serial port after the USB class for communication
 * devices (CDC 1.2 with the abstract control model of PSTN 1.2), which Windows, macOS and Linux know without a driver.
 *
 * Only the interrupt talks to the hardware. The program fills and empties two rings and wakes it. */
#include "hal_usb.h"
#include "board.h"
#include "hal_timer.h"
#include <rp2.h>

/* What the source does not tell with `usb-vendor` and `usb-product`: numbers for trials,
 * https://pid.codes/1209/0001/ */
#ifndef BOARD_CHIP_USB_VENDOR
#define BOARD_CHIP_USB_VENDOR 0x1209
#endif
#ifndef BOARD_CHIP_USB_PRODUCT
#define BOARD_CHIP_USB_PRODUCT 0x0001
#endif

/* The memory that it shares with the processor: the last request, the settings of the endpoints, and their buffers.
 * Endpoint 0 has the places that DS 12.7.3.7 gives it. */
#define SHARED(offset) (0x50100000u + (offset))
#define CONTROL_REGISTER(e) SHARED(4 * (e)) /* of all but those of endpoint 0 */
#define BUFFER_CONTROL(e) SHARED(0x80 + 4 * (e))
#define ENABLE BIT(31)
#define TELL_EACH BIT(29) /* buffer */
#define TYPE_BULK (2u << 26)
#define TYPE_INTERRUPT (3u << 26)
#define FULL BIT(15)
#define DATA1 BIT(13)
#define STALL BIT(11)
#define AVAILABLE BIT(10)
#define LENGTH 0x3ffu

#define USB(offset) (0x50110000u + (offset))
#define ADDR_ENDP USB(0x00)
#define MAIN_CTRL USB(0x40)
#define CONTROLLER_EN BIT(0)
#define SIE_CTRL USB(0x4c)
#define PULLUP_EN BIT(16)
#define EP0_INT_1BUF BIT(29)
#define SIE_STATUS USB(0x50)
#define LINE_STATE (3u << 2)
#define SUSPENDED BIT(4)
#define SETUP_REC BIT(17)
#define BUS_RESET BIT(19)
#define BUFF_STATUS USB(0x58)
#define EP_ABORT USB(0x60)
#define EP_ABORT_DONE USB(0x64)
#define EP_STALL_ARM USB(0x68)
#define USB_MUXING USB(0x74)
#define TO_PHY BIT(0)
#define SOFTCON BIT(3)
#define USB_PWR USB(0x78)
#define VBUS_DETECT BIT(2)
#define VBUS_DETECT_OVERRIDE_EN BIT(3)
#define INTE USB(0x90)
#define INTS USB(0x98)
enum { INT_BUFF_STATUS = 1 << 4, INT_BUS_RESET = 1 << 12, INT_DEV_SUSPEND = 1 << 14, INT_SETUP_REQ = 1 << 16 };

/* An endpoint and its direction, in the order of BUFF_STATUS. The last is part of the class and never says anything. */
enum { ANSWER, REQUEST, TO_HOST, FROM_HOST, NOTIFY, ENDPOINTS };
enum { PACKET = 64, NOTIFY_PACKET = 8 };
static const uint16_t buffer[ENDPOINTS] = {0x100, 0x100, 0x180, 0x1c0, 0x200};

#define PATIENCE_US 20000u
#define GIVEN_UP_MS 1000u /* between two attempts of a computer it is quiet for less */

typedef struct {
    uint8_t bytes[512]; /* a power of two */
    volatile uint32_t head, tail;
} ring;
static ring to_host, from_host;
static uint32_t going; /* bytes of to_host that lie in the buffer of the endpoint */
static bool sending;   /* there is a packet in it, if only an empty one */
/* The other endpoint has its buffer, or has filled it and nobody has looked yet: AVAILABLE goes out before that. */
static bool receiving;
static bool last_was_full;           /* the last packet was: an empty one has to end the text */
static volatile bool open;           /* configured by the computer */
static volatile bool tried;          /* it has begun with the device and not come to its end */
static volatile uint32_t quiet_from; /* ms: since it reset the device, sent it to sleep or woke it */
static bool deaf;                    /* the computer did not fetch in time */
static uint32_t odd;                 /* a bit for each endpoint whose next packet is a DATA1 */
static uint32_t halted;              /* and for each that the computer has stopped */

static struct {
    const uint8_t *data;
    uint32_t left;
    bool then_empty;  /* the answer is shorter than asked and ends with a full packet */
    bool takes;       /* data for the request are to come */
    bool coding;      /* which are for line_coding */
    uint32_t address; /* to be taken once the computer has fetched the answer */
} control;
static uint8_t line_coding[7] = {0x00, 0xc2, 0x01, 0, 0, 0, 8}; /* 115200 8N1, which nobody acts on */
static uint32_t scratch[PACKET / 4];
static uint64_t chip; /* its number, 0 for none */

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
    7, 5, 0x82, 3, NOTIFY_PACKET, 0, 255,
    9, 4, 1, 0, 2, 10, 0, 0, 0,             /* its data */
    7, 5, 0x01, 2, PACKET, 0, 0,
    7, 5, 0x81, 2, PACKET, 0, 0,
};
/* clang-format on */
_Static_assert(sizeof config_descriptor == 67, "the length in it");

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
    char number[17] = "";
    if (!index) { /* the languages: English */
        scratch[0] = 0x04090304;
        return 4;
    }
    if (index == 1)
        return describe(BOARD_NAME);
    if (index > 2)
        return 0;
    /* The number of this chip, by which a computer finds the port again */
    if (!chip)
        return 0;
    for (uint32_t i = 0; i < 16; i++)
        number[i] = "0123456789ABCDEF"[chip >> (60 - 4 * i) & 15];
    return describe(number);
}

/* -------------------------------------------------------------- endpoints */

/* Gives a buffer to the hardware. DS 12.7.3.7.1: that sees the last bit only once the others stand, which takes three
 * periods of its clock. */
static void give(uint32_t e, uint32_t what) {
    what |= odd & BIT(e) ? DATA1 : 0;
    io_put(BUFFER_CONTROL(e), what);
    for (uint32_t start = hal_cycles(); hal_cycles() - start < 12;) {
    }
    io_put(BUFFER_CONTROL(e), what | AVAILABLE);
}

/* The other way round. A packet that is under way ends first; BUFF_STATUS tells whether it has arrived. */
static void take_back(uint32_t e) {
    if (io_get(BUFFER_CONTROL(e)) & AVAILABLE) {
        bool aborts = usb_aborts();
        if (aborts) {
            io_set(EP_ABORT, BIT(e));
            if (!turns(EP_ABORT_DONE, BIT(e), BIT(e), 200))
                io_give_up();
        }
        io_put(BUFFER_CONTROL(e), 0);
        if (aborts) {
            io_put(EP_ABORT_DONE, BIT(e));
            io_clear(EP_ABORT, BIT(e));
        }
    }
}

/* A packet from `from`, which starts at `at` of a ring of `size` bytes, a power of two */
static void send(uint32_t e, const uint8_t *from, uint32_t at, uint32_t size, uint32_t n) {
    for (uint32_t i = 0; i < n; i += 4) {
        uint32_t word = 0;
        for (uint32_t k = i; k < i + 4 && k < n; k++)
            word |= (uint32_t)from[(at + k) & (size - 1)] << 8 * (k - i);
        io_put(SHARED(buffer[e] + i), word);
    }
    give(e, FULL | n);
}

/* The next packet of an answer */
static void answer(void) {
    uint32_t n = least(control.left, PACKET);
    send(ANSWER, control.data, 0, BIT(31), n);
    control.data += n;
    control.left -= n;
    if (!control.left && n < PACKET)
        control.then_empty = false;
}

/* What the computer has fetched is done with. */
static void sent(void) {
    if (!(io_get(BUFF_STATUS) & BIT(TO_HOST)))
        return;
    io_put(BUFF_STATUS, BIT(TO_HOST));
    to_host.tail += going;
    odd ^= BIT(TO_HOST);
    going = 0;
    sending = false;
}

/* What it has not fetched is sent again later. */
static void stop_sending(void) {
    take_back(TO_HOST);
    sent();
    going = 0;
    sending = last_was_full = false;
}

static void send_more(void) {
    uint32_t waiting = to_host.head - to_host.tail;
    if (!open || sending || halted & BIT(TO_HOST) || (!waiting && !last_was_full))
        return;
    going = least(waiting, PACKET);
    sending = true;
    last_was_full = going == PACKET;
    send(TO_HOST, to_host.bytes, to_host.tail, sizeof to_host.bytes, going);
}

static void received(void) {
    if (!(io_get(BUFF_STATUS) & BIT(FROM_HOST)))
        return;
    uint32_t n = io_get(BUFFER_CONTROL(FROM_HOST)) & LENGTH, word = 0;
    io_put(BUFF_STATUS, BIT(FROM_HOST));
    for (uint32_t i = 0; i < n; i++, word >>= 8) {
        if (i % 4 == 0)
            word = io_get(SHARED(buffer[FROM_HOST] + i));
        from_host.bytes[(from_host.head + i) % sizeof from_host.bytes] = (uint8_t)word;
    }
    io_barrier(); /* the bytes before the count that tells of them */
    from_host.head += n;
    odd ^= BIT(FROM_HOST);
    receiving = false;
}

/* While there is no room for a packet the computer has to wait. */
static void receive_more(void) {
    if (!open || halted & BIT(FROM_HOST) || receiving ||
        sizeof from_host.bytes - (from_host.head - from_host.tail) < PACKET)
        return;
    receiving = true;
    give(FROM_HOST, PACKET);
}

/* --------------------------------------------------------------- requests */

static void stop_receiving(void) {
    take_back(FROM_HOST);
    received();
    receiving = false;
}

static void configure(uint32_t value) {
    uint32_t on = value ? ENABLE | TELL_EACH : 0;
    stop_sending();
    stop_receiving();
    io_put(CONTROL_REGISTER(TO_HOST), on | TYPE_BULK | buffer[TO_HOST]);
    io_put(CONTROL_REGISTER(FROM_HOST), on | TYPE_BULK | buffer[FROM_HOST]);
    io_put(CONTROL_REGISTER(NOTIFY), on | TYPE_INTERRUPT | buffer[NOTIFY]);
    io_put(BUFFER_CONTROL(NOTIFY), 0);
    odd &= BIT(ANSWER) | BIT(REQUEST); /* the answer to this very request is still to come */
    halted = 0;
    open = value;
    tried = tried && !value;
}

/* Which of them the computer means, or ENDPOINTS */
static uint32_t named(uint32_t index) {
    uint32_t e = (index & 15) * 2 + !(index & 0x80);
    return index & ~0x8fu || e > NOTIFY ? ENDPOINTS : e;
}

/* Stops an endpoint, or starts it anew. */
static bool halt(uint32_t e, bool on) {
    if (e == ENDPOINTS || (e >= TO_HOST && !open))
        return false;
    if (e < TO_HOST)
        return true;
    if (e == TO_HOST)
        stop_sending();
    else if (e == FROM_HOST)
        stop_receiving();
    halted = on ? halted | BIT(e) : halted & ~BIT(e);
    odd &= ~BIT(e);
    io_put(BUFFER_CONTROL(e), on ? STALL : 0);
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
        if (named(index) == ENDPOINTS)
            return false;
        scratch[0] = halted >> named(index) & 1;
        control.left = 2;
        return true;
    case 0x0201: /* CLEAR_FEATURE and SET_FEATURE of an endpoint */
    case 0x0203:
        return !value && halt(named(index), what == 0x0203);
    case 0x0005: /* SET_ADDRESS */
        control.address = value & 0x7f;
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
    uint32_t first = io_get(SHARED(0)), second = io_get(SHARED(4)), asked = second >> 16;
    bool in = first & 0x80;
    uint32_t what = LOW(first) << 8 | HIGH(first);
    /* An answer that the computer did not want to hear to its end */
    take_back(ANSWER);
    take_back(REQUEST);
    io_put(BUFF_STATUS, BIT(ANSWER) | BIT(REQUEST));
    odd |= BIT(ANSWER) | BIT(REQUEST);
    control.takes = false;
    control.address = 0;
    if (!request(what, first >> 16, second & 0xffff) || (!in && asked > PACKET)) {
        io_put(BUFFER_CONTROL(ANSWER), STALL);
        io_put(BUFFER_CONTROL(REQUEST), STALL);
        io_put(EP_STALL_ARM, BIT(ANSWER) | BIT(REQUEST));
        return;
    }
    control.then_empty = control.left < asked;
    control.left = least(control.left, asked);
    control.takes = !in && asked;
    if (control.takes) {
        control.coding = what == 0x2120;
        give(REQUEST, PACKET);
        return;
    }
    answer();
    /* Data and what the computer says about them share a buffer. The second is empty. */
    if (in)
        give(REQUEST, 0);
}

/* -------------------------------------------------------------- interrupt */

static void bus_reset(void) {
    configure(0);
    take_back(ANSWER);
    take_back(REQUEST);
    io_put(BUFF_STATUS, BIT(ANSWER) | BIT(REQUEST));
    io_put(ADDR_ENDP, 0);
    control.takes = control.then_empty = false;
    control.left = control.address = 0;
}

/* The computer has fetched a packet of an answer. */
static void answered(void) {
    odd ^= BIT(ANSWER);
    if (control.address) {
        io_put(ADDR_ENDP, control.address);
        control.address = 0;
    }
    if (control.left || control.then_empty) {
        control.then_empty = control.left ? control.then_empty : false;
        answer();
    }
}

/* It has sent data for its request, or has understood the answer. */
static void requested(void) {
    if (!control.takes)
        return;
    uint32_t n = least(io_get(BUFFER_CONTROL(REQUEST)) & LENGTH, sizeof line_coding);
    for (uint32_t i = 0; control.coding && i < n; i++)
        line_coding[i] = (uint8_t)(io_get(SHARED(buffer[REQUEST] + i / 4 * 4)) >> 8 * (i % 4));
    control.takes = false;
    answer();
}

void USBCTRL_IRQ_IRQHandler(void);
void USBCTRL_IRQ_IRQHandler(void) {
    /* Packets that have ended come before the request or the reset behind them. */
    uint32_t why = io_get(SIE_STATUS), ended = io_get(BUFF_STATUS) & (BIT(ANSWER) | BIT(REQUEST));
    io_put(BUFF_STATUS, ended);
    if (ended & BIT(ANSWER))
        answered();
    if (ended & BIT(REQUEST))
        requested();
    sent();
    received();
    if (why & BUS_RESET) {
        io_put(SIE_STATUS, BUS_RESET);
        bus_reset();
        tried = true;
        quiet_from = hal_millis();
    }
    if (io_get(INTS) & INT_DEV_SUSPEND) {
        io_put(SIE_STATUS, SUSPENDED); /* ends the interrupt; the bit itself follows the bus */
        quiet_from = hal_millis();
    }
    if (why & SETUP_REC) {
        io_put(SIE_STATUS, SETUP_REC); /* first: if another one comes it is read next time */
        begin_request();
    }
    send_more();
    receive_more();
}

/* -------------------------------------------------------- for the program */

static void wake_interrupt(void) {
    io_barrier();
    io_put(NVIC_ISPR(IRQ_USBCTRL), BIT(IRQ_USBCTRL));
}

void hal_usb_init(hal_usb port) {
    (void)port;
    to_host.head = to_host.tail = from_host.head = from_host.tail = 0;
    going = odd = halted = 0;
    last_was_full = sending = receiving = open = deaf = tried = false;
    chip = chip_number(); /* now, for an RP2040 asks its flash */
    io_set(RESETS_RESET, BIT(RESET_USBCTRL));
    block_on(RESET_USBCTRL);
    for (uint32_t at = 0; at < 0x100; at += 4)
        io_put(SHARED(at), 0);
    io_put(USB_MUXING, TO_PHY | SOFTCON);
    io_put(USB_PWR, VBUS_DETECT | VBUS_DETECT_OVERRIDE_EN); /* no pin looks after it */
    io_put(MAIN_CTRL, CONTROLLER_EN);                       /* and the pins let go of the state that they had */
    io_put(INTE, INT_BUFF_STATUS | INT_BUS_RESET | INT_DEV_SUSPEND | INT_SETUP_REQ);
    irq_enable(IRQ_USBCTRL, FIRST_BUSES);
    io_put(SIE_CTRL, EP0_INT_1BUF | PULLUP_EN);
}

bool hal_usb_given_up(hal_usb port) {
    (void)port;
    uint32_t old = io_irq_off(), now = io_get(SIE_STATUS);
    /* A shorted wire keeps both low, as a reset does, but none lasts so long. That is no sleep for this chip. */
    bool alone = tried && (now & SUSPENDED || !(now & LINE_STATE)) && hal_millis() - quiet_from > GIVEN_UP_MS;
    io_irq_restore(old);
    return alone;
}

void hal_usb_replug(hal_usb port) {
    (void)port;
    io_clear(SIE_CTRL, PULLUP_EN); /* by which the computer sees the device */
    tried = false;
    hal_delay_us(10000);
    io_set(SIE_CTRL, PULLUP_EN);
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

/* A computer begins a frame every millisecond; 3 ms without one suspend the device. */
bool hal_usb_connected(hal_usb port) {
    (void)port;
    return open && !(io_get(SIE_STATUS) & SUSPENDED);
}
