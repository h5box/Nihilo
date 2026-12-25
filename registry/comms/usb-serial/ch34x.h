/* The bridges of WCH from USB to a serial line, as the serial port that their descriptors call
 * them: a device of the class CDC-ACM, which every system drives without help. The file of each chip
 * says how it differs and includes this one.
 *
 *   PRODUCT, RELEASE   idProduct and bcdDevice
 *   PIN_TNOW           high while it sends, if that pin always does this
 *   TNOW_BY_DTR        with a resistor to ground at DTR this pin does it
 *   PIN_SUSPEND, PIN_NSUSPEND, PIN_RST where there are such pins
 *
 * The manuals say nothing of the descriptors. The one of the device is what FreeBSD shows of real
 * ones (https://bugs.freebsd.org/bugzilla/show_bug.cgi?id=272803 for the CH343, the list freebsd-usb of
 * September 2022 for the CH9102). That endpoint 2 is the one for data and takes 32 bytes, as that of
 * the older CH340, is an assumption, and so are the sizes of the buffers.
 *
 * Left out: what only the driver of the maker asks for, such as flow control by CTS and RTS, OUT1
 * and the EEPROM; the inputs CTS, DSR, RI and DCD, of which the computer hears nothing; the error of
 * its clock, up to 1.6 %; mark and space parity. */
#include <string.h>

#include "nh_model.h"

#define LOOK NH_MS               /* how often the supplies are looked at */
#define WAKING (15 * NH_MS)      /* reset, typical */
#define QUIET_BUS (5 * NH_MS)    /* then it is suspended, typical */
#define BUS_RESET (2500 * NH_NS) /* USB 2.0, 7.1.7.5 */
enum { PACKET = 32, CONTROL_PACKET = 8, ROOM = 512, SERIAL = 2, NOTICES = 3 };

typedef enum { IDLE, SENDS, TAKES, AGREES, STALLS } control;

typedef struct ring {
    uint8_t bytes[ROOM];
    uint16_t first, count;
} ring;

typedef struct bridge {
    nh_time ready_at, look_at, reset_at, heard_at;
    bool ready, attached, suspended;
    bool tnow; /* DTR has become the output that is high while it sends */

    uint8_t address, next_address, configured;
    uint32_t token;
    uint8_t endpoint, request;
    control control;
    bool toggle_control, toggle_in, toggle_out;
    uint8_t reply[80], reply_count, reply_at, sent;

    uint8_t coding[7];
    uint8_t lines; /* bit 0 DTR, bit 1 RTS */
    uint8_t in[PACKET], in_count;
    bool in_ready;
    ring to_line, to_computer;
    uint8_t on_line; /* characters given to the runtime */
    bool told_lost, told_bad, told_vbus;
} bridge;

static void push(ring *r, uint8_t byte) {
    r->bytes[(r->first + r->count++) % ROOM] = byte;
}
static uint8_t pop(ring *r) {
    uint8_t byte = r->bytes[r->first];
    r->first = (uint16_t)((r->first + 1) % ROOM);
    r->count--;
    return byte;
}

/* --------------------------------------------------------------- the pins */

static void show(nh_part *p, bridge *b) {
    bool up = b->ready;
    bool sends = b->on_line || b->to_line.count;
    nh_drive(p, PIN_ACT, !up ? NH_Z : b->configured && !b->suspended ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_RTS, !up ? NH_Z : b->lines & 2 ? NH_LOW : NH_HIGH);
    bool dtr = b->tnow ? sends : !(b->lines & 1);
    nh_drive(p, PIN_DTR, !up ? NH_Z : dtr ? NH_HIGH : NH_LOW);
#ifdef PIN_TNOW
    nh_drive(p, PIN_TNOW, !up ? NH_Z : sends ? NH_HIGH : NH_LOW);
#endif
#ifdef PIN_SUSPEND
    nh_drive(p, PIN_SUSPEND, !up ? NH_Z : b->suspended ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_NSUSPEND, !up ? NH_Z : b->suspended ? NH_LOW : NH_HIGH);
#endif
    nh_load(p, PIN_VDD5, b->suspended ? nh_param(p, PARAM_ASLEEP) : nh_param(p, PARAM_AWAKE));
}

