/* usb.c - USB as a device of full speed (DS 12.7). The half for hosts, isochronous endpoints, remote wake-up and
 * whatever drives the wires by hand are refused.
 *
 * Between a program and this unit stands its memory: control words for endpoints and their buffers in the first 256
 * bytes, packets behind them. The unit looks there when the host asks, so a write to it does nothing at once. A
 * number `end` is that of the bits in BUFF_STATUS: 2 * endpoint, and 1 more for OUT. */

/* Offsets of registers */
enum {
    USB_ADDR_ENDP = 0x000,
    USB_ADDR_ENDP15 = 0x03c,
    USB_MAIN_CTRL = 0x040,
    USB_SOF_WR = 0x044,
    USB_SOF_RD = 0x048,
    USB_SIE_CTRL = 0x04c,
    USB_SIE_STATUS = 0x050,
    USB_INT_EP_CTRL = 0x054,
    USB_BUFF_STATUS = 0x058,
    USB_SHOULD_HANDLE = 0x05c,
    USB_EP_ABORT = 0x060,
    USB_ABORT_DONE = 0x064,
    USB_STALL_ARM = 0x068,
    USB_NAK_POLL = 0x06c,
    USB_STALL_NAK = 0x070,
    USB_MUXING = 0x074,
    USB_PWR = 0x078,
    USB_DIRECT = 0x07c,
    USB_DIRECT_OVERRIDE = 0x080,
    USB_TRIM = 0x084,
    USB_INTR = 0x08c,
    USB_INTE = 0x090,
    USB_INTF = 0x094,
    USB_INTS = 0x098,
    USB_STAMP_LAST = USB_STAMP_RAW + 0x04,
    USB_SM_STATE = USB_STAMP_RAW + 0x08,
    USB_TX_ERROR = USB_STAMP_RAW + 0x0c,
    USB_RX_ERROR = USB_STAMP_RAW + 0x10,
    USB_WATCHDOG = USB_STAMP_RAW + 0x14,
};
/* MAIN_CTRL */
#define CONTROLLER_EN BIT(0)
#define HOST_NDEVICE BIT(1)
/* SIE_CTRL */
#define SIE_PULLDOWN_EN BIT(15)
#define SIE_PULLUP_EN BIT(16)
#define SIE_RPU_OPT BIT(17)
#define SIE_TRANSCEIVER_PD BIT(18)
#define SIE_EP0_STOPS BIT(19)
#define SIE_EP0 (15u << 28 | BIT(27))
#define SIE_KNOWN (SIE_EP0 | SIE_OTHERS)
/* SIE_STATUS */
#define ST_VBUS BIT(0)
#define ST_SUSPENDED BIT(4)
#define ST_RESUME BIT(11)
#define ST_SHORT BIT(12)
#define ST_CONNECTED BIT(16)
#define ST_SETUP BIT(17)
#define ST_COMPLETE BIT(18)
#define ST_BUS_RESET BIT(19)
#define ST_ENDPOINT_ERROR BIT(23)
#define ST_CRC BIT(24)
#define ST_TIMEOUT BIT(27)
#define ST_ACK BIT(30)
#define ST_SEQUENCE BIT(31)
/* INTR: those that are latched here; the others follow from SIE_STATUS and from lists of endpoints. */
#define INT_COMPLETE BIT(3)
#define INT_BUFFER BIT(4)
#define INT_SEQUENCE BIT(5)
#define INT_TIMEOUT BIT(6)
#define INT_CRC BIT(9)
#define INT_VBUS BIT(11)
#define INT_BUS_RESET BIT(12)
#define INT_CONNECTION BIT(13)
#define INT_SUSPEND BIT(14)
#define INT_RESUME BIT(15)
#define INT_SETUP BIT(16)
#define INT_SOF BIT(17)
#define INT_ABORTED BIT(18)
#define INT_STALL_NAK BIT(19)
#define INT_SHORT BIT(20)
#define INT_ENDPOINT_ERROR BIT(21)
/* An endpoint's control, DS table 1304 */
#define END_ENABLE BIT(31)
#define END_DOUBLE BIT(30)
#define END_EACH BIT(29)
#define END_PAIRS BIT(28)
#define END_TYPE(ctrl) ((ctrl) >> 26 & 3)
#define END_TELLS_STALL BIT(17)
#define END_TELLS_NAK BIT(16)
#define END_PLACE 0xffc0u
/* A half of a buffer control, DS table 1305 */
#define BUF_FULL BIT(15)
#define BUF_LAST BIT(14)
#define BUF_DATA1 BIT(13)
#define BUF_RESELECT BIT(12)
#define BUF_STALL BIT(11)
#define BUF_AVAILABLE BIT(10)
#define BUF_LENGTH 0x3ffu
enum { BUFFER_CONTROLS = 0x80, EP0_BUFFER = 0x100, PACKET_MOST = 64 };
enum { USB_ISOCHRONOUS = 1 };

