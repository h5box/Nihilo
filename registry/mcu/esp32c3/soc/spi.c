/* spi.c - GP-SPI2 as a controller that exchanges what lies in its buffer (TRM 27.5.5.1), both ways at
 * once. Select lines, phases for commands and addresses, two or four data lines, DMA and the role of a
 * target are left out.
 *
 * The bits go over the wire as messages of the runtime, at most 32 of them in one. */

/* Offsets / 4 */
enum {
    SPI_CMD,
    SPI_CTRL = 0x08 / 4,
    SPI_CLOCK,
    SPI_USER,
    SPI_LENGTH = 0x1c / 4,
    SPI_MISC,
    SPI_DMA_CONF = 0x30 / 4,
    SPI_ENA,
    SPI_CLR,
    SPI_RAW,
    SPI_ST,
    SPI_W = 0x98 / 4, /* 16 of them */
    SPI_SLAVE = 0xe0 / 4,
    SPI_GATE = 0xe8 / 4,
};
#define SPI_BUFFER 64 /* bytes */
/* SPI_CMD */
#define SPI_UPDATE BIT(23)
#define SPI_USR BIT(24)
/* SPI_CTRL */
#define SPI_RD_LSB BIT(25)
#define SPI_WR_LSB BIT(26)
#define SPI_CLK_EQU BIT(31)
/* SPI_USER */
#define SPI_DOUTDIN BIT(0)
#define SPI_CS_HOLD BIT(6)
#define SPI_CS_SETUP BIT(7)
#define SPI_CK_OUT_EDGE BIT(9)
#define SPI_USR_MOSI BIT(27)
#define SPI_USR_MISO BIT(28)
#define SPI_USR_COMMAND BIT(31)
#define SPI_USER_CAN                                                                                                   \
    (SPI_DOUTDIN | SPI_CS_HOLD | SPI_CS_SETUP | SPI_CK_OUT_EDGE | SPI_USR_MOSI | SPI_USR_MISO | SPI_USR_COMMAND)
#define SPI_CK_IDLE_EDGE BIT(29) /* SPI_MISC */
#define SPI_TRANS_DONE BIT(12)   /* the interrupt */

static const reg spi_regs[] = {
    {SPI_CMD, 1, PLAIN, 0, SPI_UPDATE | SPI_USR, "SPI_CMD_REG"},
    {SPI_W, SPI_BUFFER / 4, PLAIN, 0, ~0u, "SPI_Wn_REG"},
    {SPI_CTRL, 1, PLAIN, 0x3c0000, SPI_RD_LSB | SPI_WR_LSB, "SPI_CTRL_REG"},
    {SPI_CLOCK, 1, PLAIN, 0x80003043, SPI_CLK_EQU | 0x3fffff, "SPI_CLOCK_REG"},
    {SPI_USER, 1, PLAIN, 0x800000c0, SPI_USER_CAN, "SPI_USER_REG"},
    {SPI_LENGTH, 1, PLAIN, 0, 0x3ffff, "SPI_MS_DLEN_REG"},
    {SPI_MISC, 1, PLAIN, 0x3e, SPI_CK_IDLE_EDGE | 0x3f, "SPI_MISC_REG"},
    {SPI_DMA_CONF, 1, PLAIN, 0, 7u << 29, "SPI_DMA_CONF_REG"},
    {SPI_ENA, 1, PLAIN, 0, SPI_TRANS_DONE, "SPI_DMA_INT_ENA_REG"},
    {SPI_CLR, 1, ACTS, 0, ~0u, "SPI_DMA_INT_CLR_REG"},
    {SPI_RAW, 1, PLAIN, 0, 0, "SPI_DMA_INT_RAW_REG"},
    {SPI_ST, 1, SHOWN, 0, 0, "SPI_DMA_INT_ST_REG"},
    {SPI_SLAVE, 1, PLAIN, 0x2800000, 0, "SPI_SLAVE_REG"},
    {SPI_GATE, 1, PLAIN, 0, 7, "SPI_CLK_GATE_REG"},
};

static void spi_irqs(chip *c) {
    source(c, SOURCE_SPI2, c->spi.r[SPI_RAW] & c->spi.r[SPI_ENA]);
}