/* ------------------------------------------------------- the serial line */

static nh_msg character(const bridge *b, uint8_t byte) {
    uint32_t baud =
        b->coding[0] | (uint32_t)b->coding[1] << 8 | (uint32_t)b->coding[2] << 16 | (uint32_t)b->coding[3] << 24;
    nh_msg m = nh_character(byte, (uint32_t)(1e12 / baud + 0.5));
    m.bits = b->coding[6];
    m.flags = (uint8_t)((b->coding[4] ? NH_STOP2 : 0) | (b->coding[5] == 1 ? NH_ODD : b->coding[5] == 2 ? NH_EVEN : 0));
    return m;
}

static void send_on(nh_part *p, bridge *b) {
    while (b->to_line.count && nh_can_send(p, PORT_UART)) {
        nh_msg m = character(b, pop(&b->to_line));
        b->on_line++;
        nh_send(p, PORT_UART, &m);
    }
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    bridge *b = state;
    (void)m, (void)good;
    if (port != PORT_UART)
        return;
    b->on_line--;
    send_on(p, b);
    if (!b->on_line)
        show(p, b);
}

static void from_line(nh_part *p, bridge *b, const nh_msg *m) {
    if (!b->ready)
        return;
    if (m->flags & NH_BAD && !b->told_bad) {
        nh_note(p, "a character on RXD makes no sense at the rate that the computer has chosen");
        b->told_bad = true;
    }
    if (b->to_computer.count == ROOM) {
        if (!b->told_lost)
            nh_note(p, "the computer does not fetch what comes at RXD: bytes are lost");
        b->told_lost = true;
        return;
    }
    push(&b->to_computer, m->data[0]);
}

/* False: a setting that the chip does not have. */
static bool set_line(nh_part *p, bridge *b, const uint8_t *c) {
    uint32_t baud = c[0] | (uint32_t)c[1] << 8 | (uint32_t)c[2] << 16 | (uint32_t)c[3] << 24;
    if (baud < 50 || baud > (uint32_t)nh_param(p, PARAM_FASTEST) || c[4] > 2 || c[5] > 4 || c[6] < 5 || c[6] > 8) {
        nh_note(p, "the computer asks for a line of %u baud with %u bits, which this chip has not", (unsigned)baud,
                c[6]);
        return false;
    }
    if (c[5] > 2)
        nh_fault(p, "mark and space parity are not simulated");
    memcpy(b->coding, c, sizeof b->coding);
    nh_msg as = character(b, 0);
    nh_listen(p, PORT_UART, &as);
    b->told_bad = false;
    return true;
}

/* -------------------------------------------------------------------- USB */

/* clang-format off */
static const uint8_t device[] = {
    18, 1, 0x10, 0x01, 2, 0, 0, CONTROL_PACKET, 0x86, 0x1a, PRODUCT & 0xff, PRODUCT >> 8,
    RELEASE & 0xff, RELEASE >> 8, 0, 2, 3, 1,
};
static const uint8_t configuration[] = {
    9, 2, 67, 0, 2, 1, 0, 0x80, 50,
    9, 4, 0, 0, 1, 2, 2, 1, 0,          /* CDC, abstract control model */
    5, 0x24, 0, 0x10, 0x01,
    5, 0x24, 1, 0, 1,
    4, 0x24, 2, 2,
    5, 0x24, 6, 0, 1,
    7, 5, 0x80 | NOTICES, 3, 16, 0, 1,
    9, 4, 1, 0, 2, 10, 0, 0, 0,         /* its data */
    7, 5, SERIAL, 2, PACKET, 0, 0,
    7, 5, 0x80 | SERIAL, 2, PACKET, 0, 0,
};
/* clang-format on */
_Static_assert(sizeof configuration == 67, "the length in it");

static void reply(bridge *b, const uint8_t *from, size_t n) {
    memcpy(b->reply, from, n);
    b->reply_count = (uint8_t)n;
}