#define USB_PORT (NH_CHIP_PORT + TALK_USB)

/* USB 2.0, 7.1.19.1: a host begins to answer within 18 bits; the answer itself has 19. */
#define USB_PATIENCE ((nh_time)(18 + 19) * NH_USB_BIT_PS + 100 * NH_NS)

/* ----------------------------------------------------------------- memory */

/* DS 12.7.3.7: it takes bytes and halves too, and knows no addresses that set or clear. */
static bool usb_reaches(nh_part *p, chip *c, uint32_t addr, int bytes, bool write) {
    if (!(addr & 0xf000) && !(addr & (uint32_t)(bytes - 1)))
        return true;
    nh_fault(p,
             addr & 0xf000 ? "there is nothing at 0x%08x: the memory of USB has no addresses that set or clear bits"
                           : "access to 0x%08x in the memory of USB, which is not aligned: a fault on the chip",
             (unsigned)addr);
    nh_cortex_refuses(p, c, addr, write);
    c->replan = true;
    return false;
}
static uint32_t usb_load(nh_part *p, chip *c, uint32_t addr, int bytes) {
    if (!usb_reaches(p, c, addr, bytes, false))
        return 0;
    stays(p, c, NEVER);
    return assemble(c->usb.memory + (addr & 0xfff), bytes);
}
static void usb_store(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes) {
    if (usb_reaches(p, c, addr, bytes, true))
        memcpy(c->usb.memory + (addr & 0xfff), &value, (size_t)bytes);
}

/* The endpoint 0 has no word of its own: DS 12.7.3.7.3. */
static uint32_t end_control(const usb *u, int end) {
    if (end >= 2)
        return assemble(u->memory + 4 * end, 4);
    return END_ENABLE | (u->sie & 7u << 28) | (u->sie >> 31 ? END_TELLS_STALL : 0) |
           (u->sie & BIT(27) ? END_TELLS_NAK : 0) | EP0_BUFFER;
}
static uint8_t *end_half(usb *u, int end) {
    return u->memory + BUFFER_CONTROLS + 4 * end + 2 * (u->second >> end & 1);
}

/* ------------------------------------------------------------- interrupts */

static uint32_t usb_raw(const usb *u) {
    static const uint32_t from[][2] = {
        {ST_COMPLETE, INT_COMPLETE}, {ST_SEQUENCE, INT_SEQUENCE},
        {ST_TIMEOUT, INT_TIMEOUT},   {ST_CRC, INT_CRC},
        {ST_VBUS, INT_VBUS},         {ST_BUS_RESET, INT_BUS_RESET},
        {ST_RESUME, INT_RESUME},     {ST_SETUP, INT_SETUP},
        {ST_SHORT, INT_SHORT},       {ST_ENDPOINT_ERROR, INT_ENDPOINT_ERROR},
    };
    uint32_t raw =
        u->latched | (u->done ? INT_BUFFER : 0) | (u->aborted ? INT_ABORTED : 0) | (u->told ? INT_STALL_NAK : 0);
    for (size_t i = 0; i < sizeof from / sizeof *from; i++)
        raw |= u->status & from[i][0] ? from[i][1] : 0;
    return raw & USB_INTERRUPTS;
}

