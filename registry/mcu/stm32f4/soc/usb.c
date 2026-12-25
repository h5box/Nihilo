/* usb.c - OTG_FS as a device of full speed (RM chapter 34). The host's half, isochronous endpoints and what
 * OTG adds to USB are refused.
 *
 * Everything between the packets is done here as RM 34.17.5 and 34.17.6 tell it, with the FIFOs in the RAM of
 * 320 words where the program puts them. What takes the core a few clocks is done at once: resets, flushes,
 * disabling an endpoint. That an answer got no acknowledge is noticed at the next packet. */

/* Offsets of registers */
enum {
    USB_GOTGCTL = 0x000,
    USB_GOTGINT = 0x004,
    USB_GAHBCFG = 0x008,
    USB_GUSBCFG = 0x00c,
    USB_GRSTCTL = 0x010,
    USB_GINTSTS = 0x014,
    USB_GINTMSK = 0x018,
    USB_GRXSTSR = 0x01c,
    USB_GRXSTSP = 0x020,
    USB_GRXFSIZ = 0x024,
    USB_DIEPTXF0 = 0x028,
    USB_HNPTXSTS = 0x02c,
    USB_GCCFG = 0x038,
    USB_CID = 0x03c,
    /* The manual keeps silent about these, but programs that serve this core in many chips read them: the version of
     * the core and what it was built with. The numbers were read from an STM32F407, see dwc2_info.md of TinyUSB
     * (https://github.com/hathach/tinyusb), which has the CID of this chip. */
    USB_GSNPSID = 0x040,
    USB_GHWCFG1 = 0x044,
    USB_GHWCFG2 = 0x048,
    USB_GHWCFG3 = 0x04c,
    USB_GHWCFG4 = 0x050,
    USB_GDFIFOCFG = 0x05c, /* where a DMA that this core does not have would keep its addresses */
    USB_DIEPTXF1 = 0x104,
    USB_DIEPTXF3 = 0x10c,
    USB_HOST = 0x400, /* up to the next one */
    USB_DCFG = 0x800,
    USB_DCTL = 0x804,
    USB_DSTS = 0x808,
    USB_DIEPMSK = 0x810,
    USB_DOEPMSK = 0x814,
    USB_DAINT = 0x818,
    USB_DAINTMSK = 0x81c,
    USB_DIEPEMPMSK = 0x834,
    USB_DEACHMSK = 0x83c, /* of OTG_HS alone */
    USB_IN_ENDS = 0x900,
    USB_OUT_ENDS = 0xb00,
    USB_PCGCCTL = 0xe00,
    USB_FIFOS = 0x1000,
};
/* Of an endpoint, 0x20 bytes each */
enum { USB_CTL = 0x00, USB_INT = 0x08, USB_TSIZ = 0x10, USB_TXFSTS = 0x18 };

/* GOTGINT, GAHBCFG, GUSBCFG, GRSTCTL */
#define SEDET BIT(2)
#define GINTMSK BIT(0)
#define TXFELVL BIT(7)
#define TOCAL_TRDT 0x3c07u
#define FDMOD BIT(30)
#define CSRST BIT(0)
#define RXFFLSH BIT(4)
#define TXFFLSH BIT(5)
#define AHBIDL BIT(31)
/* GINTSTS */
#define MMIS BIT(1)
#define OTGINT BIT(2)
#define USB_SOF BIT(3)
#define RXFLVL BIT(4)
#define NPTXFE BIT(5)
#define GINAKEFF BIT(6)
#define GONAKEFF BIT(7)
#define ESUSP BIT(10)
#define USBSUSP BIT(11)
#define USBRST BIT(12)
#define ENUMDNE BIT(13)
#define EOPF BIT(15)
#define IEPINT BIT(18)
#define OEPINT BIT(19)
#define PTXFE BIT(26)
#define SRQINT BIT(30)
#define WKUPINT BIT(31)
#define USB_LATCHED (MMIS | USB_SOF | ESUSP | USBSUSP | USBRST | ENUMDNE | SRQINT | WKUPINT)
/* GCCFG */
#define PWRDWN BIT(16) /* 1: the transceiver works */
#define VBUSBSEN BIT(19)
#define SOFOUTEN BIT(20)
#define NOVBUSSENS BIT(21)
/* DCFG, DCTL, PCGCCTL */
#define NZLSOHSK BIT(2)
#define RWUSIG BIT(0)
#define SDIS BIT(1)
#define GINSTS BIT(2)
#define GONSTS BIT(3)
#define TCTL (7u << 4)
#define SGINAK BIT(7)
#define CGINAK BIT(8)
#define SGONAK BIT(9)
#define CGONAK BIT(10)
#define STPPCLK BIT(0)
/* An endpoint's control */
#define USBAEP BIT(15)
#define DPID BIT(16)
#define NAKSTS BIT(17)
#define EPTYP(ctl) ((ctl) >> 18 & 3)
#define STALL BIT(21)
#define CNAK BIT(26)
#define SNAK BIT(27)
#define SD0PID BIT(28)
#define SD1PID BIT(29)
#define EPDIS BIT(30)
#define EPENA BIT(31)
#define END_SETTINGS (0x7ffu | USBAEP | 3u << 18 | 15u << 22)
enum { TYPE_CONTROL, TYPE_ISOCHRONOUS, TYPE_BULK, TYPE_INTERRUPT };
/* Its interrupts */
#define XFRC BIT(0)
#define EPDISD BIT(1)
#define TOC BIT(3) /* in */
#define STUP BIT(3)
#define ITTXFE BIT(4) /* in */
#define OTEPDIS BIT(4)
#define STSPHSRX BIT(5)
#define INEPNE BIT(6)
#define B2BSTUP BIT(6)
#define TXFE BIT(7)
#define BABBLE BIT(12)
#define USB_NAKED BIT(13)
/* PKTSTS in GRXSTSR */
enum { GOT_NAK = 1, GOT_DATA, GOT_ALL, GOT_SETUP_END, GOT_SETUP = 6 };

