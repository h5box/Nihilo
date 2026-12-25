/* usb.c - the USB port (TRM chapter 30): a device of fixed function that is a serial port to a
 * computer. Its other half, a JTAG adapter, is in the descriptors and does nothing.
 *
 * The hardware answers the computer by itself. What it says about itself is not in the manual; the
 * descriptors are those that `lsusb -v` shows of a real one (https://github.com/espressif/esp-at/issues/615).
 * The number in its name is the address that the factory writes into each chip; here it is made up. */

/* Offsets / 4 */
enum {
    USB_EP1,
    USB_EP1_CONF,
    USB_RAW,
    USB_ST,
    USB_ENA,
    USB_CLR,
    USB_CONF0,
    USB_FRAME = 0x24 / 4,
};
#define USB_WR_DONE BIT(0)
#define USB_IN_FREE BIT(1)
#define USB_OUT_THERE BIT(2)
#define USB_PULLS_SET BIT(8) /* the bits 9 to 12 count */
#define USB_PULLS (15u << 9)
#define USB_DP_UP BIT(9)
#define USB_PADS BIT(14)
/* Interrupts */
#define USB_SOF BIT(1)
#define USB_OUT_CAME BIT(2)
#define USB_IN_EMPTY BIT(3)
#define USB_IN_ASKED BIT(8)
#define USB_BUS_RESET BIT(9)
#define USB_OUT_NOTHING BIT(10)
#define USB_INTS 0xfff

static const reg usb_regs[] = {
    {USB_EP1, 1, SHOWN, 0, 0xff, "USB_SERIAL_JTAG_EP1_REG"},
    {USB_EP1_CONF, 1, SHOWN, 0, USB_WR_DONE, "USB_SERIAL_JTAG_EP1_CONF_REG"},
    {USB_RAW, 1, PLAIN, USB_IN_EMPTY, 0, "USB_SERIAL_JTAG_INT_RAW_REG"},
    {USB_ST, 1, SHOWN, 0, 0, "USB_SERIAL_JTAG_INT_ST_REG"},
    {USB_ENA, 1, PLAIN, 0, USB_SOF | USB_OUT_CAME | USB_IN_EMPTY | USB_IN_ASKED | USB_BUS_RESET | USB_OUT_NOTHING,
     "USB_SERIAL_JTAG_INT_ENA_REG"},
    {USB_CLR, 1, ACTS, 0, USB_INTS, "USB_SERIAL_JTAG_INT_CLR_REG"},
    {USB_CONF0, 1, PLAIN, USB_DP_UP | USB_PADS, USB_PULLS_SET | USB_PULLS | USB_PADS, "USB_SERIAL_JTAG_CONF0_REG"},
    {USB_FRAME, 1, PLAIN, 0, 0, "USB_SERIAL_JTAG_FRAM_NUM_REG"},
};

enum { DM_PAD = 18, DP_PAD = 19 };
enum { EP_CONTROL, EP_SERIAL, EP_JTAG_OUT, EP_NOTIFY = 2, EP_JTAG_IN = 3 };

static bool pad_of_usb(const chip *c, int pad) {
    return (pad == DM_PAD || pad == DP_PAD) && c->usb[USB_CONF0] & USB_PADS;
}

static void usb_irqs(chip *c) {
    source(c, SOURCE_USB, c->usb[USB_RAW] & c->usb[USB_ENA]);
}
static void usb_tells(chip *c, uint32_t what) {
    c->usb[USB_RAW] |= what;
    usb_irqs(c);
}

/* ------------------------------------------------------------ on the wires */

/* What the computer has agreed with the device is forgotten. */
static void usb_forget(chip *c) {
    usb_port *u = &c->port;
    u->address = u->next_address = 0;
    u->configured = false;
    u->token = 0;
    u->toggle_in = u->toggle_out = false;
    u->control = CONTROL_IDLE;
}

/* The pull-up at D+ tells the computer that somebody is there. */
static void usb_wires(nh_part *p, chip *c) {
    uint32_t conf = c->usb[USB_CONF0];
    /* A real one with its pads off, USB_PADS, stayed there for the computer, which got no answers: docs/TRUTH.md. */
    bool attached = c->enabled && conf & USB_DP_UP, pulls = attached;
    if (pulls != c->port.pulls)
        nh_tune(p, ELEM_USB_PULL_CLOSED, pulls);
    c->port.pulls = pulls;
    if (attached == c->port.attached)
        return;
    c->port.attached = attached;
    static const int pins[4] = {PIN_IO19, PIN_IO18, NH_NOWHERE, NH_NOWHERE};
    nh_attach(p, USB_PORT, attached ? NH_USBFS : NH_NO_PORT, pins);
    usb_forget(c);
    wait_for(c, WAIT_USB, NEVER);
}