/* After anything has happened. An endpoint can be taken back once the packet that it has sent is acknowledged or given
 * up. */
static void usb_tell(nh_part *p, chip *c) {
    usb *u = &c->usb;
    uint32_t idle = u->aborting & ~(u->answered ? BIT(u->answered - 1) : 0);
    u->aborted |= idle;
    u->aborting &= ~idle;
    irq_line(p, c, IRQ_USBCTRL, (usb_raw(u) & u->inte) | u->intf);
}

/* ------------------------------------------------------------------ wires */

static void usb_says(nh_part *p, uint32_t pid, const uint8_t *data, uint32_t length) {
    nh_msg m = {.id = pid, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)length};
    if (length)
        memcpy(m.data, data, length);
    nh_send(p, USB_PORT, &m);
}

/* Something is on the bus. LINESTATE_TUNING.DEV_LS_WAKE_FIX: whatever it is, it ends the state of rest. */
static void usb_active(chip *c, bool idle) {
    usb *u = &c->usb;
    if (u->status & ST_SUSPENDED) {
        u->status = (u->status & ~ST_SUSPENDED) | ST_RESUME;
        u->latched |= INT_SUSPEND;
    }
    wait_time(c, WAIT_USB_QUIET, u->attached && idle ? c->now + 3 * NH_MS : NEVER);
}

/* USB 2.0, 7.1.7.6: 3 ms at rest */
static void usb_quiet_due(nh_part *p, chip *c, int n) {
    (void)n;
    c->usb.status |= ST_SUSPENDED;
    c->usb.latched |= INT_SUSPEND;
    usb_tell(p, c);
}

/* The counter of its clock, 21 bits */
static uint32_t usb_stamp(const chip *c) {
    uint64_t period = c->clk.period[CLK_USB];
    return period ? (uint32_t)(uint64_t)((double)c->now * 1000 / (double)period) & 0x1fffff : 0;
}

/* Bit 0 is D+, bit 1 is D-, as in LINE_STATE. */
enum { SE0, IDLE };
static void usb_line(nh_part *p, chip *c) {
    usb *u = &c->usb;
    uint32_t line = (uint32_t)nh_level(p, PIN_USB_DP) | (uint32_t)nh_level(p, PIN_USB_DM) << 1;
    if (line == u->line)
        return;
    u->line = (uint8_t)line;
    if (!u->attached)
        return;
    u->up |= line == IDLE; /* the pull-up has taken effect */
    if (!u->up)
        return;
    usb_active(c, line == IDLE);
    wait_time(c, WAIT_USB_RESET, line == SE0 ? c->now + 2500 * NH_NS : NEVER);
    usb_tell(p, c);
}

/* Both wires low for 2.5 us, USB 2.0, 7.1.7.5. That the unit keeps its address and its endpoints follows from
 * TinyUSB, which clears them itself. */
static void usb_reset_due(nh_part *p, chip *c, int n) {
    (void)n;
    usb *u = &c->usb;
    u->status |= ST_BUS_RESET;
    u->token = 0;
    u->answered = 0;
    wait_time(c, WAIT_USB_ANSWER, NEVER);
    usb_tell(p, c);
}

/* DS 12.7.6, USB_PWR: VBUS is at a pin, or the program says that it is there. */
static bool usb_vbus(const chip *c) {
    enum { DETECT = 1 << 2, OVERRIDE = 1 << 3 };
    return c->usb.pwr & OVERRIDE ? c->usb.pwr & DETECT : signal_in(c, SIG_USB_VBUS);
}