/* Both lines as they are between transfers. MOSI: SPI_D_POL, which is 1 after a reset. */
static output spi_output(const chip *c, uint32_t signal) {
    return (output){true, true, signal == SIGNAL_SPI_D || c->spi.r[SPI_MISC] & SPI_CK_IDLE_EDGE};
}

/* ---------------------------------------------------------------- the pins */

static int pad_with(const chip *c, uint32_t signal) {
    for (int pad = 0; pad < PADS; pad++)
        if (BONDED & BIT(pad) && pad_in_matrix(c, pad) && (c->gpio[GPIO_OUT_SEL + pad] & 0xff) == signal &&
            c->drive[pad] != NH_Z)
            return pad;
    return NO_PAD;
}

static int spi_pin(int pad) {
    return pad == NO_PAD || !(BONDED & BIT(pad)) ? NH_NOWHERE : pin_of_pad[pad];
}

static void spi_attach(nh_part *p, chip *c) {
    static const listener answers = {.signal = SIGNAL_SPI_Q, .direct = NO_PAD};
    bool level;
    int miso = input_pad(c, &answers, &level);
    if (miso != NO_PAD && !(c->mux[MUX_PAD + miso] & FUN_IE)) {
        nh_fault(p, "IO%d is to hear the answers over SPI, but its input is off (FUN_IE)", miso);
        miso = NO_PAD;
    }
    int pins[4] = {spi_pin(pad_with(c, SIGNAL_SPI_CLK)), spi_pin(pad_with(c, SIGNAL_SPI_D)), spi_pin(miso), NH_NOWHERE};
    if (c->spi.attached && !memcmp(pins, c->spi.pins, sizeof pins))
        return;
    memcpy(c->spi.pins, pins, sizeof pins);
    c->spi.attached = pins[0] != NH_NOWHERE;
    nh_attach(p, SPI_PORT, c->spi.attached ? NH_SPI : NH_NO_PORT, pins);
    if (!c->spi.attached)
        nh_fault(p, "SPI2 sends, but no pin puts out its clock");
}

/* ------------------------------------------------------------- a transfer */

/* TRM 27.7: length of a bit, or 0 */
static uint32_t spi_bit(nh_part *p, const chip *c) {
    uint32_t clock = c->spi.r[SPI_CLOCK], from = c->spi.r[SPI_GATE] & 4 ? 12500 : XTAL_PS;
    if ((c->spi.r[SPI_GATE] & 3) != 3) {
        nh_fault(p, "SPI2 is started without its clock (SPI_CLK_GATE_REG)");
        return 0;
    }
    if (clock & SPI_CLK_EQU)
        return from;
    uint32_t low = clock & 63, high = clock >> 6 & 63, n = clock >> 12 & 63, before = clock >> 18 & 15;
    if (!n || low != n || high != (n + 1) / 2 - 1) {
        nh_fault(p, "SPI_CLOCK_REG: of a period of %u the manual wants L = %u and H = %u (TRM register 27.12)",
                 (unsigned)n + 1, (unsigned)n, (unsigned)(n + 1) / 2 - 1);
        return 0;
    }
    return from * (n + 1) * (before + 1);
}

/* The buffer begins with the lowest byte of the first word. */
static uint32_t spi_shift(uint32_t at) {
    return 8 * (at & 3);
}

static void spi_send(nh_part *p, chip *c) {
    uint32_t bytes = c->spi.bytes - c->spi.said, value = 0;
    bytes = bytes < 4 ? bytes : 4;
    for (uint32_t i = 0; i < bytes; i++) {
        uint32_t at = c->spi.said++, byte = c->spi.r[SPI_W + at / 4] >> spi_shift(at) & 0xff;
        value |= byte << 8 * (c->spi.flags & NH_LSB ? i : bytes - 1 - i);
    }
    nh_msg m = nh_spi_word(value, (int)(8 * bytes), c->spi.bit_ps, c->spi.flags);
    m.length = (uint8_t)bytes;
    nh_send(p, SPI_PORT, &m);
}

static void spi_sent(nh_part *p, chip *c) {
    if (c->spi.said < c->spi.bytes)
        spi_send(p, c);
}

