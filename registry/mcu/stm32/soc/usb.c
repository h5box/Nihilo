/* usb.c - the USB device at full speed (RM chapter 45): a serial interface engine, eight endpoint
 * registers and a memory for packets. What travels are the packets of nh_model.h.
 *
 * Left out, and refused: isochronous and double-buffered endpoints, link power management, battery
 * charger detection, and waking up the computer. No document of this chip gives the time that the
 * transceiver takes to start. */

enum {
    USB_EPR = 0x00,
    USB_CNTR = 0x40,
    USB_ISTR = 0x44,
    USB_FNR = 0x48,
    USB_DADDR = 0x4c,
    USB_BTABLE = 0x50,
    USB_LPMCSR = 0x54,
    USB_BCDR = 0x58,
};
/* USB_EPnR */
#define EP_CTR_RX BIT(15)
#define EP_DTOG_RX BIT(14)
#define EP_SETUP BIT(11)
#define EP_KIND BIT(8)
#define EP_CTR_TX BIT(7)
#define EP_DTOG_TX BIT(6)
#define EP_TOGGLES 0x7070u
#define EP_PLAIN 0x070fu
enum { STAT_DISABLED, STAT_STALL, STAT_NAK, STAT_VALID };
enum { TYPE_BULK, TYPE_CONTROL, TYPE_ISO, TYPE_INTERRUPT };
/* USB_CNTR */
#define CNTR_REFUSED (BIT(5) | BIT(4))
#define FSUSP BIT(3)
#define LP_MODE BIT(2)
#define PDWN BIT(1)
#define FRES BIT(0)
/* USB_ISTR, and the enables in USB_CNTR */
#define ISTR_CTR BIT(15)
#define ISTR_ERR BIT(13)
#define ISTR_WKUP BIT(12)
#define ISTR_SUSP BIT(11)
#define ISTR_RESET BIT(10)
#define ISTR_SOF BIT(9)
#define ISTR_ESOF BIT(8)
#define ISTR_LATCHED 0x7f80u
#define ISTR_DIR BIT(4)
/* the others */
#define FNR_LCK BIT(13)
#define DADDR_EF BIT(7)
#define DPPU BIT(15)

enum { DP = PA12, DM = PA11 };
#define USB_FRAME (NH_MS + 5 * NH_US) /* until one is missed; the 5 us are an estimate */
#define USB_SILENCE (3 * NH_MS)
#define USB_SE0 (2500 * NH_NS) /* USB 2.0, table 7-14: a reset is that long at least */
/* USB 2.0, 7.1.11 */
#define USB_RATE_ERROR 0.0025

static uint32_t ep_stat(uint32_t ep, bool tx) {
    return ep >> (tx ? 4 : 12) & 3;
}
static void ep_becomes(uint16_t *ep, bool tx, uint32_t stat) {
    int at = tx ? 4 : 12;
    *ep = (uint16_t)((*ep & ~(3u << at)) | stat << at);
}
static uint32_t ep_type(uint32_t ep) {
    return ep >> 9 & 3;
}

/* The transceiver has the pads. */
static bool usb_powered(const chip *c) {
    return block_on(c, B_USB) && !(c->comms.usb.cntr & PDWN);
}
static bool usb_listens(const chip *c) {
    const usb *u = &c->comms.usb;
    return usb_powered(c) && !(u->cntr & FRES) && !(u->istr & ISTR_RESET) && kernel_fs(c, B_USB);
}
static bool usb_has(const chip *c, int pad) {
    return (pad == DP || pad == DM) && usb_powered(c);
}

/* RM 45.6.1: the lowest register that has something to say */
static uint32_t usb_status(const usb *u) {
    for (uint32_t n = 0; n < USB_EPS; n++)
        if (u->ep[n] & (EP_CTR_RX | EP_CTR_TX))
            return u->istr | ISTR_CTR | (u->ep[n] & EP_CTR_RX ? ISTR_DIR : 0) | n;
    return u->istr;
}

static void usb_tell(nh_part *p, chip *c) {
    usb *u = &c->comms.usb;
    bool on = usb_status(u) & u->cntr & (ISTR_CTR | ISTR_LATCHED);
    if (on != u->calls)
        irq_line(p, c, IRQ_USB_LP, on);
    u->calls = on;
}

/* --------------------------------------------------------- the packet memory */