/* Whether the device shows itself. The datasheet does not say what the unit does without VBUS nor what its bit
 * CONNECTED follows; that it stays away then, and that the bit means VBUS and the pull-up, are assumptions, the first
 * one after the examples of the maker, which all say that VBUS is there. */
static void usb_wires(nh_part *p, chip *c) {
    usb *u = &c->usb;
    bool on = block_on(c, B_USBCTRL), vbus = on && usb_vbus(c), isolated = !on || u->main & PHY_ISO;
    bool pulls = !isolated && (u->main & CONTROLLER_EN) && (u->sie & SIE_PULLUP_EN) && !(u->sie & SIE_TRANSCEIVER_PD);
    bool attached = pulls && vbus, was = u->attached;
    if (pulls && !vbus && !u->warned)
        nh_note(p, "USB has its pull-up enabled, but sees no VBUS: neither at a pin (function 10) nor in USB_PWR");
    u->warned = pulls && !vbus;
    /* A latch that is closed holds the values of a reset: down, not up. */
    nh_tune(p, ELEM_USB_PULL_CLOSED, attached && !(u->sie & SIE_RPU_OPT));
    nh_tune(p, ELEM_USB_WEAK_PULL_CLOSED, attached && (u->sie & SIE_RPU_OPT));
    nh_tune(p, ELEM_USB_DP_DOWN_CLOSED, isolated || (u->sie & SIE_PULLDOWN_EN));
    nh_tune(p, ELEM_USB_DM_DOWN_CLOSED, isolated || (u->sie & SIE_PULLDOWN_EN));
    u->status = (u->status & ~(ST_VBUS | ST_CONNECTED)) | (vbus ? ST_VBUS : 0) | (attached ? ST_CONNECTED : 0);
    if (attached != was) {
        u->attached = attached;
        u->latched |= on ? INT_CONNECTION : 0;
        u->status &= ~ST_SUSPENDED;
        u->up = false;
        u->token = u->answered = 0;
        wait_time(c, WAIT_USB_RESET, NEVER);
        wait_time(c, WAIT_USB_ANSWER, NEVER);
        usb_active(c, true);
        quiet_current(p, c);
        u->line = SE0;
    }
    talk_attach(p, c, TALK_USB, attached ? NH_USBFS : NH_NO_PORT, PIN_USB_DP, PIN_USB_DM, NH_NOWHERE);
    usb_line(p, c);
    usb_tell(p, c);
}

/* USB 2.0, 7.1.11: 0.25 %. DS 12.7.3.1 and the erratum RP2350-E12: clk_sys at least a tenth faster than clk_usb.
 * Looked at when there is something to hear: a program may change its clocks in between. */
static void usb_check_clocks(nh_part *p, chip *c) {
    double hertz = hertz_of(c->clk.period[CLK_USB]), core = hertz_of(c->clk.period[CLK_SYS]);
    bool wrong = hertz < 48e6 * 0.9975 || hertz > 48e6 * 1.0025, slow = core < 1.1 * 48e6 * 0.9975;
    if (c->usb.hurried)
        return;
    c->usb.hurried = wrong || slow;
    if (wrong)
        nh_fault(p, "clk_usb is %.2f MHz, but USB needs 48 MHz within 0.25 %% (DS 12.7.3.1)", hertz / 1e6);
    else if (slow)
        nh_fault(p, "clk_sys is %.1f MHz: USB loses events unless that is 10 %% above clk_usb (" USB_SLOW ")",
                 core / 1e6);
}

static void usb_clock(nh_part *p, chip *c, int n) {
    (void)n;
    c->usb.hurried = false;
    if (block_on(c, B_USBCTRL) && !c->usb.attached)
        usb_wires(p, c);
}

/* ----------------------------------------------------------- transactions */

static void usb_refuses(nh_part *p, usb *u, int end, uint32_t pid) {
    if (end_control(u, end) & (pid == NH_USB_NAK ? END_TELLS_NAK : END_TELLS_STALL))
        u->told |= BIT(end);
    usb_says(p, pid, NULL, 0);
}