static void spi_heard(chip *c, const nh_msg *m) {
    uint32_t value = nh_value(m), bytes = m->bits / 8u;
    for (uint32_t i = 0; i < bytes; i++) {
        uint32_t at = c->spi.got++, *word = &c->spi.r[SPI_W + at / 4];
        uint32_t byte = value >> 8 * (m->flags & NH_LSB ? i : bytes - 1 - i) & 0xff;
        *word = (*word & ~(0xffu << spi_shift(at))) | byte << spi_shift(at);
    }
    if (c->spi.got < c->spi.bytes)
        return;
    c->spi.r[SPI_CMD] &= ~SPI_USR;
    c->spi.r[SPI_RAW] |= SPI_TRANS_DONE;
    spi_irqs(c);
}

static void spi_begin(nh_part *p, chip *c) {
    const uint32_t *r = c->spi.r;
    uint32_t user = r[SPI_USER], both = SPI_RD_LSB | SPI_WR_LSB, bits = r[SPI_LENGTH] + 1;
    c->spi.r[SPI_CMD] &= ~SPI_USR;
    if (c->spi.stale)
        nh_fault(p, "SPI2 is started, but its settings wait for SPI_UPDATE (TRM register 27.1)");
    if ((user & (SPI_DOUTDIN | SPI_USR_MOSI | SPI_USR_MISO)) != (SPI_DOUTDIN | SPI_USR_MOSI | SPI_USR_MISO)) {
        refuse(p, "a transfer of SPI2 in one direction");
        return;
    }
    if (user & (SPI_CS_HOLD | SPI_CS_SETUP | SPI_USR_COMMAND)) {
        refuse(p, "a command or a time before and after the data in SPI2");
        return;
    }
    if (bits % 8 || bits > 8 * SPI_BUFFER || (r[SPI_CTRL] & both) % both) {
        refuse(p, "a transfer of SPI2 with parts of bytes, more than 64 of them, or two orders of bits");
        return;
    }
    c->spi.bit_ps = spi_bit(p, c);
    if (!c->spi.bit_ps)
        return;
    spi_attach(p, c);
    if (!c->spi.attached)
        return;
    bool high = r[SPI_MISC] & SPI_CK_IDLE_EDGE, out = user & SPI_CK_OUT_EDGE; /* TRM table 27.7-1 */
    c->spi.flags = (uint8_t)((high ? NH_CPOL : 0) | (high != out ? NH_CPHA : 0) | (r[SPI_CTRL] & both ? NH_LSB : 0));
    c->spi.bytes = bits / 8;
    c->spi.said = c->spi.got = 0;
    c->spi.r[SPI_CMD] |= SPI_USR;
    spi_send(p, c);
    spi_sent(p, c); /* the next one waits behind it, so that there is no gap */
}

static void spi_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->spi.r;
    bool busy = (at == SPI_CMD ? old : r[SPI_CMD]) & SPI_USR;
    if (at == SPI_CLR) {
        r[SPI_RAW] &= ~value;
    } else if (busy && at != SPI_ENA) {
        nh_fault(p, "a register of SPI2 is written while a transfer runs");
        if (at == SPI_CMD)
            r[at] = old;
    } else if (at == SPI_CMD) {
        r[at] = value & ~SPI_UPDATE;
        if (value & SPI_UPDATE)
            c->spi.stale = false;
        if (value & SPI_USR)
            spi_begin(p, c);
    } else if (at == SPI_CTRL || at == SPI_CLOCK || at == SPI_USER || at == SPI_LENGTH || at == SPI_MISC) {
        c->spi.stale = c->spi.stale || old != value;
        signal_changed(p, c, SIGNAL_SPI_CLK);
    }
    spi_irqs(c);
}

static void spi_reset(nh_part *p, chip *c) {
    static const int none[4] = {NH_NOWHERE, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE};
    if (c->spi.attached)
        nh_attach(p, SPI_PORT, NH_NO_PORT, none);
    c->spi.attached = c->spi.stale = false;
    signal_changed(p, c, SIGNAL_SPI_CLK);
    spi_irqs(c);
}