/* RM 34.13.1: words that only SETUP packets get, and the one for the global NAK */
enum { FOR_SETUP = 10, FOR_NAK = 1 };

static uint32_t least(uint32_t a, uint32_t b) {
    return a < b ? a : b;
}

static uint32_t words_of(uint32_t bytes) {
    return (bytes + 3) / 4;
}

/* The endpoint 0 has a code for its largest packet, and the one of IN counts for both. */
static uint32_t most_of(const usb *u, const usb_end *e) {
    return e == &u->in[0] || e == &u->out[0] ? 64u >> (u->in[0].ctl & 3) : e->ctl & 0x7ff;
}

/* ------------------------------------------------------------- interrupts */

static bool fifo_low(const usb *u, int n) {
    uint32_t filled = u->fifo[1 + n].filled, depth = u->size[1 + n] >> 16;
    return u->gahbcfg & TXFELVL ? !filled : filled <= depth / 2;
}

static uint32_t in_flags(const usb *u, int n) {
    return u->in[n].flags | (fifo_low(u, n) ? TXFE : 0);
}

static uint32_t usb_daint(const usb *u) {
    uint32_t ends = 0;
    for (int n = 0; n < USB_ENDS; n++) {
        uint32_t mask = u->diepmsk | (u->diepempmsk >> n & 1 ? TXFE : 0);
        ends |= in_flags(u, n) & mask ? BIT(n) : 0;
        ends |= u->out[n].flags & u->doepmsk ? BIT(16 + n) : 0;
    }
    return ends;
}

static uint32_t usb_gintsts(const usb *u) {
    uint32_t ends = usb_daint(u) & u->daintmsk;
    /* The two that only mean something to a host stand as after a reset. */
    return u->gintsts | NPTXFE | PTXFE | (u->gotgint ? OTGINT : 0) | (u->fifo[0].filled > u->unread ? RXFLVL : 0) |
           (u->dctl & GINSTS ? GINAKEFF : 0) | (u->nak_told ? GONAKEFF : 0) | (ends & 0xffff ? IEPINT : 0) |
           (ends >> 16 ? OEPINT : 0);
}

static void usb_tell(nh_part *p, chip *c) {
    usb *u = &c->usb;
    bool calls = (u->gahbcfg & GINTMSK) && (usb_gintsts(u) & u->gintmsk);
    if (calls == u->calls)
        return;
    u->calls = calls;
    irq_line(p, c, IRQ_OTG_FS, calls);
}

/* -------------------------------------------------------------- the FIFOs */

/* Number 0 receives, 1 to 4 belong to the IN endpoints 0 to 3. */
static uint32_t fifo_start(const usb *u, int f) {
    return f ? u->size[f] & 0xffff : 0;
}
static uint32_t fifo_depth(const usb *u, int f) {
    return f ? u->size[f] >> 16 : u->size[f] & 0xffff;
}
static uint32_t fifo_room(const usb *u, int f) {
    uint32_t depth = fifo_depth(u, f), filled = u->fifo[f].filled;
    return filled < depth ? depth - filled : 0;
}

static uint32_t *fifo_word(usb *u, int f, uint32_t i) {
    uint32_t depth = fifo_depth(u, f);
    return &u->ram[(fifo_start(u, f) + (u->fifo[f].first + i) % depth) % USB_WORDS];
}

static void usb_put_word(usb *u, int f, uint32_t word) {
    *fifo_word(u, f, u->fifo[f].filled++) = word;
}

static uint32_t usb_take_word(usb *u, int f) {
    uint32_t word = *fifo_word(u, f, 0);
    u->fifo[f].first = (uint16_t)((u->fifo[f].first + 1) % fifo_depth(u, f));
    u->fifo[f].filled--;
    return word;
}

static void fifo_flush(usb *u, int f) {
    u->fifo[f] = (usb_fifo){0};
    if (!f)
        u->unread = 0;
    else
        u->in[f - 1].part = u->in[f - 1].packets = 0;
}

/* Whether a FIFO lies in the RAM and apart from those that are in use. RM 34.13 */
static bool fifo_fits(nh_part *p, const usb *u, int f) {
    uint32_t start = fifo_start(u, f), depth = fifo_depth(u, f), end = start + depth;
    if (depth < 16 || depth > 256 || end > USB_WORDS) {
        nh_fault(p, "FIFO %d of OTG_FS has %u words from %u on, but 16 to 256 out of %d are allowed (RM 34.16.2)", f,
                 (unsigned)depth, (unsigned)start, USB_WORDS);
        return false;
    }
    for (int other = 0; other <= USB_ENDS; other++) {
        bool used = !other || (u->in[other - 1].ctl & EPENA);
        if (other != f && used && start < fifo_start(u, other) + fifo_depth(u, other) && fifo_start(u, other) < end)
            nh_fault(p, "the FIFOs %d and %d of OTG_FS overlap (RM 34.13)", f, other);
    }
    return true;
}

/* An entry of the receive FIFO: what GRXSTSR shows, and the data behind it */
static void receive(usb *u, uint32_t what, int endpoint, const nh_msg *m) {
    uint32_t bytes = m ? m->length : 0, pid = m && (m->id & 0xff) == NH_USB_DATA1 ? 2 : 0;
    usb_put_word(u, 0, (u->frame & 15) << 21 | what << 17 | pid << 15 | bytes << 4 | (uint32_t)endpoint);
    for (uint32_t at = 0; at < bytes; at += 4) {
        uint32_t word = 0;
        memcpy(&word, m->data + at, least(4, bytes - at));
        usb_put_word(u, 0, word);
    }
}