/* The stage that DS 12.7.3.8.2 calls STATUS: a buffer has been emptied or filled. `stops`: the next packet does not
 * go to the other buffer. */
static void usb_through(usb *u, int end, uint32_t status, bool stops) {
    uint32_t control = end_control(u, end), bit = BIT(end), half = u->second >> end & 1;
    uint16_t word = (uint16_t)status;
    memcpy(end_half(u, end), &word, 2);
    if (status & BUF_LAST)
        u->status |= ST_COMPLETE;
    if (control & END_DOUBLE && !stops)
        u->second ^= bit;
    if (!(control & END_EACH) && !(control & END_PAIRS && half))
        return;
    if (!(u->done & bit)) {
        u->done |= bit;
        u->which = (u->which & ~bit) | half << end;
    } else if (control & END_DOUBLE) {
        u->again |= bit;
    }
}

/* The half of the buffer control that counts, or NULL after a refusal */
static uint8_t *usb_ready(nh_part *p, usb *u, int end) {
    uint32_t control = end_control(u, end), word = assemble(u->memory + BUFFER_CONTROLS + 4 * end, 4);
    if (END_TYPE(control) == USB_ISOCHRONOUS && end >= 2) {
        refuse(p, "an isochronous endpoint of USB");
        return NULL;
    }
    if (u->abort >> end & 1) {
        usb_says(p, NH_USB_NAK, NULL, 0);
        return NULL;
    }
    if (word & BUF_STALL && (end >= 2 || u->stall_arm >> end & 1)) {
        usb_refuses(p, u, end, NH_USB_STALL);
        return NULL;
    }
    if (word & BUF_RESELECT || !(control & END_DOUBLE))
        u->second &= ~BIT(end);
    uint8_t *half = end_half(u, end);
    uint32_t wanted = end & 1 ? BUF_AVAILABLE : BUF_AVAILABLE | BUF_FULL;
    if ((assemble(half, 2) & (BUF_AVAILABLE | BUF_FULL)) != wanted) {
        usb_refuses(p, u, end, NH_USB_NAK);
        return NULL;
    }
    return half;
}

/* Where the packet lies, or 0 if it cannot */
static uint32_t usb_place(nh_part *p, usb *u, int end, uint32_t length) {
    uint32_t at = (end_control(u, end) & END_PLACE) + (u->second >> end & 1 ? PACKET_MOST : 0);
    if (length <= PACKET_MOST && at + length <= USB_MEMORY)
        return at;
    nh_fault(p,
             "the %s endpoint %d of USB has a buffer of %u bytes at 0x%x: packets have up to 64 (USB 2.0, 5.8.3), and "
             "the memory ends at 0x1000",
             end & 1 ? "OUT" : "IN", end / 2, (unsigned)length, (unsigned)at);
    return 0;
}

static void usb_asked(nh_part *p, usb *u, int end) {
    const uint8_t *half = usb_ready(p, u, end);
    if (!half)
        return;
    uint32_t word = assemble(half, 2), length = word & BUF_LENGTH, at = usb_place(p, u, end, length);
    if (!at)
        return;
    u->answered = (uint8_t)(end + 1);
    usb_says(p, word & BUF_DATA1 ? NH_USB_DATA1 : NH_USB_DATA0, u->memory + at, length);
}

static void usb_agreed(usb *u) {
    int end = u->answered - 1;
    u->status |= ST_ACK;
    usb_through(u, end, assemble(end_half(u, end), 2) & (BUF_LAST | BUF_DATA1 | BUF_LENGTH), false);
}