static uint32_t half_at(const usb *u, uint32_t at) {
    return u->ram[at >> 1 & (USB_RAM_HALVES - 1)];
}
static uint32_t byte_at(const usb *u, uint32_t at) {
    return half_at(u, at) >> 8 * (at & 1) & 0xff;
}
static void put_byte(usb *u, uint32_t at, uint32_t byte) {
    uint16_t *half = &u->ram[at >> 1 & (USB_RAM_HALVES - 1)];
    *half = (uint16_t)(at & 1 ? (*half & 0xff) | byte << 8 : (*half & 0xff00) | byte);
}
enum { ADDR_TX = 0, COUNT_TX = 2, ADDR_RX = 4, COUNT_RX = 6 };
static uint32_t entry_at(const usb *u, int n, int what) {
    return u->btable + 8 * (uint32_t)n + (uint32_t)what;
}

/* RM table 431 */
static uint32_t rx_room(uint32_t count) {
    uint32_t blocks = count >> 10 & 31;
    return count & BIT(15) ? 32 * (blocks + 1) : 2 * blocks;
}

static bool usb_fits(nh_part *p, uint32_t from, uint32_t bytes, int n) {
    if (from + bytes <= 2 * USB_RAM_HALVES && !(from & 1))
        return true;
    nh_fault(p,
             "a buffer of USB_EP%dR, %u bytes at %u, is not within the packet memory of 1024 bytes or not at an "
             "even address (RM 45.6.2)",
             n, (unsigned)bytes, (unsigned)from);
    return false;
}

/* USB 2.0, 8.3.5: what the unit writes behind the data */
static uint32_t crc16(const uint8_t *data, int length) {
    uint32_t crc = 0xffff;
    for (int i = 0; i < 8 * length; i++) {
        bool bit = (data[i >> 3] >> (i & 7) & 1) != (crc & 1);
        crc = crc >> 1 ^ (bit ? 0xa001u : 0);
    }
    return ~crc & 0xffff;
}

/* ---------------------------------------------------------------- the frames */

static void usb_frame_wait(chip *c) {
    const usb *u = &c->comms.usb;
    wait_time(c, WAIT_USB_FRAME, u->armed && !(u->cntr & FSUSP) && usb_powered(c) ? c->now + USB_FRAME : NEVER);
}

static void usb_traffic(chip *c) {
    c->comms.usb.traffic = c->now;
    c->comms.usb.suspends = false;
}

static void usb_frame_missed(nh_part *p, chip *c, int n) {
    (void)n;
    usb *u = &c->comms.usb;
    u->istr |= ISTR_ESOF;
    uint32_t lost = u->fnr >> 11 & 3;
    if (lost < 3)
        u->fnr += BIT(11);
    if (!u->suspends && c->now - u->traffic >= USB_SILENCE) {
        u->suspends = true;
        u->istr |= ISTR_SUSP;
        u->fnr &= ~FNR_LCK;
    }
    usb_frame_wait(c);
    usb_tell(p, c);
}

static void usb_wakes(chip *c) {
    usb *u = &c->comms.usb;
    if (!(u->cntr & FSUSP))
        return;
    u->istr |= ISTR_WKUP;
    u->cntr &= ~LP_MODE;
}

/* -------------------------------------------------------------- transactions */

static void usb_says(nh_part *p, chip *c, uint32_t pid, const uint8_t *data, int length) {
    uint64_t period = kernel_fs(c, B_USB);
    double off = 1e15 / (double)period / 48e6 - 1;
    if (off > USB_RATE_ERROR || off < -USB_RATE_ERROR)
        nh_fault(p,
                 "the clock of USB is %+.2f %% off, but 0.25 %% are the most (USB 2.0, 7.1.11): CRS makes HSI48 "
                 "exact enough",
                 100 * off);
    nh_msg m = {.id = pid, .bit_ps = (uint32_t)(4 * period / 1000), .length = (uint8_t)length};
    if (length)
        memcpy(m.data, data, (size_t)length);
    nh_send(p, NH_CHIP_PORT + TALK_USB, &m);
}

/* The endpoint register that a token is for, or -1 */
static int usb_meant(nh_part *p, const usb *u, uint32_t token, bool tx) {
    int found = -1;
    if (!(u->daddr & DADDR_EF) || (token & 127) != (u->daddr & 127))
        return -1;
    for (int n = 0; n < USB_EPS; n++) {
        if ((u->ep[n] & 15) != (token >> 7 & 15) || ep_stat(u->ep[n], tx) == STAT_DISABLED)
            continue;
        if (found >= 0)
            nh_fault(p, "USB_EP%dR and USB_EP%dR are both enabled for endpoint %u (RM 45.6.1: undefined)", found, n,
                     (unsigned)(u->ep[n] & 15));
        else
            found = n;
    }
    return found;
}