/* GRXSTSP is read. What the entry means happens now, RM 34.17.6. */
static uint32_t receive_next(nh_part *p, usb *u) {
    if (u->fifo[0].filled <= u->unread) {
        nh_fault(p, "OTG_FS_GRXSTSP is read while RXFLVL = 0 (RM 34.16.2)");
        return 0;
    }
    if (u->unread) {
        nh_fault(p, "OTG_FS_GRXSTSP is read before all data of the last packet were (RM 34.17.6)");
        while (u->unread) {
            u->unread--;
            usb_take_word(u, 0);
        }
    }
    uint32_t entry = usb_take_word(u, 0), what = entry >> 17 & 15, bytes = entry >> 4 & 0x7ff;
    usb_end *e = &u->out[entry & 3];
    u->unread = (uint16_t)words_of(bytes);
    if (what == GOT_DATA) {
        if (bytes > e->left)
            nh_fault(p, "more has come than XFRSIZ of the OUT endpoint %u said (RM 34.17.6)", (unsigned)(entry & 3));
        e->left -= least(e->left, bytes);
    } else if (what == GOT_NAK) {
        u->nak_told = true;
    } else if (what == GOT_SETUP_END || what == GOT_ALL) {
        e->flags |= what == GOT_ALL ? XFRC : STUP;
        e->ctl &= ~EPENA;
    }
    return entry;
}

static uint32_t receive_word(nh_part *p, usb *u) {
    if (!u->unread) {
        nh_fault(p, "the FIFO of OTG_FS is read, but the packet that GRXSTSP told of has no more data (RM 34.17.6)");
        return 0;
    }
    u->unread--;
    return usb_take_word(u, 0);
}

static void transmit_word(nh_part *p, usb *u, int n, uint32_t word) {
    usb_end *e = &u->in[n];
    uint32_t packet = least(e->left, most_of(u, e));
    /* Before EPENA as well: ST's library asks for the interrupt of an empty FIFO first, and it comes at once. */
    if (!packet) {
        nh_fault(p, "the FIFO of the IN endpoint %d is written, but has got all bytes that XFRSIZ told (RM 34.17.6)",
                 n);
        return;
    }
    if (!fifo_room(u, 1 + n)) {
        nh_fault(p, "the FIFO of the IN endpoint %d is written while it is full (RM 34.17.6)", n);
        return;
    }
    usb_put_word(u, 1 + n, word);
    e->part += 4;
    if (e->part < packet)
        return;
    e->part = 0;
    e->packets++;
    e->left -= packet;
}

/* -------------------------------------------------------------- the wires */

enum { USB_TALK = NH_CHIP_PORT + TALK_USB };

static void usb_says(nh_part *p, uint32_t pid, const uint8_t *data, uint32_t length) {
    nh_msg m = {.id = pid, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)length};
    if (length)
        memcpy(m.data, data, length);
    nh_send(p, USB_TALK, &m);
}

/* RM 34.4: the pin tells whether the socket got the plug of a host, unless FDMOD does. */
static bool usb_hosts(const chip *c) {
    return !(c->usb.gusbcfg & FDMOD) && !pad_seen(c, B_OTG_FS, SIG_ID);
}

/* The chip compares VBUS at PA9 with some 4 V; here it is there when the input reads as high. */
static bool usb_supplied(const chip *c) {
    uint32_t gccfg = c->usb.gccfg;
    return gccfg & NOVBUSSENS || (gccfg & VBUSBSEN && (c->raw[PA9 >> 4] >> (PA9 & 15) & 1));
}

/* Whether PA9 matters to it */
static bool usb_listens(const chip *c) {
    return (c->usb.gccfg & (VBUSBSEN | NOVBUSSENS)) == VBUSBSEN;
}

/* Both wires low for 2.5 us are a reset, USB 2.0, 7.1.7.5. Nobody drives them before the pull-up does. */
static void usb_line(nh_part *p, chip *c) {
    usb *u = &c->usb;
    bool low = u->attached && !pad_seen(c, B_OTG_FS, SIG_DP) && !pad_seen(c, B_OTG_FS, SIG_DM);
    if (low == u->low)
        return;
    u->low = low;
    if (!low && u->resets) { /* RM 34.5.2 */
        u->resets = false;
        if ((u->dcfg & 3) != 3)
            nh_fault(p, "DSPD in OTG_FS_DCFG has to be 3, full speed (RM 34.16.4)");
        u->gintsts |= ENUMDNE;
    }
    wait_time(c, WAIT_USB_RESET, low ? c->now + 2500 * NH_NS : NEVER);
    usb_tell(p, c);
}

/* RM 34.5.2: 3 ms without anything are told, and 3 ms later the device counts as suspended.
 *
 * What wakes the core brings its clock back. RM 34.16.5 tells the program to clear STPPCLK, but the code that ST gives
 * away for this chip sets it when the bus is suspended and never clears it, and computers find those devices. That the
 * bit reads 0 afterwards is an assumption. */
static void usb_active(chip *c) {
    usb *u = &c->usb;
    if (u->suspended || u->pcgcctl & STPPCLK)
        u->gintsts |= WKUPINT;
    u->pcgcctl &= ~STPPCLK;
    u->suspended = u->quiet = false;
    wait_time(c, WAIT_USB_QUIET, u->attached ? c->now + 3 * NH_MS : NEVER);
}

static void usb_quiet_due(nh_part *p, chip *c, int n) {
    (void)n;
    usb *u = &c->usb;
    if (!u->quiet) {
        u->quiet = true;
        u->gintsts |= ESUSP;
        wait_time(c, WAIT_USB_QUIET, c->now + 3 * NH_MS);
    } else {
        u->suspended = true;
        u->gintsts |= USBSUSP;
    }
    usb_tell(p, c);
}