/* The host has not acknowledged what it got. */
static void usb_unheard(usb *u) {
    int n = (u->answered - 1) / 2;
    u->answered = 0;
    u->status |= ST_TIMEOUT | ST_ENDPOINT_ERROR;
    if ((u->tx_error >> 2 * n & 3) != 3)
        u->tx_error += BIT(2 * n);
}
static void usb_answer_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (c->usb.answered)
        usb_unheard(&c->usb);
    usb_tell(p, c);
}
static void usb_sent(chip *c) {
    if (c->usb.answered)
        wait_time(c, WAIT_USB_ANSWER, c->now + USB_PATIENCE);
}

static void usb_given(nh_part *p, usb *u, int end, const nh_msg *m) {
    uint8_t *half = usb_ready(p, u, end);
    if (!half)
        return;
    bool odd = (m->id & 0xff) == NH_USB_DATA1;
    uint32_t word = assemble(half, 2), room = word & BUF_LENGTH, at = usb_place(p, u, end, room);
    if (!at)
        return;
    usb_says(p, NH_USB_ACK, NULL, 0);
    /* It was heard before, but its acknowledge was not. The datasheet has only the error; that the unit acknowledges it
     * again follows from USB 2.0, 8.6.4, and from drivers, none of which does anything about it. */
    if (odd != !!(word & BUF_DATA1)) {
        u->status |= ST_SEQUENCE | ST_ENDPOINT_ERROR;
        u->rx_error |= BIT(end | 1);
        return;
    }
    if (m->length > room)
        nh_fault(p,
                 "%u bytes come to the OUT endpoint %d of USB, whose buffer is made available for %u: the rest is lost",
                 m->length, end / 2, (unsigned)room);
    uint32_t length = m->length < room ? m->length : room;
    memcpy(u->memory + at, m->data, length);
    bool brief = length < room;
    u->status |= brief ? ST_SHORT : 0;
    usb_through(u, end, BUF_FULL | (word & (BUF_LAST | BUF_DATA1)) | length,
                brief && (end >= 2 || u->sie & SIE_EP0_STOPS));
}

static void usb_heard(nh_part *p, chip *c, const nh_msg *m) {
    usb *u = &c->usb;
    uint32_t pid = m->id & 0xff, token = m->id >> 8, was = u->token;
    if (!u->attached)
        return;
    usb_check_clocks(p, c);
    usb_active(c, true);
    u->token = 0;
    if (m->flags & NH_BAD) {
        u->status |= ST_CRC;
        usb_tell(p, c);
        return;
    }
    wait_time(c, WAIT_USB_ANSWER, NEVER);
    if (u->answered && pid != NH_USB_ACK)
        usb_unheard(u);
    int end = (int)(token >> 7 & 15) * 2;
    bool mine = (token & 0x7f) == (u->address & 0x7f);
    switch (pid) {
    case NH_USB_SOF:
        u->frame = token & 0x7ff;
        u->latched |= INT_SOF;
        u->stamp = usb_stamp(c);
        break;
    case NH_USB_IN:
        if (mine && end_control(u, end) & END_ENABLE)
            usb_asked(p, u, end);
        break;
    case NH_USB_OUT:
    case NH_USB_SETUP:
        if (mine && (pid == NH_USB_SETUP ? !end : end_control(u, end + 1) & END_ENABLE)) {
            u->token = (uint8_t)pid;
            u->end = (uint8_t)(end + 1);
        }
        break;
    case NH_USB_DATA0:
    case NH_USB_DATA1:
        if (was == NH_USB_OUT) {
            usb_given(p, u, u->end, m);
        } else if (was == NH_USB_SETUP && pid == NH_USB_DATA1) {
            u->status |= ST_SEQUENCE;
        } else if (was == NH_USB_SETUP && m->length == 8) { /* DS 12.7.3.8.1 */
            memcpy(u->memory, m->data, 8);
            u->stall_arm = 0;
            u->status |= ST_SETUP;
            usb_says(p, NH_USB_ACK, NULL, 0);
        }
        break;
    case NH_USB_ACK:
        if (u->answered)
            usb_agreed(u);
        u->answered = 0;
        break;
    }
    usb_tell(p, c);
}