/* USB 2.0, 7.1.7.5: both wires low for 2.5 us are a reset. */
static void usb_line(chip *c) {
    bool low = c->port.attached && !(c->raw & (BIT(DM_PAD) | BIT(DP_PAD)));
    wait_for(c, WAIT_USB, low ? c->now + 2500 * NH_NS : NEVER);
}
static void usb_due(chip *c) {
    usb_forget(c);
    usb_tells(c, USB_BUS_RESET);
}

static void usb_says(nh_part *p, uint32_t id, const uint8_t *data, int length) {
    nh_msg m = {.id = id, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)length};
    if (length)
        memcpy(m.data, data, (size_t)length);
    nh_send(p, USB_PORT, &m);
}

/* ----------------------------------------------------- the control endpoint */

/* clang-format off */
static const uint8_t device_descriptor[] = {
    18, 1, 0x00, 0x02, 0xef, 2, 1, 64, 0x3a, 0x30, 0x01, 0x10, 0x01, 0x01, 1, 2, 3, 1,
};
static const uint8_t config_descriptor[] = {
    9, 2, 98, 0, 3, 1, 0, 0xc0, 250,
    8, 11, 0, 2, 2, 2, 0, 0,              /* the interfaces 0 and 1 belong together */
    9, 4, 0, 0, 1, 2, 2, 0, 0,            /* CDC, abstract control model */
    5, 0x24, 0, 0x10, 0x01,
    4, 0x24, 2, 2,
    5, 0x24, 6, 0, 1,
    5, 0x24, 1, 3, 1,
    7, 5, 0x80 | EP_NOTIFY, 3, 64, 0, 1,
    9, 4, 1, 0, 2, 10, 2, 0, 0,           /* its data */
    7, 5, EP_SERIAL, 2, 64, 0, 1,
    7, 5, 0x80 | EP_SERIAL, 2, 64, 0, 1,
    9, 4, 2, 0, 2, 0xff, 0xff, 1, 0,      /* JTAG */
    7, 5, EP_JTAG_OUT, 2, 64, 0, 1,
    7, 5, 0x80 | EP_JTAG_IN, 2, 64, 0, 1,
};
/* clang-format on */
_Static_assert(sizeof config_descriptor == 98, "the length in it");

static void usb_reply(usb_port *u, const uint8_t *from, size_t n) {
    memcpy(u->reply, from, n);
    u->reply_count = (uint8_t)n;
}

static bool string_descriptor(nh_part *p, usb_port *u, int index) {
    char number[] = "02:00:00:00:00:00";
    const char *text = index == 1 ? "Espressif" : index == 2 ? "USB JTAG/serial debug unit" : number;
    number[15] = "0123456789ABCDEF"[nh_node(p) >> 4 & 15];
    number[16] = "0123456789ABCDEF"[nh_node(p) & 15];
    if (index > 3)
        return false;
    uint8_t out[sizeof u->reply] = {4, 3, 0x09, 0x04}; /* index 0: in English */
    for (int i = 0; index && text[i]; i++) {
        out[2 + 2 * i] = (uint8_t)text[i];
        out[3 + 2 * i] = 0;
        out[0] = (uint8_t)(4 + 2 * i);
    }
    usb_reply(u, out, out[0]);
    return true;
}

static bool descriptor(nh_part *p, usb_port *u, int kind, int index) {
    if (kind == 1)
        usb_reply(u, device_descriptor, sizeof device_descriptor);
    else if (kind == 2 && !index)
        usb_reply(u, config_descriptor, sizeof config_descriptor);
    else
        return kind == 3 && string_descriptor(p, u, index);
    return true;
}

/* TRM tables 30.3-1 and 30.3-2. RTS alone resets the chip when it comes; a real one runs again while RTS
 * still stands. */
static void usb_lines(chip *c, uint32_t value) {
    usb_port *u = &c->port;
    bool dtr = value & 1, rts = value & 2, stood = u->restarts;
    if (!rts)
        u->download = dtr;
    u->restarts = rts && !dtr;
    if (!u->restarts || stood)
        return;
    c->loads = u->download;
    ask_reset(c, RESET_USB_UART);
}