/* The manual does not say that the core forgets its address: a program has to clear DAD. */
static void usb_reset_due(nh_part *p, chip *c, int n) {
    (void)n;
    usb *u = &c->usb;
    if (!u->low || !block_on(c, B_OTG_FS))
        return;
    usb_active(c);
    u->resets = true;
    u->gintsts |= USBRST;
    u->token = u->answered = 0;
    u->setup_open = u->controls = false;
    /* The manual names USBAEP only. That a transfer ends here too follows from TinyUSB, which sets the endpoints up
     * anew after a reset without disabling them, and works. */
    for (int i = 0; i < USB_ENDS; i++) {
        u->in[i].ctl &= i ? ~(USBAEP | EPENA) : ~EPENA;
        u->out[i].ctl &= i ? ~(USBAEP | EPENA) : ~EPENA;
    }
    usb_tell(p, c);
}

/* USB 2.0, 7.1.11: 0.25 %. The internal oscillator cannot promise that (DS table 34), however good the
 * one of this chip is. RM 34.3.2 has the lowest HCLK. */
static void usb_check_clocks(nh_part *p, const chip *c) {
    if (!c->usb.attached || !block_on(c, B_OTG_FS))
        return;
    uint64_t period = oscillator_ready(c, O_PLL) ? c->rcc.period[O_PLL] * (c->rcc.pllcfgr >> 24 & 15) : 0;
    double hertz = hertz_of(period);
    if (hertz < 48e6 * 0.9975 || hertz > 48e6 * 1.0025)
        nh_fault(p, "OTG_FS gets %.2f MHz from the PLL behind PLLQ, but needs 48 MHz (RM 7.3.2)", hertz / 1e6);
    else if (pll_input(c) == O_HSI)
        nh_fault(p, "the 48 MHz of OTG_FS come from HSI, which may be 1 %% off; USB allows 0.25 %%: a crystal is "
                    "needed (DS table 34)");
    if (hertz_of(c->rcc.hclk) < 14.2e6)
        nh_fault(p, "HCLK is %.1f MHz, but OTG_FS needs at least 14.2 MHz (RM table 204)", hertz_of(c->rcc.hclk) / 1e6);
}

/* Whether the device shows itself, by the pull-up at D+ */
static void usb_wires(nh_part *p, chip *c) {
    usb *u = &c->usb;
    bool supplied = usb_supplied(c) && u->gccfg & PWRDWN;
    if (supplied != u->supplied) {
        u->supplied = supplied;
        if (supplied)
            u->gintsts |= SRQINT;
        else
            u->gotgint |= SEDET;
    }
    bool wired = pad_connected(c, B_OTG_FS, SIG_DP) && pad_connected(c, B_OTG_FS, SIG_DM);
    bool attached = supplied && wired && !(u->dctl & SDIS);
    if (attached && usb_hosts(c)) {
        refuse(p, "OTG_FS as a host (OTG_FS_ID is low)");
        attached = false;
    }
    if (attached != u->attached) {
        u->attached = attached;
        nh_tune(p, ELEM_USB_PULL_CLOSED, attached);
        if (attached) {
            int dp = pin_with(c, B_OTG_FS, SIG_DP), dm = pin_with(c, B_OTG_FS, SIG_DM);
            talk_attach(p, c, TALK_USB, NH_USBFS, dp, dm, NH_NOWHERE);
            u->low = true; /* until the pull-up has taken effect */
        } else {
            talk_cut(p, c, TALK_USB);
            u->low = u->resets = false;
            wait_time(c, WAIT_USB_RESET, NEVER);
        }
        u->token = u->answered = 0;
        u->suspended = u->quiet = false;
        usb_active(c);
        usb_check_clocks(p, c);
    }
    usb_line(p, c);
    usb_tell(p, c);
}

static void usb_in(nh_part *p, chip *c, int n, int signal, bool high) {
    (void)n, (void)signal, (void)high;
    usb_wires(p, c);
}

static void usb_clock(nh_part *p, chip *c, int n) {
    (void)n;
    usb_check_clocks(p, c);
}

/* ----------------------------------------------------------- transactions */

static void in_nak(nh_part *p, usb_end *e) {
    e->flags |= USB_NAKED;
    usb_says(p, NH_USB_NAK, NULL, 0);
}

/* The first token after SETUP packets ends that stage. RM 34.17.6 */
static void setup_ends(usb *u) {
    if (!u->setup_open)
        return;
    u->setup_open = false;
    receive(u, GOT_SETUP_END, 0, NULL);
}

/* RM table 204: how many clocks of its transceiver the core waits before it answers, for a slow HCLK more */
static void usb_check_turnaround(nh_part *p, chip *c) {
    static const double from[] = {32e6, 27.5e6, 24e6, 21.8e6, 20e6, 18.5e6, 17.2e6, 16e6, 15e6, 14.2e6};
    double hertz = hertz_of(c->rcc.hclk);
    uint32_t needed = 6, trdt = c->usb.gusbcfg >> 10 & 15;
    while (needed < 15 && hertz < from[needed - 6] * 0.999)
        needed++;
    if (trdt < needed && !c->usb.hurried)
        nh_fault(p, "TRDT in OTG_FS_GUSBCFG is %u, but at an HCLK of %.0f MHz at least %u are needed (RM table 204)",
                 (unsigned)trdt, hertz / 1e6, (unsigned)needed);
    c->usb.hurried = trdt < needed;
}

static void usb_asked(nh_part *p, chip *c, int n) {
    usb *u = &c->usb;
    usb_end *e = &u->in[n];
    if (!n) {
        setup_ends(u);
        if (u->control_out)
            u->out[0].flags |= STSPHSRX;
        u->control_out = false;
    }
    if (e->ctl & STALL) {
        usb_says(p, NH_USB_STALL, NULL, 0);
        return;
    }
    bool empty = e->unsent || !e->count ? !e->packets : false;
    if (empty && !(e->ctl & NAKSTS))
        e->flags |= ITTXFE;
    if (!(e->ctl & EPENA) || (e->ctl & NAKSTS) || (u->dctl & GINSTS) || empty) {
        in_nak(p, e);
        return;
    }
    usb_check_turnaround(p, c);
    uint8_t data[64];
    uint32_t length = least(e->unsent, most_of(u, e));
    for (uint32_t at = 0; at < length; at += 4) {
        uint32_t word = *fifo_word(u, 1 + n, at / 4);
        memcpy(data + at, &word, least(4, length - at));
    }
    u->answered = (uint8_t)(n + 1);
    usb_says(p, e->ctl & DPID ? NH_USB_DATA1 : NH_USB_DATA0, data, length);
}