/* -------------------------------------------------------------- registers */

static uint32_t usb_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    usb *u = &c->usb;
    if (reg == USB_SOF_RD) {
        u->latched &= ~INT_SOF;
        usb_tell(p, c);
        return u->frame;
    }
    if (reg == USB_STAMP_RAW)
        return usb_stamp(c);
    stays(p, c, NEVER);
    switch (reg) {
    case USB_ADDR_ENDP:
        return u->address;
    case USB_MAIN_CTRL:
        return u->main;
    case USB_SIE_CTRL:
        return u->sie;
    case USB_SIE_STATUS:
        return (u->status & USB_STATUS) | (uint32_t)u->line << 2;
    case USB_BUFF_STATUS:
        return u->done;
    case USB_SHOULD_HANDLE:
        return u->which & u->done;
    case USB_EP_ABORT:
        return u->abort;
    case USB_ABORT_DONE:
        return u->aborted;
    case USB_STALL_ARM:
        return u->stall_arm;
    case USB_NAK_POLL:
        return 0x00100010;
    case USB_STALL_NAK:
        return u->told;
    case USB_MUXING:
        return u->muxing;
    case USB_PWR:
        return u->pwr;
    case USB_TRIM:
        return 0x1f1f;
    case USB_TUNING:
        return 0xf8;
    case USB_INTR:
        return usb_raw(u);
    case USB_INTE:
        return u->inte;
    case USB_INTF:
        return u->intf;
    case USB_INTS:
        return (usb_raw(u) & u->inte) | u->intf;
    case USB_STAMP_LAST:
        return u->stamp;
    case USB_TX_ERROR:
        return u->tx_error;
    case USB_RX_ERROR:
        return u->rx_error;
    case USB_INT_EP_CTRL:
        return u->host_ends;
    case USB_SOF_WR:
    case USB_DIRECT:
    case USB_DIRECT_OVERRIDE:
    case USB_WATCHDOG:
        return 0;
    case USB_SM_STATE:
        nh_core_steady(p, 0);
        refuse(p, "SM_STATE of USB");
        return 0;
    }
    return reg <= USB_ADDR_ENDP15 ? 0 : no_register(p, "USBCTRL", reg);
}

/* What a register that cannot be changed here has, and what is said about another value */
static const struct {
    uint32_t reg, value;
    const char *what;
} usb_fixed[] = {
    {USB_SOF_WR, 0, "USB as a host (SOF_WR)"},
    {USB_NAK_POLL, 0x00100010, "USB as a host (NAK_POLL)"},
    {USB_DIRECT, 0, "driving the wires of USB by hand (USBPHY_DIRECT)"},
    {USB_DIRECT_OVERRIDE, 0, "driving the wires of USB by hand (USBPHY_DIRECT_OVERRIDE)"},
    {USB_TRIM, 0x1f1f, "another trim of the pull-down resistors of USB (USBPHY_TRIM)"},
    {USB_TUNING, 0xf8, "LINESTATE_TUNING, which is only for looking for mistakes,"},
    {USB_WATCHDOG, 0, "the watchdog of USB (DEV_SM_WATCHDOG)"},
};