/* False: there is no such request, and the device stalls. */
static bool usb_request(nh_part *p, chip *c, const uint8_t *s) {
    static const uint8_t line_coding[] = {0x80, 0x25, 0, 0, 0, 0, 8}; /* 9600 8N1, whatever was set */
    static const uint8_t nothing[2] = {0, 0};
    usb_port *u = &c->port;
    uint32_t value = s[2] | (uint32_t)s[3] << 8;
    uint8_t configured = u->configured;
    u->reply_count = 0;
    switch (s[0] << 8 | s[1]) {
    case 0x8000: /* GET_STATUS */
    case 0x8100:
    case 0x8200:
        usb_reply(u, nothing, 2);
        return true;
    case 0x0201: /* CLEAR_FEATURE of an endpoint starts it anew */
        if ((s[4] & 15) == EP_SERIAL)
            *(s[4] & 0x80 ? &u->toggle_in : &u->toggle_out) = false;
        return true;
    case 0x0005: /* SET_ADDRESS, which counts after its status */
        u->next_address = value & 0x7f;
        return true;
    case 0x8006:
        return descriptor(p, u, s[3], s[2]);
    case 0x8008: /* GET_CONFIGURATION */
        usb_reply(u, &configured, 1);
        return true;
    case 0x0009: /* SET_CONFIGURATION */
        if (value > 1)
            return false;
        u->configured = value;
        u->toggle_in = u->toggle_out = false;
        return true;
    case 0x010b: /* SET_INTERFACE: each has one setting */
        return !value;
    case 0x2120: /* SET_LINE_CODING */
    case 0x2123: /* SEND_BREAK */
        return true;
    case 0xa121:
        usb_reply(u, line_coding, sizeof line_coding);
        return true;
    case 0x2122:
        usb_lines(c, value);
        return true;
    default:
        return false;
    }
}

static void usb_setup(nh_part *p, chip *c, const nh_msg *m) {
    usb_port *u = &c->port;
    if (m->length != 8)
        return;
    usb_says(p, NH_USB_ACK, NULL, 0);
    uint32_t asked = m->data[6] | (uint32_t)m->data[7] << 8;
    bool in = m->data[0] & 0x80;
    u->next_address = u->address;
    u->reply_at = 0;
    u->toggle_control = true;
    if (!usb_request(p, c, m->data)) {
        u->control = CONTROL_STALLS;
        return;
    }
    if (u->reply_count > asked)
        u->reply_count = (uint8_t)asked;
    u->control = in && asked ? CONTROL_SENDS : asked ? CONTROL_TAKES : CONTROL_AGREES;
}

/* -------------------------------------------------------------- transactions */

static void usb_in(nh_part *p, chip *c) {
    usb_port *u = &c->port;
    if (u->endpoint == EP_CONTROL && u->control == CONTROL_SENDS) {
        int left = u->reply_count - u->reply_at;
        u->sent = (uint8_t)(left > 64 ? 64 : left);
        usb_says(p, u->toggle_control ? NH_USB_DATA1 : NH_USB_DATA0, u->reply + u->reply_at, u->sent);
        return;
    }
    if (u->endpoint == EP_CONTROL && u->control == CONTROL_AGREES) {
        usb_says(p, NH_USB_DATA1, NULL, 0);
        return;
    }
    if (u->endpoint == EP_SERIAL) {
        usb_tells(c, USB_IN_ASKED);
        if (u->in_ready) {
            usb_says(p, u->toggle_in ? NH_USB_DATA1 : NH_USB_DATA0, u->in, u->in_count);
            return;
        }
    }
    u->token = 0;
    bool stalls = u->endpoint > EP_JTAG_IN || (u->endpoint == EP_CONTROL && u->control == CONTROL_STALLS);
    usb_says(p, stalls ? NH_USB_STALL : NH_USB_NAK, NULL, 0);
}

/* The computer has what it was sent last. */
static void usb_taken(chip *c) {
    usb_port *u = &c->port;
    if (u->endpoint == EP_SERIAL) {
        u->toggle_in = !u->toggle_in;
        u->in_ready = false;
        u->in_count = 0;
        usb_tells(c, USB_IN_EMPTY);
    } else if (u->control == CONTROL_SENDS) {
        u->reply_at += u->sent;
        u->toggle_control = !u->toggle_control;
    } else if (u->control == CONTROL_AGREES) {
        u->address = u->next_address;
        u->control = CONTROL_IDLE;
    }
}