/* RM 34.17.5 has the program write a new address before the status of SET_ADDRESS, which still goes to the
 * old one (USB 2.0, 9.4.6): the core has to wait until that is over. */
static void usb_agreed_control(usb *u) {
    if (u->control_in)
        return;
    u->controls = false;
    u->address = u->dcfg >> 4 & 0x7f;
}

/* The host has got what an endpoint sent. */
static void usb_agreed(usb *u, int n) {
    usb_end *e = &u->in[n];
    uint32_t length = least(e->unsent, most_of(u, e));
    for (uint32_t i = 0; i < words_of(length); i++)
        usb_take_word(u, 1 + n);
    if (length)
        e->packets--;
    e->unsent -= length;
    e->ctl ^= DPID;
    if (!n)
        usb_agreed_control(u);
    if (--e->count)
        return;
    e->ctl &= ~EPENA;
    e->flags |= XFRC;
}

static void usb_setup(nh_part *p, usb *u, const nh_msg *m) {
    usb_end *in = &u->in[0], *out = &u->out[0];
    if (m->length != 8)
        return;
    if (!fifo_fits(p, u, 0) || fifo_room(u, 0) < 3 + FOR_NAK) {
        nh_fault(p, "the receive FIFO of OTG_FS has no room left for a SETUP packet (RM 34.13.1)");
        return;
    }
    if (out->setups)
        out->setups--;
    else
        out->flags |= B2BSTUP;
    receive(u, GOT_SETUP, 0, m);
    u->setup_open = u->controls = true;
    u->control_out = !(m->data[0] & 0x80) && (m->data[6] | m->data[7]);
    u->control_in = m->data[0] & 0x80;
    in->ctl = (in->ctl & ~STALL) | NAKSTS | DPID;
    out->ctl = (out->ctl & ~STALL) | NAKSTS | DPID;
    in->flags |= INEPNE;
    usb_says(p, NH_USB_ACK, NULL, 0);
}

static void usb_out(nh_part *p, usb *u, int n, const nh_msg *m) {
    usb_end *e = &u->out[n];
    uint32_t most = most_of(u, e);
    bool odd = (m->id & 0xff) == NH_USB_DATA1;
    if (e->ctl & STALL || (!n && u->control_in && m->length && u->dcfg & NZLSOHSK)) {
        usb_says(p, NH_USB_STALL, NULL, 0);
        return;
    }
    if (!n && !(e->ctl & EPENA))
        e->flags |= OTEPDIS;
    uint32_t needed = 1 + words_of(m->length) + 1 + FOR_SETUP + FOR_NAK;
    if (!(e->ctl & EPENA) || !e->count || e->ctl & NAKSTS || u->dctl & GONSTS || !fifo_fits(p, u, 0) ||
        fifo_room(u, 0) < needed) {
        in_nak(p, e);
        return;
    }
    if (m->length > most) {
        e->flags |= BABBLE;
        return;
    }
    if (odd == !!(e->ctl & DPID) && m->length > e->unsent) {
        nh_fault(p, "%u bytes come to the OUT endpoint %d, which has been enabled for %u (RM 34.17.6)", m->length, n,
                 (unsigned)e->unsent);
        return;
    }
    usb_says(p, NH_USB_ACK, NULL, 0);
    if (odd != !!(e->ctl & DPID)) /* it was heard before, but the acknowledge was not */
        return;
    e->ctl ^= DPID;
    e->unsent -= m->length;
    receive(u, GOT_DATA, n, m);
    if (--e->count && m->length == most)
        return;
    e->ctl |= NAKSTS;
    receive(u, GOT_ALL, n, NULL);
}

static void usb_heard(nh_part *p, chip *c, const nh_msg *m) {
    usb *u = &c->usb;
    uint32_t pid = m->id & 0xff, token = m->id >> 8;
    int n = token >> 7 & 15;
    if (!block_on(c, B_OTG_FS) || !u->attached)
        return;
    bool stopped = u->pcgcctl & STPPCLK;
    usb_active(c);
    if (stopped) { /* this packet only wakes it */
        usb_tell(p, c);
        return;
    }
    if (m->flags & NH_BAD) {
        u->token = 0;
        return;
    }
    if (u->answered && pid != NH_USB_ACK) {
        if (u->answered == 1)
            u->in[0].flags |= TOC;
        u->answered = 0;
    }
    switch (pid) {
    case NH_USB_SOF:
        u->frame = token & 0x7ff;
        u->gintsts |= USB_SOF;
        break;
    case NH_USB_IN:
    case NH_USB_OUT:
    case NH_USB_SETUP: {
        const usb_end *e = pid == NH_USB_IN ? u->in : u->out;
        bool mine = (token & 0x7f) == u->address && n < USB_ENDS && (!n || e[n].ctl & USBAEP);
        u->token = mine && (pid != NH_USB_SETUP || !n) ? (uint8_t)pid : 0;
        u->endpoint = (uint8_t)n;
        if (u->token == NH_USB_IN)
            usb_asked(p, c, n);
        else if (u->token == NH_USB_OUT && !n)
            setup_ends(u);
        break;
    }
    case NH_USB_DATA0:
    case NH_USB_DATA1:
        if (u->token == NH_USB_SETUP)
            usb_setup(p, u, m);
        else if (u->token == NH_USB_OUT)
            usb_out(p, u, u->endpoint, m);
        u->token = 0;
        break;
    case NH_USB_ACK:
        if (u->answered)
            usb_agreed(u, u->answered - 1);
        u->answered = u->token = 0;
        break;
    }
    usb_tell(p, c);
}