static void usb_in(nh_part *p, chip *c, int n) {
    usb *u = &c->comms.usb;
    uint32_t stat = ep_stat(u->ep[n], true);
    if (stat != STAT_VALID) {
        usb_says(p, c, stat == STAT_STALL ? NH_USB_STALL : NH_USB_NAK, NULL, 0);
        return;
    }
    uint32_t from = half_at(u, entry_at(u, n, ADDR_TX)), count = half_at(u, entry_at(u, n, COUNT_TX)) & 0x3ff;
    uint8_t data[64];
    if (count > sizeof data) {
        nh_fault(p, "COUNT%d_TX is %u, but a packet has 64 bytes at the most (USB 2.0, 5.8.3)", n, (unsigned)count);
        return;
    }
    if (!usb_fits(p, from, count, n))
        return;
    for (uint32_t i = 0; i < count; i++)
        data[i] = (uint8_t)byte_at(u, from + i);
    u->sends = (uint8_t)(n + 1);
    usb_says(p, c, u->ep[n] & EP_DTOG_TX ? NH_USB_DATA1 : NH_USB_DATA0, data, (int)count);
}

/* What came is good. Once the acknowledge is out the program is told, see usb_sent(). */
static void usb_accepts(nh_part *p, chip *c, int n, bool setup) {
    c->comms.usb.takes = (uint8_t)(n + 1);
    c->comms.usb.takes_setup = setup;
    usb_says(p, c, NH_USB_ACK, NULL, 0);
}

static void usb_out(nh_part *p, chip *c, int n, bool setup, const nh_msg *m) {
    usb *u = &c->comms.usb;
    uint16_t *ep = &u->ep[n];
    uint32_t stat = ep_stat(*ep, false);
    if (setup) {
        /* RM 45.6.1 says that one gets no answer while the endpoint is at NAK, RM 45.5.2 that it passes. The
         * second is so: TinyUSB, which runs on boards with this chip, leaves the endpoint at NAK for good. */
        if (*ep & EP_CTR_RX)
            return;
    } else if (stat != STAT_VALID) {
        usb_says(p, c, stat == STAT_STALL ? NH_USB_STALL : NH_USB_NAK, NULL, 0);
        return;
    } else if (((m->id & 0xff) == NH_USB_DATA1) != !!(*ep & EP_DTOG_RX)) {
        usb_says(p, c, NH_USB_ACK, NULL, 0); /* the same once more */
        return;
    }
    bool status = ep_type(*ep) == TYPE_CONTROL && *ep & EP_KIND;
    uint32_t to = half_at(u, entry_at(u, n, ADDR_RX)), at = entry_at(u, n, COUNT_RX), count = half_at(u, at);
    uint32_t room = rx_room(count), crc = crc16(m->data, m->length);
    if (!usb_fits(p, to, room, n))
        return;
    for (uint32_t i = 0; i < m->length + 2u && i < room; i++)
        put_byte(u, to + i, i < m->length ? m->data[i] : crc >> 8 * (i - m->length) & 0xff);
    if (m->length > room || (!setup && status && m->length)) {
        usb_says(p, c, NH_USB_STALL, NULL, 0);
        return;
    }
    u->ram[at >> 1 & (USB_RAM_HALVES - 1)] = (uint16_t)((count & 0xfc00) | m->length);
    usb_accepts(p, c, n, setup);
}

static void usb_sent(nh_part *p, chip *c, const nh_msg *m) {
    usb *u = &c->comms.usb;
    if (m->id != NH_USB_ACK || !u->takes)
        return;
    uint16_t *ep = &u->ep[u->takes - 1];
    u->takes = 0;
    if (u->takes_setup) {
        /* RM 45.5.2; the first data packet after it is DATA1 both ways */
        *ep |= EP_DTOG_RX | EP_DTOG_TX | EP_SETUP;
        ep_becomes(ep, true, STAT_NAK);
    } else {
        *ep = (uint16_t)((*ep ^ EP_DTOG_RX) & ~EP_SETUP);
    }
    ep_becomes(ep, false, STAT_NAK);
    *ep |= EP_CTR_RX;
    usb_tell(p, c);
}

static void usb_token(nh_part *p, chip *c, uint32_t pid, uint32_t token) {
    usb *u = &c->comms.usb;
    int n = usb_meant(p, u, token, pid == NH_USB_IN);
    if (n < 0 || (pid == NH_USB_SETUP && ep_type(u->ep[n]) != TYPE_CONTROL))
        return;
    if (pid == NH_USB_IN) {
        usb_in(p, c, n);
    } else {
        u->token = (uint8_t)(n + 1);
        u->token_setup = pid == NH_USB_SETUP;
    }
}