static void usb_out(nh_part *p, chip *c, const nh_msg *m) {
    usb_port *u = &c->port;
    bool odd = (m->id & 0xff) == NH_USB_DATA1;
    if (u->endpoint == EP_CONTROL) {
        /* The status after what was asked for, or data that change nothing here */
        u->control = u->control == CONTROL_TAKES ? CONTROL_AGREES : CONTROL_IDLE;
        usb_says(p, NH_USB_ACK, NULL, 0);
        return;
    }
    if (u->endpoint != EP_SERIAL) {
        refuse(p, "JTAG over USB");
        usb_says(p, NH_USB_NAK, NULL, 0);
        return;
    }
    /* What it has already was acknowledged in vain. */
    if (odd != u->toggle_out) {
        usb_says(p, NH_USB_ACK, NULL, 0);
        return;
    }
    if (u->out_count) {
        usb_says(p, NH_USB_NAK, NULL, 0);
        return;
    }
    usb_says(p, NH_USB_ACK, NULL, 0);
    u->toggle_out = !u->toggle_out;
    memcpy(u->out, m->data, m->length);
    u->out_first = 0;
    u->out_count = m->length;
    usb_tells(c, m->length ? USB_OUT_CAME : USB_OUT_NOTHING);
}

static void usb_heard(nh_part *p, chip *c, const nh_msg *m) {
    usb_port *u = &c->port;
    uint32_t pid = m->id & 0xff, token = m->id >> 8;
    if (m->flags & NH_BAD || c->dozes || !(c->usb[USB_CONF0] & USB_PADS)) {
        u->token = 0;
        return;
    }
    switch (pid) {
    case NH_USB_SOF:
        c->usb[USB_FRAME] = token & 0x7ff;
        usb_tells(c, USB_SOF);
        /* TRM 30.4. A program is slow in its first microseconds, but not for two frames. */
        c->port.slow = c->boot == RUNNING && apb_period(c) > 25000 ? c->port.slow + 1 : 0;
        if (c->port.slow == 2)
            nh_note(p, "the USB port is used with an APB_CLK below 40 MHz, which not every computer bears");
        break;
    case NH_USB_OUT:
    case NH_USB_IN:
    case NH_USB_SETUP:
        u->endpoint = token >> 7 & 15;
        u->token = (token & 0x7f) == u->address && (u->configured || !u->endpoint) ? (uint8_t)pid : 0;
        if (u->token == NH_USB_IN)
            usb_in(p, c);
        break;
    case NH_USB_DATA0:
    case NH_USB_DATA1:
        if (u->token == NH_USB_SETUP)
            usb_setup(p, c, m);
        else if (u->token == NH_USB_OUT)
            usb_out(p, c, m);
        u->token = 0;
        break;
    case NH_USB_ACK:
        if (u->token == NH_USB_IN)
            usb_taken(c);
        u->token = 0;
        break;
    }
}

/* ----------------------------------------------------------- the registers */

static uint32_t usb_reads(nh_part *p, chip *c, uint32_t at) {
    usb_port *u = &c->port;
    if (at == USB_ST)
        return c->usb[USB_RAW] & c->usb[USB_ENA];
    if (at == USB_EP1_CONF)
        return (u->in_ready ? 0 : USB_IN_FREE) | (u->out_count ? USB_OUT_THERE : 0);
    if (!u->out_count) {
        nh_fault(p, "USB_SERIAL_JTAG_EP1_REG is read while no byte is there");
        return 0;
    }
    u->out_count--;
    return u->out[u->out_first++];
}

/* The computer may fetch what has been written. */
static void usb_ready(chip *c) {
    if (!c->port.in_ready)
        c->port.ready_since = c->now;
    c->port.in_ready = true;
}

static void usb_wrote(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    usb_port *u = &c->port;
    if (at == USB_EP1) {
        if (u->in_ready) {
            nh_fault(p, "a byte for the USB port is lost: the computer has not fetched the last ones yet");
            return;
        }
        u->in[u->in_count++] = (uint8_t)value;
        if (u->in_count == sizeof u->in)
            usb_ready(c);
    } else if (at == USB_EP1_CONF) {
        if (value & USB_WR_DONE)
            usb_ready(c);
    } else if (at == USB_CLR) {
        c->usb[USB_RAW] &= ~value;
    } else if (at == USB_CONF0) {
        usb_wires(p, c);
    }
    usb_irqs(c);
}

/* Of the unit, not by the computer */
static void usb_reset(nh_part *p, chip *c) {
    c->port.in_ready = c->port.restarts = c->port.download = false;
    c->port.in_count = c->port.out_count = 0;
    usb_forget(c);
    usb_wires(p, c);
    usb_irqs(c);
}