/* -------------------------------------------------------------- registers */

/* All but the registers that a reset by CSRST leaves alone, RM 34.16.2. That list has no OTG_FS_GCCFG, but this one
 * is not of the core but of what ST has built around it: TinyUSB, which runs on boards with this chip, switches the
 * transceiver on before it resets the core, and not again. */
static void usb_fresh(nh_part *p, chip *c) {
    usb *u = &c->usb;
    bool attached = u->attached, calls = u->calls;
    *u = (usb){.dcfg = 0x02200000 | (u->dcfg & 3),
               .low = u->low,
               .pcgcctl = u->pcgcctl,
               .gccfg = u->gccfg,
               .attached = attached,
               .calls = calls};
    u->gusbcfg = 0xa40;
    u->cid = 0x1200;
    for (int f = 0; f <= USB_ENDS; f++)
        u->size[f] = f == 0 || f == 1 ? 0x200 : 0x02000200;
    u->in[0].ctl = u->out[0].ctl = USBAEP;
    usb_wires(p, c);
    u->gotgint = 0; /* that was no plug being pulled out */
    usb_tell(p, c);
}

static void usb_reset(nh_part *p, chip *c, int n) {
    (void)n;
    c->usb.dcfg = c->usb.pcgcctl = c->usb.gccfg = 0;
    nh_tune(p, ELEM_USB_PULL_CLOSED, 0);
    usb_fresh(p, c);
}

/* RM 34.17.6: enabled with a packet count that does not fit the size, a transfer goes wrong. */
static void usb_enable(nh_part *p, usb *u, bool in, int n) {
    usb_end *e = in ? &u->in[n] : &u->out[n];
    uint32_t most = most_of(u, e), needed = most ? (e->unsent + most - 1) / most : 0;
    /* The manual wants whole packets of room for OUT. Programs that know how much comes ask for just that, which
     * works on chips (TinyUSB); what comes beyond it is told in usb_out(). */
    if (!most || !e->count || (in ? e->count != (needed ? needed : 1) : e->count < needed)) {
        nh_fault(p,
                 "the %s endpoint %d is enabled for %u bytes in %u packets of at most %u, which do not fit "
                 "(RM 34.17.6)",
                 in ? "IN" : "OUT", n, (unsigned)e->unsent, (unsigned)e->count, (unsigned)most);
        return;
    }
    if (most > 64) {
        nh_fault(p, "the %s endpoint %d has packets of %u bytes, but USB allows 64 (USB 2.0, 5.8.3)", in ? "IN" : "OUT",
                 n, (unsigned)most);
        return;
    }
    if (in && !fifo_fits(p, u, 1 + n))
        return;
    e->ctl |= EPENA;
}

static void end_control(nh_part *p, usb *u, bool in, int n, uint32_t value) {
    usb_end *e = in ? &u->in[n] : &u->out[n];
    if (value & USBAEP && EPTYP(value) == TYPE_ISOCHRONOUS)
        refuse(p, "an isochronous endpoint");
    else if (n && value & USBAEP && EPTYP(value) == TYPE_CONTROL)
        refuse(p, "a second control endpoint");
    if (in && value & (USBAEP | EPENA) && (value >> 22 & 15) != (uint32_t)n)
        refuse(p, "a FIFO with another number than its endpoint (TXFNUM)");
    /* Of the endpoint 0 only SETUP takes the STALL away. */
    uint32_t stall = value & STALL ? STALL : n ? 0 : e->ctl & STALL;
    e->ctl = (e->ctl & ~(END_SETTINGS | STALL)) | (value & END_SETTINGS) | stall | (n ? 0 : USBAEP);
    if (!n)
        e->ctl &= ~(3u << 18 | 0x7fcu);
    if (value & SNAK) {
        e->ctl |= NAKSTS;
        e->flags |= in ? INEPNE : 0;
    }
    if (value & CNAK) {
        e->ctl &= ~NAKSTS;
        e->flags &= ~(in ? INEPNE : 0);
    }
    if (n && value & SD0PID)
        e->ctl &= ~DPID;
    if (n && value & SD1PID)
        e->ctl |= DPID;
    if (value & EPDIS) {
        if (!in && (!n || !u->nak_told))
            nh_fault(p,
                     n ? "the OUT endpoint %d is disabled while GONAKEFF = 0 (RM 34.17.6)"
                       : "the OUT endpoint %d cannot be disabled (RM 34.16.4)",
                     n);
        else if (!(e->ctl & EPENA))
            nh_fault(p, "the %s endpoint %d is disabled, but was not enabled (RM 34.16.4)", in ? "IN" : "OUT", n);
        else
            e->flags |= EPDISD;
        if (in || (n && u->nak_told))
            e->ctl &= ~EPENA;
    } else if (value & EPENA && !(e->ctl & EPENA)) {
        usb_enable(p, u, in, n);
    }
}

static uint32_t end_read(nh_part *p, usb *u, bool in, int n, uint32_t reg) {
    const usb_end *e = in ? &u->in[n] : &u->out[n];
    switch (reg) {
    case USB_CTL:
        return in || n ? e->ctl : (e->ctl & ~3u) | (u->in[0].ctl & 3);
    case USB_INT:
        return in ? in_flags(u, n) : e->flags;
    case USB_TSIZ:
        return e->left | (uint32_t)e->count << 19 | (uint32_t)e->setups << 29;
    case USB_TXFSTS:
        if (in)
            return fifo_room(u, 1 + n);
    }
    no_register(p, "OTG_FS", (in ? USB_IN_ENDS : USB_OUT_ENDS) + 0x20 * (uint32_t)n + reg);
    return 0;
}