static void usb_heard(nh_part *p, chip *c, const nh_msg *m) {
    usb *u = &c->comms.usb;
    uint32_t pid = m->id & 0xff;
    if (!usb_powered(c) || !kernel_fs(c, B_USB))
        return;
    usb_traffic(c);
    usb_wakes(c);
    if (!usb_listens(c)) {
        usb_tell(p, c);
        return;
    }
    int token = u->token - 1, sends = u->sends - 1;
    u->token = u->sends = 0;
    if (m->flags & NH_BAD) {
        u->istr |= ISTR_ERR;
    } else if (pid == NH_USB_SOF) {
        u->locks += u->locks < 2;
        u->fnr = (m->id >> 8 & 0x7ff) | (u->locks == 2 ? FNR_LCK : 0);
        u->istr |= ISTR_SOF;
        usb_frame_wait(c);
        crs_sync(p, c, SYNC_OF_USB);
    } else if (pid == NH_USB_OUT || pid == NH_USB_IN || pid == NH_USB_SETUP) {
        usb_token(p, c, pid, m->id >> 8);
    } else if ((pid == NH_USB_DATA0 || pid == NH_USB_DATA1) && token >= 0) {
        usb_out(p, c, token, u->token_setup, m);
    } else if (pid == NH_USB_ACK && sends >= 0) {
        uint16_t *ep = &u->ep[sends];
        *ep ^= EP_DTOG_TX;
        ep_becomes(ep, true, STAT_NAK);
        *ep |= EP_CTR_TX;
        sends = -1;
    }
    if (sends >= 0) /* no answer to what was sent */
        u->istr |= ISTR_ERR;
    usb_tell(p, c);
}

/* ----------------------------------------------------------------- the wires */

/* What a reset of the bus does, and FRES */
static void usb_forget(chip *c) {
    usb *u = &c->comms.usb;
    for (int n = 0; n < USB_EPS; n++)
        u->ep[n] &= EP_CTR_RX | EP_CTR_TX;
    u->daddr = 0;
    u->token = u->sends = u->takes = u->locks = 0;
    u->fnr = 0;
    u->armed = true;
    usb_traffic(c);
    u->istr |= ISTR_RESET;
    usb_frame_wait(c);
}

static void usb_reset_due(nh_part *p, chip *c, int n) {
    (void)n;
    usb_wakes(c);
    usb_forget(c);
    usb_tell(p, c);
}

/* Both wires low is a reset; in a suspended device any change of them is a sign of life. */
static void usb_line(nh_part *p, chip *c) {
    bool low = usb_powered(c) && !(c->comms.usb.cntr & FRES) && !(c->raw[0] & (BIT(DP) | BIT(DM)));
    wait_time(c, WAIT_USB_RESET, low ? c->now + USB_SE0 : NEVER);
    if (!(c->raw[0] & BIT(DP)) && usb_powered(c))
        usb_wakes(c);
    usb_tell(p, c);
}

static void usb_wire(nh_part *p, chip *c) {
    usb *u = &c->comms.usb;
    bool on = usb_powered(c), pulls = on && u->bcdr & DPPU;
    if (pulls != u->pulls)
        nh_tune(p, ELEM_USB_PULL_CLOSED, pulls);
    u->pulls = pulls;
    if (!talk_attach(p, c, TALK_USB, on ? NH_USBFS : NH_NO_PORT, c->pin_of[DP], c->pin_of[DM], NH_NOWHERE))
        return;
    u->takes = 0;
    port_refresh(p, c, 0);
    usb_line(p, c);
    usb_frame_wait(c);
}

/* ------------------------------------------------------------- the registers */

static void usb_reset(nh_part *p, chip *c, int n) {
    (void)n;
    usb *u = &c->comms.usb;
    bool called = u->calls, pulls = u->pulls;
    uint16_t ram[USB_RAM_HALVES];
    memcpy(ram, u->ram, sizeof ram); /* a memory, which no reset clears */
    *u = (usb){.cntr = PDWN | FRES, .calls = called, .pulls = pulls};
    memcpy(u->ram, ram, sizeof ram);
    usb_wire(p, c);
    usb_tell(p, c);
}

static void usb_clock(nh_part *p, chip *c, int n) {
    (void)n;
    usb_wire(p, c);
}