static void usb_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    usb *u = &c->usb;
    for (size_t i = 0; i < sizeof usb_fixed / sizeof *usb_fixed; i++) {
        if (usb_fixed[i].reg != reg)
            continue;
        if (put(usb_fixed[i].value, value, how) != usb_fixed[i].value)
            refuse(p, usb_fixed[i].what);
        return;
    }
    switch (reg) {
    case USB_INT_EP_CTRL: /* which endpoints a host asks by itself, and HOST_NDEVICE is refused */
        u->host_ends = put(u->host_ends, value, how) & 0xfffe;
        break;
    case USB_ADDR_ENDP:
        u->address = put(u->address, value, how) & 0xf007f;
        break;
    case USB_MAIN_CTRL:
        u->main = put(u->main, value, how) & (CONTROLLER_EN | HOST_NDEVICE | PHY_ISO);
        if (u->main & HOST_NDEVICE)
            refuse(p, "USB as a host (HOST_NDEVICE)");
        break;
    case USB_SIE_CTRL:
        u->sie = put(u->sie, value, how);
        if (u->sie & ~SIE_KNOWN)
            refuse(p, "USB as a host, waking the host, or driving its wires by hand (SIE_CTRL)");
        u->sie &= SIE_KNOWN;
        break;
    case USB_SIE_STATUS: /* the bits that software clears; three interrupts go with bits that it cannot change */
        u->status &= ~(value & USB_STATUS & ~(ST_VBUS | ST_CONNECTED | ST_SUSPENDED));
        u->latched &= ~((value & ST_CONNECTED ? INT_CONNECTION : 0) | (value & ST_SUSPENDED ? INT_SUSPEND : 0));
        break;
    case USB_BUFF_STATUS: { /* a second buffer that is done comes up at once */
        uint32_t next = value & u->done & u->again;
        u->done &= ~value | next;
        u->again &= ~next;
        u->which ^= next;
        break;
    }
    case USB_EP_ABORT: {
        uint32_t old = u->abort;
        u->abort = put(old, value, how);
        u->aborting = (u->aborting | (u->abort & ~old)) & u->abort;
        break;
    }
    case USB_ABORT_DONE:
        u->aborted &= ~value;
        break;
    case USB_STALL_ARM:
        u->stall_arm = put(u->stall_arm, value, how) & 3;
        break;
    case USB_STALL_NAK:
        u->told &= ~value;
        break;
    case USB_MUXING: {
        enum { TO_PHY = 1, SOFTCON = 8 };
        u->muxing = put(u->muxing, value, how);
        if ((u->muxing & ~(uint32_t)SOFTCON) != TO_PHY)
            refuse(p, "USB at other pins than its own, or its pins as GPIO (USB_MUXING)");
        break;
    }
    case USB_PWR:
        u->pwr = put(u->pwr, value, how) & 63;
        break;
    case USB_INTE:
        u->inte = put(u->inte, value, how) & USB_INTERRUPTS;
        break;
    case USB_INTF:
        u->intf = put(u->intf, value, how) & USB_INTERRUPTS;
        break;
    case USB_TX_ERROR: /* a field goes back to 0 when something is written to it */
        for (int i = 0; i < 32; i += 2)
            u->tx_error &= value >> i & 3 ? ~(3u << i) : ~0u;
        break;
    case USB_RX_ERROR:
        u->rx_error &= ~value;
        break;
    case USB_SOF_RD:
    case USB_SHOULD_HANDLE:
    case USB_INTR:
    case USB_INTS:
    case USB_STAMP_RAW:
    case USB_STAMP_LAST:
    case USB_SM_STATE:
        break;
    default:
        if (reg > USB_ADDR_ENDP15)
            usb_read(p, c, n, reg); /* complains */
        else if (put(0, value, how))
            refuse(p, "USB as a host (ADDR_ENDP1 to 15)");
    }
    usb_wires(p, c);
}

static void usb_reset(nh_part *p, chip *c, int n) {
    (void)n;
    usb *u = &c->usb;
    bool attached = u->attached;
    memset((char *)u + sizeof u->memory, 0, sizeof *u - sizeof u->memory);
    u->attached = attached;
    u->main = PHY_ISO;
    u->sie = SIE_PULLDOWN_EN;
    u->muxing = 1;
    usb_wires(p, c);
    u->latched = 0;
    usb_tell(p, c);
}

static const block_kind usb_kind = {.read = usb_read, .write = usb_write, .reset = usb_reset, .clock = usb_clock};
/* Its registers are never asked for: see usb_load() and usb_store(). */
static const block_kind usb_memory_kind = {.read = usb_read};