static void end_write(nh_part *p, usb *u, bool in, int n, uint32_t reg, uint32_t value) {
    usb_end *e = in ? &u->in[n] : &u->out[n];
    uint32_t bytes = n ? 0x7ffff : 0x7f, packets = n ? 0x3ff : in ? 3 : 1;
    switch (reg) {
    case USB_CTL:
        end_control(p, u, in, n, value);
        return;
    case USB_INT:
        e->flags &= ~value;
        return;
    case USB_TSIZ:
        /* ST's library sets the endpoint 0 up for the next SETUP while it still waits for the status before. */
        if (e->ctl & EPENA && (in || n)) {
            nh_fault(p, "the size of a transfer changes while the %s endpoint %d is enabled (RM 34.16.4)",
                     in ? "IN" : "OUT", n);
            return;
        }
        if (in && u->fifo[1 + n].filled)
            nh_fault(p, "the IN endpoint %d begins anew while its FIFO still holds data of before (RM 34.17.6)", n);
        e->left = e->unsent = value & bytes;
        e->part = e->packets = 0;
        e->count = (uint16_t)(value >> 19 & packets);
        e->setups = in || n ? 0 : value >> 29 & 3;
        return;
    }
    no_register(p, "OTG_FS", (in ? USB_IN_ENDS : USB_OUT_ENDS) + 0x20 * (uint32_t)n + reg);
}

/* The number of a FIFO's size register, or -1 */
static int size_register(uint32_t reg) {
    if (reg == USB_GRXFSIZ || reg == USB_DIEPTXF0)
        return reg == USB_DIEPTXF0;
    return reg >= USB_DIEPTXF1 && reg <= USB_DIEPTXF3 ? 2 + (int)(reg - USB_DIEPTXF1) / 4 : -1;
}

static bool of_ends(uint32_t reg, uint32_t first) {
    return reg - first < 0x20 * USB_ENDS;
}

/* Whether it belongs to an endpoint that only larger controllers have. Programs written for those too set theirs to 0,
 * which changes nothing here. */
static bool is_spare(uint32_t reg) {
    uint32_t at = reg - (reg < USB_OUT_ENDS ? USB_IN_ENDS : USB_OUT_ENDS);
    return at >= 0x20 * USB_ENDS && at < 0x200 && at % 0x20 <= USB_TSIZ;
}

static uint32_t usb_word(nh_part *p, chip *c, uint32_t reg) {
    usb *u = &c->usb;
    switch (reg) {
    case USB_GOTGCTL: /* a device, with or without VBUS */
        return BIT(16) | (u->supplied ? BIT(19) : 0);
    case USB_GOTGINT:
        return u->gotgint;
    case USB_GAHBCFG:
        return u->gahbcfg;
    case USB_GUSBCFG:
        return u->gusbcfg;
    case USB_GRSTCTL:
        return AHBIDL | u->flushed << 6;
    case USB_GINTSTS:
        return usb_gintsts(u);
    case USB_GINTMSK:
        return u->gintmsk;
    case USB_GRXSTSR:
        return u->fifo[0].filled > u->unread ? *fifo_word(u, 0, u->unread) : 0;
    case USB_HNPTXSTS:
        return 0x00080200;
    case USB_GCCFG:
        return u->gccfg;
    case USB_GSNPSID:
        return 0x4f54281a;
    case USB_GHWCFG1:
        return 0;
    case USB_GHWCFG2:
        return 0x229dcd20;
    case USB_GHWCFG3:
        return 0x020001e8;
    case USB_GHWCFG4:
        return 0x0ff08030;
    case USB_CID:
        return u->cid;
    case USB_DCFG:
        return u->dcfg;
    case USB_DCTL:
        return u->dctl;
    case USB_DSTS: /* always at full speed */
        return u->frame << 8 | 3u << 1 | u->suspended;
    case USB_DIEPMSK:
        return u->diepmsk;
    case USB_DOEPMSK:
        return u->doepmsk;
    case USB_DAINT:
        return usb_daint(u);
    case USB_DAINTMSK:
        return u->daintmsk;
    case USB_DIEPEMPMSK:
        return u->diepempmsk;
    case USB_DEACHMSK:
        return 0;
    case USB_PCGCCTL:
        return u->pcgcctl | (u->pcgcctl & STPPCLK ? BIT(4) : 0);
    }
    if (size_register(reg) >= 0)
        return u->size[size_register(reg)];
    if (of_ends(reg, USB_IN_ENDS))
        return end_read(p, u, true, (int)(reg - USB_IN_ENDS) / 0x20, reg % 0x20);
    if (of_ends(reg, USB_OUT_ENDS))
        return end_read(p, u, false, (int)(reg - USB_OUT_ENDS) / 0x20, reg % 0x20);
    if (is_spare(reg))
        return 0;
    if (reg >= USB_HOST && reg < USB_DCFG) {
        u->gintsts |= MMIS;
        refuse(p, "OTG_FS as a host");
    } else {
        no_register(p, "OTG_FS", reg);
    }
    return 0;
}

static bool usb_narrow(nh_part *p, int bytes) {
    if (bytes == 4)
        return false;
    nh_fault(p, "a register of OTG_FS is accessed %d bits wide, but only 32 are allowed (RM 34.16)", 8 * bytes);
    return true;
}

static uint32_t usb_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    usb *u = &c->usb;
    if (usb_narrow(p, bytes))
        return 0;
    bool fifo = reg >= USB_FIFOS && reg < USB_FIFOS + 0x1000 * USB_ENDS;
    if (fifo || reg == USB_GRXSTSP) {
        uint32_t value = fifo ? receive_word(p, u) : receive_next(p, u);
        usb_tell(p, c);
        return value;
    }
    uint32_t value = usb_word(p, c, reg);
    usb_tell(p, c);
    stays(p, c, NEVER);
    return value;
}