static uint32_t usb_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const usb *u = &c->comms.usb;
    uint32_t value = 0;
    switch (reg & ~3u) {
    case USB_CNTR:
        value = u->cntr;
        break;
    case USB_ISTR:
        value = usb_status(u);
        break;
    case USB_FNR:
        value = u->fnr | (usb_powered(c) ? (c->raw[0] >> DP & 1) << 15 | (c->raw[0] >> DM & 1) << 14 : 0);
        break;
    case USB_DADDR:
        value = u->daddr;
        break;
    case USB_BTABLE:
        value = u->btable;
        break;
    case USB_LPMCSR:
        break;
    case USB_BCDR:
        value = u->bcdr;
        break;
    default:
        if (reg >= 4 * USB_EPS) {
            no_register(p, "USB", reg);
            return 0;
        }
        value = u->ep[reg >> 2];
    }
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void usb_write_ep(nh_part *p, chip *c, int n, uint32_t value) {
    usb *u = &c->comms.usb;
    uint32_t old = u->ep[n], cleared = ~value & (EP_CTR_RX | EP_CTR_TX);
    if (u->cntr & FRES)
        return; /* RM 45.6.1: held as after a reset */
    uint32_t now = ((old ^ (value & EP_TOGGLES)) & ~(EP_PLAIN | cleared)) | (value & EP_PLAIN);
    bool used = ep_stat(now, true) || ep_stat(now, false);
    if (used && (ep_type(now) == TYPE_ISO || (ep_type(now) == TYPE_BULK && now & EP_KIND)))
        refuse(p, "isochronous and double-buffered endpoints of USB (EP_TYPE, EP_KIND in USB_EPnR)");
    u->ep[n] = (uint16_t)now;
}

static void usb_write_cntr(nh_part *p, chip *c, uint32_t value) {
    usb *u = &c->comms.usb;
    uint32_t old = u->cntr;
    if (value & CNTR_REFUSED)
        refuse(p, "waking up the computer (RESUME, L1RESUME in USB_CNTR)");
    u->cntr = value & 0xffbf & ~CNTR_REFUSED;
    if (u->cntr & FRES)
        usb_forget(c);
    if (old & FRES && !(u->cntr & (FRES | PDWN)) && !kernel_fs(c, B_USB))
        nh_fault(p, "USB is started without its clock of 48 MHz (CLK48SEL in RCC_CCIPR, HSI48ON in RCC_CRRCR)");
    if ((old ^ u->cntr) & FSUSP) {
        usb_traffic(c);
        u->fnr &= ~(3u << 11);
        usb_frame_wait(c);
    }
    usb_wire(p, c);
    if ((old ^ u->cntr) & FRES)
        usb_line(p, c);
}

static void usb_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    usb *u = &c->comms.usb;
    if (bytes == 1)
        nh_fault(p, "a register of USB is written 8 bits wide (RM 45.6: half-words or words)");
    value &= 0xffff;
    switch (reg) {
    case USB_CNTR:
        usb_write_cntr(p, c, value);
        break;
    case USB_ISTR:
        u->istr &= value & ISTR_LATCHED;
        break;
    case USB_FNR:
        break;
    case USB_DADDR:
        u->daddr = (uint8_t)value;
        break;
    case USB_BTABLE:
        u->btable = value & 0xfff8;
        break;
    case USB_LPMCSR:
        if (value & 3)
            refuse(p, "link power management of USB (USB_LPMCSR)");
        break;
    case USB_BCDR:
        if (value & 15)
            refuse(p, "detection of battery chargers (USB_BCDR)");
        u->bcdr = value & DPPU;
        usb_wire(p, c);
        break;
    default:
        if (reg & 3 || reg >= 4 * USB_EPS)
            no_register(p, "USB", reg);
        else
            usb_write_ep(p, c, (int)(reg >> 2), value);
    }
    usb_tell(p, c);
}

static const block_kind usb_kind = {.read = usb_read, .write = usb_write, .reset = usb_reset, .clock = usb_clock};

/* RM 45.3: "2 x 16 bits / word" */
static uint32_t usbram_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const usb *u = &c->comms.usb;
    stays(p, c, NEVER);
    return (half_at(u, reg & ~3u) | half_at(u, (reg & ~3u) + 2) << 16) >> 8 * (reg & 3) & lanes(bytes);
}

static void usbram_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    usb *u = &c->comms.usb;
    if (bytes == 1) {
        refuse(p, "writing single bytes to the packet memory of USB");
        return;
    }
    u->ram[reg >> 1] = (uint16_t)value;
    if (bytes == 4)
        u->ram[(reg >> 1) + 1] = (uint16_t)(value >> 16);
}

static const block_kind usbram_kind = {.read = usbram_read, .write = usbram_write};