static bool text(nh_part *p, bridge *b, int index) {
    char number[] = "5000000000"; /* made up; each chip has its own */
    number[9] = (char)('0' + nh_node(p) % 10);
    number[8] = (char)('0' + nh_node(p) / 10 % 10);
    const char *t = index == 2 ? "USB Single Serial" : number;
    uint8_t out[2 + 2 * sizeof "USB Single Serial"] = {4, 3, 0x09, 0x04}; /* index 0: in English */
    if (index == 1 || index > 3)
        return false;
    for (int i = 0; index && t[i]; i++) {
        out[2 + 2 * i] = (uint8_t)t[i];
        out[3 + 2 * i] = 0;
        out[0] = (uint8_t)(4 + 2 * i);
    }
    reply(b, out, out[0]);
    return true;
}

static bool describe(nh_part *p, bridge *b, int kind, int index) {
    if (kind == 1)
        reply(b, device, sizeof device);
    else if (kind == 2 && !index)
        reply(b, configuration, sizeof configuration);
    else
        return kind == 3 && text(p, b, index);
    return true;
}

static void forget(bridge *b) {
    b->address = b->next_address = b->configured = 0;
    b->token = 0;
    b->control = IDLE;
    b->toggle_in = b->toggle_out = false;
    b->in_ready = false;
}

/* False: there is no such request, and the device stalls. */
static bool requested(nh_part *p, bridge *b, const uint8_t *s) {
    static const uint8_t nothing[2] = {0, 0};
    b->reply_count = 0;
    b->request = s[1];
    switch (s[0] << 8 | s[1]) {
    case 0x8000: /* GET_STATUS */
    case 0x8100:
    case 0x8200:
        reply(b, nothing, 2);
        return true;
    case 0x0201: /* CLEAR_FEATURE of an endpoint starts it anew */
        if ((s[4] & 15) == SERIAL)
            *(s[4] & 0x80 ? &b->toggle_in : &b->toggle_out) = false;
        return true;
    case 0x0005: /* SET_ADDRESS, which counts after its status */
        b->next_address = s[2] & 0x7f;
        return true;
    case 0x8006:
        return describe(p, b, s[3], s[2]);
    case 0x8008: /* GET_CONFIGURATION */
        reply(b, &b->configured, 1);
        return true;
    case 0x0009: /* SET_CONFIGURATION */
        if (s[2] > 1)
            return false;
        b->configured = s[2];
        b->toggle_in = b->toggle_out = false;
        show(p, b);
        return true;
    case 0x010b: /* SET_INTERFACE: each has one setting */
        return !s[2];
    case 0x2120: /* SET_LINE_CODING */
        return s[6] == sizeof b->coding;
    case 0xa121:
        reply(b, b->coding, sizeof b->coding);
        return true;
    case 0x2122: /* SET_CONTROL_LINE_STATE */
        b->lines = s[2] & 3;
        show(p, b);
        return true;
    default:
        return false;
    }
}

static void says(nh_part *p, uint32_t id, const uint8_t *data, int length) {
    nh_msg m = {.id = id, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)length};
    if (length)
        memcpy(m.data, data, (size_t)length);
    nh_send(p, PORT_USB, &m);
}

static void setup(nh_part *p, bridge *b, const nh_msg *m) {
    if (m->length != 8)
        return;
    says(p, NH_USB_ACK, NULL, 0);
    unsigned asked = m->data[6] | (unsigned)m->data[7] << 8;
    bool in = m->data[0] & 0x80;
    b->next_address = b->address;
    b->reply_at = 0;
    b->toggle_control = true;
    if (!requested(p, b, m->data)) {
        b->control = STALLS;
        return;
    }
    if (b->reply_count > asked)
        b->reply_count = (uint8_t)asked;
    b->control = in && asked ? SENDS : asked ? TAKES : AGREES;
}