static void usb_write_dctl(nh_part *p, chip *c, uint32_t value) {
    usb *u = &c->usb;
    if (value & (RWUSIG | TCTL))
        refuse(p, "waking the computer or a test mode of USB (OTG_FS_DCTL)");
    if (value & SGONAK && !(u->dctl & GONSTS)) {
        u->dctl |= GONSTS;
        if (fifo_room(u, 0))
            receive(u, GOT_NAK, 0, NULL);
    }
    if (value & CGONAK) {
        u->dctl &= ~GONSTS;
        u->nak_told = false;
    }
    u->dctl |= value & SGINAK ? GINSTS : 0;
    u->dctl &= ~(value & CGINAK ? GINSTS : 0);
    u->dctl = (u->dctl & ~(SDIS | BIT(11))) | (value & (SDIS | BIT(11)));
}

static void usb_write_grstctl(nh_part *p, chip *c, uint32_t value) {
    usb *u = &c->usb;
    uint32_t which = value >> 6 & 31;
    u->flushed = (uint8_t)which;
    if (value & CSRST) {
        usb_fresh(p, c);
        return;
    }
    if (value & RXFFLSH)
        fifo_flush(u, 0);
    if (!(value & TXFFLSH))
        return;
    for (uint32_t n = 0; n < USB_ENDS; n++)
        if (which == n || which == 16)
            fifo_flush(u, 1 + (int)n);
}

static void usb_write_size(nh_part *p, usb *u, int f, uint32_t value) {
    if (u->fifo[f].filled)
        nh_fault(p, "the size of FIFO %d of OTG_FS changes while it holds data (RM 34.13)", f);
    fifo_flush(u, f);
    u->size[f] = f ? value : value & 0xffff;
}

static void usb_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    usb *u = &c->usb;
    if (usb_narrow(p, bytes))
        return;
    switch (reg) {
    case USB_GOTGCTL:
        if (value & 0xf02)
            refuse(p, "asking for a session or for the part of the host (OTG_FS_GOTGCTL)");
        break;
    case USB_GOTGINT:
        u->gotgint &= ~value;
        break;
    case USB_GAHBCFG:
        if (value & 0x7e)
            nh_fault(p, "OTG_FS_GAHBCFG has no bits 1 to 6: this core has no DMA (RM 34.16.2)");
        u->gahbcfg = value & 0x181;
        break;
    case USB_GDFIFOCFG:
        break;
    case USB_GUSBCFG:
        if (value & BIT(29))
            refuse(p, "OTG_FS as a host (OTG_FS_GUSBCFG)");
        /* HNPCAP and SRPCAP allow what only OTG_FS_GOTGCTL asks for. */
        u->gusbcfg = (value & (TOCAL_TRDT | FDMOD | 3u << 8)) | BIT(6);
        u->hurried = false;
        break;
    case USB_GRSTCTL:
        usb_write_grstctl(p, c, value);
        break;
    case USB_GINTSTS:
        u->gintsts &= ~(value & USB_LATCHED);
        break;
    case USB_GINTMSK:
        if (value & EOPF)
            refuse(p, "the end of the periodic frame (EOPFM in OTG_FS_GINTMSK)");
        u->gintmsk = value;
        break;
    case USB_GCCFG:
        if (value & SOFOUTEN)
            refuse(p, "the pulse of each frame at a pin (SOFOUTEN in OTG_FS_GCCFG)");
        u->gccfg = value & 0x3d0000;
        ports_sort(c); /* PA9 is listened to, or no longer */
        break;
    case USB_CID:
        u->cid = value;
        break;
    case USB_DCFG:
        u->dcfg = value & 0x03e01ff7;
        if (!u->controls)
            u->address = value >> 4 & 0x7f;
        break;
    case USB_DCTL:
        usb_write_dctl(p, c, value);
        break;
    case USB_DIEPMSK:
        u->diepmsk = value & 0x207b;
        break;
    case USB_DOEPMSK:
        u->doepmsk = value & 0x317b;
        break;
    case USB_DAINTMSK:
        u->daintmsk = value & (0xfu << 16 | 0xf);
        break;
    case USB_DIEPEMPMSK:
        u->diepempmsk = value & 0xf;
        break;
    case USB_DEACHMSK: /* ST's library takes the bits of an endpoint out when it closes one, whichever controller it is
                        */
        if (value)
            no_register(p, "OTG_FS", reg);
        return;
    case USB_PCGCCTL:
        u->pcgcctl = value & 3;
        if (!(value & STPPCLK) && u->low && !u->resets) /* the reset that woke it goes on */
            wait_time(c, WAIT_USB_RESET, c->now + 2500 * NH_NS);
        break;
    default:
        if (size_register(reg) >= 0)
            usb_write_size(p, u, size_register(reg), value);
        else if (reg > USB_DIEPTXF3 && reg < USB_DIEPTXF1 + 15 * 4 && !value)
            return; /* ST's own library clears fifteen of them on every chip */
        else if (is_spare(reg) && (!value || reg % 0x20 == USB_INT))
            return;
        else if (of_ends(reg, USB_IN_ENDS))
            end_write(p, u, true, (int)(reg - USB_IN_ENDS) / 0x20, reg % 0x20, value);
        else if (of_ends(reg, USB_OUT_ENDS))
            end_write(p, u, false, (int)(reg - USB_OUT_ENDS) / 0x20, reg % 0x20, value);
        else if (reg >= USB_FIFOS && reg < USB_FIFOS + 0x1000 * USB_ENDS)
            transmit_word(p, u, (int)(reg / 0x1000) - 1, value);
        else if (is_spare(reg))
            no_register(p, "OTG_FS", reg);
        else if (reg >= 0x20000)
            refuse(p, "the memory of the FIFOs at its own addresses");
        else
            usb_word(p, c, reg); /* complains */
    }
    usb_wires(p, c);
}

static const block_kind usb_kind = {
    .read = usb_read,
    .write = usb_write,
    .reset = usb_reset,
    .clock = usb_clock,
    .in = usb_in,
    .idle = BIT(SIG_ID), /* the pin has a pull-up inside, RM 34.3.3 */
};