static void asked_for_data(nh_part *p, bridge *b) {
    if (b->endpoint == 0 && b->control == SENDS) {
        int left = b->reply_count - b->reply_at;
        b->sent = (uint8_t)(left > CONTROL_PACKET ? CONTROL_PACKET : left);
        says(p, b->toggle_control ? NH_USB_DATA1 : NH_USB_DATA0, b->reply + b->reply_at, b->sent);
        return;
    }
    if (b->endpoint == 0 && b->control == AGREES) {
        says(p, NH_USB_DATA1, NULL, 0);
        return;
    }
    if (b->endpoint == SERIAL && !b->in_ready && b->to_computer.count) {
        b->in_count = 0;
        while (b->to_computer.count && b->in_count < PACKET)
            b->in[b->in_count++] = pop(&b->to_computer);
        b->in_ready = true;
    }
    if (b->endpoint == SERIAL && b->in_ready) {
        says(p, b->toggle_in ? NH_USB_DATA1 : NH_USB_DATA0, b->in, b->in_count);
        return;
    }
    b->token = 0;
    bool stalls = b->endpoint > NOTICES || (b->endpoint == 0 && b->control == STALLS);
    says(p, stalls ? NH_USB_STALL : NH_USB_NAK, NULL, 0);
}

/* The computer has what it was sent last. */
static void taken(bridge *b) {
    if (b->endpoint == SERIAL) {
        b->toggle_in = !b->toggle_in;
        b->in_ready = false;
    } else if (b->control == SENDS) {
        b->reply_at += b->sent;
        b->toggle_control = !b->toggle_control;
    } else if (b->control == AGREES) {
        b->address = b->next_address;
        b->control = IDLE;
    }
}

static void data_came(nh_part *p, bridge *b, const nh_msg *m) {
    bool odd = (m->id & 0xff) == NH_USB_DATA1;
    if (b->endpoint == 0) {
        bool good = b->control != TAKES || b->request != 0x20 || (m->length == 7 && set_line(p, b, m->data));
        b->control = b->control != TAKES ? IDLE : good ? AGREES : STALLS;
        says(p, NH_USB_ACK, NULL, 0);
        return;
    }
    if (b->endpoint != SERIAL) {
        says(p, NH_USB_STALL, NULL, 0);
        return;
    }
    /* What it has already was acknowledged in vain. */
    if (odd != b->toggle_out) {
        says(p, NH_USB_ACK, NULL, 0);
        return;
    }
    if (b->to_line.count + m->length > ROOM) {
        says(p, NH_USB_NAK, NULL, 0);
        return;
    }
    says(p, NH_USB_ACK, NULL, 0);
    b->toggle_out = !b->toggle_out;
    for (int i = 0; i < m->length; i++)
        push(&b->to_line, m->data[i]);
    show(p, b);
    send_on(p, b);
}

static void from_computer(nh_part *p, bridge *b, const nh_msg *m) {
    uint32_t pid = m->id & 0xff, to = m->id >> 8;
    if (m->flags & NH_BAD) {
        b->token = 0;
        return;
    }
    b->heard_at = nh_now(p);
    if (b->suspended) {
        b->suspended = false;
        show(p, b);
    }
    switch (pid) {
    case NH_USB_OUT:
    case NH_USB_IN:
    case NH_USB_SETUP:
        b->endpoint = to >> 7 & 15;
        b->token = (to & 0x7f) == b->address && (b->configured || !b->endpoint) ? pid : 0;
        if (b->token == NH_USB_IN)
            asked_for_data(p, b);
        break;
    case NH_USB_DATA0:
    case NH_USB_DATA1:
        if (b->token == NH_USB_SETUP)
            setup(p, b, m);
        else if (b->token == NH_USB_OUT)
            data_came(p, b, m);
        b->token = 0;
        break;
    case NH_USB_ACK:
        if (b->token == NH_USB_IN)
            taken(b);
        b->token = 0;
        break;
    }
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    bridge *b = state;
    if (port == PORT_UART)
        from_line(p, b, m);
    else if (b->attached)
        from_computer(p, b, m);
}

/* ------------------------------------------------------- supplies and time */

static void plan(nh_part *p, const bridge *b) {
    nh_time next = b->look_at;
    if (b->ready_at < next)
        next = b->ready_at;
    if (b->reset_at < next)
        next = b->reset_at;
    nh_wake_at(p, next);
}

/* The computer sees a device by the resistor at D+. */
static void attach(nh_part *p, bridge *b) {
    bool on = b->ready && nh_level(p, PIN_VBUS);
    if (on == b->attached)
        return;
    b->attached = on;
    nh_tune(p, ELEM_PULL_CLOSED, on);
    forget(b);
    b->suspended = false;
    b->reset_at = NH_NEVER;
    b->heard_at = nh_now(p);
    show(p, b);
}

static void begin(nh_part *p, bridge *b) {
    static const uint8_t usual[7] = {0x80, 0x25, 0, 0, 0, 0, 8}; /* 9600 8N1 */
    b->ready = false;
    b->lines = 0;
    b->tnow = false;
    b->to_line.count = b->to_computer.count = 0;
    nh_pull(p, PIN_DTR, NH_HIGH);
    set_line(p, b, usual);
    nh_drive(p, PIN_TXD, NH_Z);
    attach(p, b);
    show(p, b);
    b->ready_at = nh_now(p) + WAKING;
}

static bool held(nh_part *p) {
#ifdef PIN_RST
    if (!nh_level(p, PIN_RST))
        return true;
#endif
    return nh_volts(p, PIN_VIO) < 1.0 || nh_volts(p, PIN_V3) < 2.7;
}

static void power(nh_part *p, void *state, bool on) {
    bridge *b = state;
    if (!on)
        return;
    static const int PULLED[] = {
        PIN_RXD,    PIN_CTS, PIN_DSR, PIN_DCD, PIN_RI,
#ifdef PIN_RST
        PIN_RST,
#endif
#ifdef PIN_WAKEUP
        PIN_WAKEUP,
#endif
    };
    for (size_t i = 0; i < sizeof PULLED / sizeof PULLED[0]; i++)
        nh_pull(p, PULLED[i], NH_HIGH);
    b->look_at = nh_now(p) + LOOK;
    b->reset_at = NH_NEVER;
    begin(p, b);
    plan(p, b);
}

static void rouse(nh_part *p, bridge *b) {
    b->ready_at = NH_NEVER;
    b->ready = true;
#ifdef TNOW_BY_DTR
    b->tnow = !nh_level(p, PIN_DTR);
#endif
    nh_pull(p, PIN_DTR, NH_Z);
    nh_drive(p, PIN_TXD, NH_HIGH);
    attach(p, b);
    show(p, b);
    if (!nh_level(p, PIN_VBUS) && !b->told_vbus) {
        nh_note(p, "VBUS is low: the chip sleeps until it sees the supply of the USB cable there");
        b->told_vbus = true;
    }
}

static void wake(nh_part *p, void *state) {
    bridge *b = state;
    nh_time now = nh_now(p);
    if (now >= b->look_at) {
        b->look_at = now + LOOK;
        if (held(p)) {
            begin(p, b);
        } else if (b->attached && !b->suspended && now - b->heard_at > QUIET_BUS) {
            b->suspended = true;
            show(p, b);
        }
    }
    if (now >= b->reset_at) {
        b->reset_at = NH_NEVER;
        b->heard_at = now;
        forget(b);
        show(p, b);
    }
    if (now >= b->ready_at)
        rouse(p, b);
    plan(p, b);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bridge *b = state;
    (void)high;
    if (pin == PIN_VBUS) {
        attach(p, b);
    } else if (pin == PIN_DP || pin == PIN_DM) {
        bool low = b->attached && !nh_level(p, PIN_DP) && !nh_level(p, PIN_DM);
        b->reset_at = low ? nh_now(p) + BUS_RESET : NH_NEVER;
    } else {
        return;
    }
    plan(p, b);
}

const nh_model MODEL = {
    .name = "ch34x",
    .state_size = sizeof(bridge),
    .power = power,
    .wake = wake,
    .edge = edge,
    .heard = heard,
    .sent = sent,
};
