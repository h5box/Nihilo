/* flash.c - the way to the flash beside the chip (DS 2.6.3 and 4.10): the cache XIP, and SSI, which sends a command to
 * the flash for each line that is not in there, or what a program writes into its FIFO.
 *
 * The flash itself is part of this model, a W25Q16JV: its bytes are those of the firmware, and the wires to the part
 * on the board carry nothing. SSI is modelled as far as the ROM and the second stages of the SDK for flash memories
 * by Winbond need it. Its interrupts, its DMA requests, DDR and the streaming of XIP are left out. The parts of a
 * transfer over several wires are not looked at one by one: it takes its clocks and has its effect. */

enum {
    SSI_CTRLR0 = 0x00,
    SSI_CTRLR1 = 0x04,
    SSI_SSIENR = 0x08,
    SSI_MWCR = 0x0c,
    SSI_SER = 0x10,
    SSI_BAUDR = 0x14,
    SSI_TXFTLR = 0x18,
    SSI_RXFTLR = 0x1c,
    SSI_TXFLR = 0x20,
    SSI_RXFLR = 0x24,
    SSI_SR = 0x28,
    SSI_IMR = 0x2c,
    SSI_ISR = 0x30,
    SSI_RISR = 0x34,
    SSI_ICR = 0x48,
    SSI_DMACR = 0x4c,
    SSI_DMATDLR = 0x50,
    SSI_DMARDLR = 0x54,
    SSI_IDR = 0x58,
    SSI_VERSION = 0x5c,
    SSI_DR0 = 0x60,
    SSI_DR_END = 0xf0,
    SSI_SAMPLE = 0xf0,
    SSI_SPI = 0xf4,
    SSI_EDGE = 0xf8,
};

/* Commands of the flash, W25Q16JV, Revision H, 8.1 */
enum {
    WRITE_STATUS1 = 0x01,
    READ_DATA = 0x03,
    WRITE_DISABLE = 0x04,
    READ_STATUS1 = 0x05,
    WRITE_ENABLE = 0x06,
    FAST_READ = 0x0b,
    READ_STATUS3 = 0x15,
    WRITE_STATUS2 = 0x31,
    READ_STATUS2 = 0x35,
    UNIQUE_NUMBER = 0x4b,
    JEDEC_NUMBER = 0x9f,
    FAST_READ_DUAL = 0xbb,
    FAST_READ_QUAD = 0xeb,
    NOTHING = 0xff,
};
/* The number that it answers with: Winbond, 2 MB */
static const uint8_t jedec[] = {0xef, 0x40, 0x15};
/* Status register 2 with the bit QE, which is fixed at 1 in the parts ordered with IQ (7.1.4) */
#define STATUS2 0x02u

/* ------------------------------------------------------------ the flash */

/* A byte over one wire each way. Returns what the flash sends meanwhile. */
static uint8_t memory_shifts(nh_part *p, chip *c, uint8_t in) {
    uint32_t n = c->memory.bytes++;
    uint8_t out = 0xff;
    if (!n) {
        c->memory.command = in;
        c->memory.address = 0;
        return out;
    }
    switch (c->memory.command) {
    case JEDEC_NUMBER:
        return n <= sizeof jedec ? jedec[n - 1] : 0;
    case UNIQUE_NUMBER: /* behind four bytes of nothing: any number that differs in a chain */
        return n <= 4   ? out
               : n <= 8 ? (uint8_t)(0x4e494850u >> 8 * (8 - n))
                        : (uint8_t)((0x5eed0000u + (uint32_t)nh_node(p)) >> 8 * ((12 - n) & 3));
    case READ_STATUS1:
        return c->memory.enabled ? 2 : 0;
    case READ_STATUS2:
        return STATUS2;
    case READ_STATUS3:
        return 0x60;
    case READ_DATA:
    case FAST_READ:
        if (n <= 3) {
            c->memory.address = c->memory.address << 8 | in;
        } else if (n > 4 || c->memory.command == READ_DATA) {
            nh_flash_load(p, FLASH_BASE + (c->memory.address++ & (FLASH_BYTES - 1)), &out, 1);
        }
        return out;
    case WRITE_STATUS1:
    case WRITE_STATUS2: /* what a second stage sets, QE, is set already */
        if (!c->memory.enabled)
            nh_fault(p, "the status of the flash is written without WRITE ENABLE (06h) before: it ignores that");
        return out;
    case WRITE_ENABLE:
    case WRITE_DISABLE:
    case NOTHING:
        return out;
    }
    if (n == 1)
        nh_fault(p,
                 "the command %02Xh to the flash through SSI is not modelled: those to read it, its number and its "
                 "status are, and the functions of the ROM erase and program",
                 (unsigned)c->memory.command);
    return out;
}

/* Its select line has gone high. */
static void memory_released(chip *c) {
    if (c->memory.bytes == 1 && c->memory.command == WRITE_ENABLE)
        c->memory.enabled = true;
    else if (c->memory.command == WRITE_DISABLE || c->memory.command == WRITE_STATUS1 ||
             c->memory.command == WRITE_STATUS2)
        c->memory.enabled = false;
    c->memory.bytes = 0;
}

/* ------------------------------------------------------- the cache and XIP */

enum { FRF_STANDARD, FRF_DUAL, FRF_QUAD };
enum { MODE_BOTH, MODE_SEND, MODE_RECEIVE, MODE_EEPROM }; /* TMOD */

static uint32_t ssi_frames(const chip *c) {
    return c->ssi.ctrlr0 >> 21 & 3;
}

/* A transfer as SSI_SPI_CTRLR0 describes it: a command, an address with what follows it, clocks to wait, and one word.
 * What it takes, in clocks of the flash. */
static uint32_t transfer_clocks(const chip *c) {
    static const uint8_t command_bits[] = {0, 4, 8, 16};
    uint32_t spi = c->ssi.spi, wires = 1u << ssi_frames(c), type = spi & 3;
    uint32_t command = command_bits[spi >> 8 & 3] / (wires > 1 && type >= 2 ? wires : 1);
    uint32_t address = 4 * (spi >> 2 & 15) / (wires > 1 && type >= 1 ? wires : 1);
    return command + address + (spi >> 11 & 31) + (BIT(5) - 1 + wires) / wires;
}

/* Whether the flash understands what SSI sends it for each word. A word comes with its first byte in the upper bits,
 * which XIP puts right. */
static bool transfer_works(const chip *c) {
    uint32_t spi = c->ssi.spi, frames = ssi_frames(c), command = spi >> 24, waits = spi >> 11 & 31;
    uint32_t length = spi >> 8 & 3, address = 4 * (spi >> 2 & 15), type = spi & 3;
    if (!c->ssi.on || !(c->ssi.ser & 1) || c->ssi.forced != SELECT_BY_SSI || (c->ssi.ctrlr0 >> 8 & 3) != MODE_EEPROM ||
        (c->ssi.ctrlr0 >> 16 & 31) != 31 || c->ssi.ctrlr1 || spi >> 16 & 7)
        return false;
    if (c->memory.continuous) /* M7-0 = A0h goes on with the address alone, and XIP_CMD is what follows that */
        return frames == FRF_QUAD && !length && address == 32 && type == 2 && waits == 4 && (command & 0x30) == 0x20;
    if (length != 2)
        return false;
    switch (command) {
    case READ_DATA:
        return frames == FRF_STANDARD && address == 24 && !waits;
    case FAST_READ:
        return frames == FRF_STANDARD && address == 24 && waits == 8;
    case FAST_READ_DUAL: /* the clocks to wait may be a part of the address: M7-0 */
        return frames == FRF_DUAL && type == 1 && address / 2 + waits == 16 && address >= 24;
    case FAST_READ_QUAD:
        return frames == FRF_QUAD && type == 1 && address / 4 + waits == 12 && address >= 24;
    }
    return false;
}

/* Cycles of clk_sys that a word takes. What goes by beside the clocks of the transfer has been measured on a real chip
 * with six clocks for a transfer over one wire and two over two (xip_word_ in
 * examples/truth/records/rp2040-exact-silicon-b2.txt). ESTIMATE: over four it is what it is over two. */
static uint32_t word_takes(const chip *c) {
    uint32_t beside = ssi_frames(c) == FRF_STANDARD ? 4 * c->ssi.baud : c->ssi.baud + 7;
    return transfer_clocks(c) * c->ssi.baud + beside;
}
/* Often enough to notice that the core has fetched something that is not there */
#define XIP_LOOKS NH_MS

/* What a word takes that is not in the cache. The cache has lines of two words, and a real chip only fetches the one
 * that is missing, so to the core they are lines of one. While the flash cannot be read, the runtime notices whether
 * the core needs it. */
static void xip_look(nh_part *p, chip *c) {
    bool reads = transfer_works(c);
    uint32_t fill = reads ? word_takes(c) : 1;
    if (fill > NH_FILL_MAX) {
        nh_fault(p,
                 "SSI reads the flash with a clock so slow that a word takes %u cycles of clk_sys; the "
                 "model knows at most %u",
                 (unsigned)fill, NH_FILL_MAX);
        fill = NH_FILL_MAX;
    }
    if (reads && hertz_of(c->clk.period[CLK_SYS]) / c->ssi.baud > (c->ssi.spi >> 24 == READ_DATA ? 50e6 : 133e6) + 1e3)
        nh_fault(p, "SSI reads the flash with %.0f MHz, more than the %d MHz that a W25Q16JV can do (its 9.6)",
                 hertz_of(c->clk.period[CLK_SYS]) / c->ssi.baud / 1e6, c->ssi.spi >> 24 == READ_DATA ? 50 : 133);
    if (fill != c->ssi.fill) {
        c->ssi.fill = fill;
        nh_core_cache(p, &c->lines, sizeof c->lines, fill);
    }
    if (reads == c->ssi.reads)
        return;
    c->ssi.reads = reads;
    nh_flash_waits(p, reads ? 0 : c->now + XIP_LOOKS);
    wait_time(c, WAIT_XIP, reads ? NH_NEVER : c->now + XIP_LOOKS);
}

static void xip_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (!c->held && !c->core.cpu.flash_until)
        nh_fault(p,
                 "the program needs the flash while SSI is not set to read it%s: a wrong instruction or number on "
                 "the chip. What runs meanwhile has to stand in RAM",
                 c->flash.now ? ", for the ROM erases or programs" : "");
    nh_flash_waits(p, c->now + XIP_LOOKS);
    wait_time(c, WAIT_XIP, c->now + XIP_LOOKS);
}

/* What calls.c tells when an interrupt takes the core out of the ROM, and when it is back. Nothing needs to be done:
 * the ROM only erases and programs while XIP does not work, and that is watched all the time. */
static void flash_watches(nh_part *p, chip *c) {
    (void)p, (void)c;
}
static void flash_watched(nh_part *p, chip *c) {
    (void)p, (void)c;
}
static void flash_unwatched(nh_part *p, const chip *c) {
    (void)p, (void)c;
}

/* After a reset of the chip, while its core stands */
static void xip_starts(nh_part *p, chip *c) {
    memset(&c->lines, 0, sizeof c->lines);
    c->ssi.fill = 1;
    nh_core_cache(p, &c->lines, sizeof c->lines, c->ssi.fill);
    nh_flash_waits(p, c->now + XIP_LOOKS);
    wait_time(c, WAIT_XIP, c->now + XIP_LOOKS);
}

static void xip_flush(nh_part *p, chip *c) {
    memset(&c->lines, 0, sizeof c->lines);
    nh_core_cache(p, &c->lines, sizeof c->lines, c->ssi.fill);
}

/* ------------------------------------------------------------------- SSI */

static bool memory_selected(const chip *c) {
    return c->ssi.forced == SELECT_LOW || (c->ssi.forced == SELECT_BY_SSI && c->ssi.shifts);
}

/* The next frame, if there is one */
static void ssi_goes_on(chip *c) {
    if (!c->ssi.on || !(c->ssi.ser & 1) || !c->ssi.tx.filled) {
        bool was = memory_selected(c);
        c->ssi.shifts = false;
        if (was && !memory_selected(c))
            memory_released(c);
        return;
    }
    c->ssi.shifts = true;
    wait_cycle(c, WAIT_SSI, c->cycle + ((c->ssi.ctrlr0 >> 16 & 31) + 1) * c->ssi.baud);
}

/* A transfer with a command and an address over several wires, DS 4.10.10.4: only what the second stage does to put the
 * flash into the mode without commands */
static void ssi_reads(nh_part *p, chip *c) {
    uint32_t command = c->ssi.tx.word[c->ssi.tx.first], address = c->ssi.tx.word[(c->ssi.tx.first + 1) % SSI_DEEP],
             word = 0;
    memset(&c->ssi.tx, 0, sizeof c->ssi.tx);
    if (command != FAST_READ_QUAD || ssi_frames(c) != FRF_QUAD || (c->ssi.spi >> 2 & 15) != 8 ||
        (c->ssi.spi >> 8 & 3) != 2) {
        refuse(p, "a transfer of SSI over several wires other than EBh with 24 bits of address and 8 of mode");
        return;
    }
    c->memory.continuous = (address & 0x30) == 0x20;
    nh_flash_load(p, FLASH_BASE + (address >> 8 & (FLASH_BYTES - 1)), &word, 4);
    c->ssi.rx.word[(c->ssi.rx.first + c->ssi.rx.filled++) % SSI_DEEP] = __builtin_bswap32(word);
    c->ssi.shifts = true;
    wait_cycle(c, WAIT_SSI, c->cycle + transfer_clocks(c) * c->ssi.baud);
}

static void ssi_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (ssi_frames(c) != FRF_STANDARD) {
        c->ssi.shifts = false;
        return;
    }
    uint32_t out = c->ssi.tx.word[c->ssi.tx.first];
    c->ssi.tx.first = (c->ssi.tx.first + 1) % SSI_DEEP;
    c->ssi.tx.filled--;
    uint8_t in = memory_selected(c) ? memory_shifts(p, c, (uint8_t)out) : 0xff;
    if (c->ssi.rx.filled == SSI_DEEP)
        c->ssi.overrun = true;
    else
        c->ssi.rx.word[(c->ssi.rx.first + c->ssi.rx.filled++) % SSI_DEEP] = in;
    ssi_goes_on(c);
}

static void ssi_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->ssi, 0, sizeof c->ssi);
    c->ssi.spi = 0x03000000;
}

static void ssi_clock(nh_part *p, chip *c, int n) {
    (void)n;
    if (c->ssi.on)
        xip_look(p, c);
}

static uint32_t ssi_status(const chip *c) {
    const ssi *s = &c->ssi;
    return s->shifts | (uint32_t)(s->tx.filled < SSI_DEEP) << 1 | (uint32_t)!s->tx.filled << 2 |
           (uint32_t)(s->rx.filled != 0) << 3 | (uint32_t)(s->rx.filled == SSI_DEEP) << 4;
}

static uint32_t ssi_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    ssi *s = &c->ssi;
    if (reg >= SSI_DR0 && reg < SSI_DR_END) {
        nh_core_steady(p, 0);
        if (!s->rx.filled)
            return 0;
        uint32_t word = s->rx.word[s->rx.first];
        s->rx.first = (s->rx.first + 1) % SSI_DEEP;
        s->rx.filled--;
        return word;
    }
    stays(p, c, NEVER);
    switch (reg) {
    case SSI_CTRLR0:
        return s->ctrlr0;
    case SSI_CTRLR1:
        return s->ctrlr1;
    case SSI_SSIENR:
        return s->on;
    case SSI_SER:
        return s->ser;
    case SSI_BAUDR:
        return s->baud;
    case SSI_TXFLR:
        return s->tx.filled;
    case SSI_RXFLR:
        return s->rx.filled;
    case SSI_SR:
        return ssi_status(c);
    case SSI_RISR:
        return (uint32_t)!s->tx.filled | (uint32_t)s->overrun << 3 | (uint32_t)(s->rx.filled != 0) << 4;
    case SSI_ICR:
        s->overrun = false;
        return 0;
    case SSI_IDR:
        return 0x51535049;
    case SSI_VERSION:
        return 0x3430312a;
    case SSI_SAMPLE:
        return s->sample;
    case SSI_SPI:
        return s->spi;
    case SSI_MWCR:
    case SSI_TXFTLR:
    case SSI_RXFTLR:
    case SSI_IMR:
    case SSI_ISR:
    case 0x38: /* those that clear one interrupt each */
    case 0x3c:
    case 0x40:
    case 0x44:
    case SSI_DMACR:
    case SSI_DMATDLR:
    case SSI_DMARDLR:
    case SSI_EDGE:
        return 0;
    }
    return no_register(p, "XIP_SSI", reg);
}

static void ssi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    ssi *s = &c->ssi;
    if (reg >= SSI_DR0 && reg < SSI_DR_END) {
        if (!s->on || s->tx.filled == SSI_DEEP) {
            nh_fault(p, s->on ? "SSI_DR0 is written while its FIFO is full: the word is lost"
                              : "SSI_DR0 is written while SSI is off (SSI_SSIENR): the word is lost");
            return;
        }
        s->tx.word[(s->tx.first + s->tx.filled++) % SSI_DEEP] = value;
        if (ssi_frames(c) != FRF_STANDARD) {
            if (s->tx.filled == 2)
                ssi_reads(p, c);
        } else if (s->ctrlr0 >> 8 & 3 || (s->ctrlr0 >> 16 & 31) != 7) {
            refuse(p, "what SSI sends by hand in other frames than of 8 bits each way");
        } else if (!s->shifts) {
            ssi_goes_on(c);
        }
        return;
    }
    uint32_t was = ssi_read(p, c, n, reg);
    value = put(was, value, how);
    switch (reg) {
    case SSI_SSIENR:
        s->on = value & 1;
        if (!s->on) { /* DS 4.10.9: both FIFOs are empty then */
            wait_cycle(c, WAIT_SSI, NEVER);
            memset(&s->tx, 0, sizeof s->tx);
            memset(&s->rx, 0, sizeof s->rx);
            ssi_goes_on(c);
        }
        break;
    case SSI_SER:
        s->ser = value & 1;
        break;
    case SSI_SAMPLE:
        s->sample = value & 0xff;
        break;
    case SSI_CTRLR0:
    case SSI_CTRLR1:
    case SSI_BAUDR:
    case SSI_SPI:
        if (s->on) {
            nh_fault(p,
                     "a setting of SSI is written while that is on (SSI_SSIENR), where it has no effect (DS 4.10.9)");
            return;
        }
        if (reg == SSI_BAUDR)
            s->baud = value & 0xfffe;
        else if (reg == SSI_CTRLR1)
            s->ctrlr1 = value & 0xffff;
        else if (reg == SSI_SPI)
            s->spi = value & 0xff07fb3f;
        else
            s->ctrlr0 = value & 0x017fffff;
        break;
    case SSI_IMR:
    case SSI_DMACR:
        if (value)
            refuse(p, "an interrupt or a DMA request of SSI");
        break;
    }
    xip_look(p, c);
}

static const block_kind ssi_kind = {.read = ssi_read, .write = ssi_write, .reset = ssi_reset, .clock = ssi_clock};

/* -------------------------------------------------------- registers of XIP */

enum { XIP_CTRL = 0, XIP_FLUSH = 4, XIP_STAT = 8, XIP_CTR_HIT = 12, XIP_STREAM_FIFO = 0x1c };

static uint32_t xip_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)p, (void)c, (void)n;
    switch (reg) {
    case XIP_CTRL:
        return 3;
    case XIP_FLUSH:
        return 0;
    case XIP_STAT: /* the flush, about 1024 cycles, is over at once */
        return 3;
    }
    if (reg > XIP_STREAM_FIFO)
        return no_register(p, "XIP_CTRL", reg);
    refuse(p, "the counters of XIP and its streaming");
    return 0;
}

static void xip_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    if (reg == XIP_FLUSH) {
        if (put(0, value, how) & 1)
            xip_flush(p, c);
    } else if (reg == XIP_CTRL) {
        if (!(put(3, value, how) & 1))
            refuse(p, "the flash without its cache (EN in XIP_CTRL)");
    } else if (reg != XIP_STAT) {
        xip_read(p, c, n, reg);
    }
}

static const block_kind xip_kind = {.read = xip_read, .write = xip_write};

/* --------------------------------------------------- the pads to the flash */

/* DS 2.19.6.2. Of them the select line is looked at, the ROM and programs work it by hand. */
enum { SS_CTRL = 0x0c, IO_QSPI_END = 0x30 };

/* The wires to the flash carry nothing, but they do not hang in the air either: the pads have their pulls, and the
 * clock and the two lines that a transfer uses at least are shown at rest, low, as long as SSI has them. SS has its
 * resistor in the package. */
static void qspi_wires(nh_part *p, const chip *c) {
    static const struct {
        int pin, ctrl, pad;
        bool used;
    } wires[] = {{PIN_QSPI_SCLK, 0, 1, true},
                 {PIN_QSPI_SD0, 2, 2, true},
                 {PIN_QSPI_SD1, 3, 3, true},
                 {PIN_QSPI_SD2, 4, 4, false},
                 {PIN_QSPI_SD3, 5, 5, false}};
    for (size_t i = 0; i < sizeof wires / sizeof *wires; i++) {
        uint8_t pad = c->qspi.pad[wires[i].pad];
        bool ssi = (c->qspi.ctrl[wires[i].ctrl] & 0x1f) == 0;
        nh_pull(p, wires[i].pin, pad & 8 ? NH_HIGH : pad & 4 ? NH_LOW : NH_Z);
        nh_drive(p, wires[i].pin, ssi && wires[i].used && !(pad & 0x80) ? NH_LOW : NH_Z);
    }
}

static void io_qspi_reset(nh_part *p, chip *c, int n) {
    (void)n;
    for (int i = 0; i < 6; i++)
        c->qspi.ctrl[i] = 0x1f;
    c->ssi.forced = SELECT_HIGH;
    qspi_wires(p, c);
}

static uint32_t io_qspi_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg >= IO_QSPI_END) {
        if (reg > 0x54)
            return no_register(p, "IO_QSPI", reg);
        refuse(p, "the interrupts of the pads to the flash");
        return 0;
    }
    stays(p, c, NEVER);
    if (reg & 4)
        return c->qspi.ctrl[reg / 8];
    refuse(p, "the state of a pad to the flash (IO_QSPI_GPIO_QSPI_.._STATUS)");
    return 0;
}

static void io_qspi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    if (!(reg & 4) || reg >= IO_QSPI_END) {
        if (reg >= IO_QSPI_END)
            io_qspi_read(p, c, n, reg);
        return;
    }
    uint32_t *ctrl = &c->qspi.ctrl[reg / 8];
    *ctrl = put(*ctrl, value, how) & 0x3003331f;
    if ((*ctrl & 0x1f) != 0 && (*ctrl & 0x1f) != 0x1f)
        refuse(p, "a pad to the flash with another function than XIP");
    if (reg != SS_CTRL) {
        if (*ctrl & ~0x1fu)
            refuse(p, "a data line or the clock of the flash worked by hand");
        qspi_wires(p, c);
        return;
    }
    uint32_t over = *ctrl >> 8 & 3;
    bool was = memory_selected(c);
    if (over == 1 || *ctrl >> 12)
        refuse(p, "the select line of the flash inverted or let go (IO_QSPI_GPIO_QSPI_SS_CTRL)");
    c->ssi.forced = over == 2 ? SELECT_LOW : over == 3 || *ctrl & 0x1f ? SELECT_HIGH : SELECT_BY_SSI;
    if (was && !memory_selected(c))
        memory_released(c);
    xip_look(p, c);
}

static const block_kind io_qspi_kind = {.read = io_qspi_read, .write = io_qspi_write, .reset = io_qspi_reset};

static void pads_qspi_reset(nh_part *p, chip *c, int n) {
    static const uint8_t resets[] = {0, 0x56, 0x52, 0x52, 0x52, 0x52, 0x5a};
    (void)n;
    memcpy(c->qspi.pad, resets, sizeof resets);
    qspi_wires(p, c);
}
static uint32_t pads_qspi_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg / 4 >= sizeof c->qspi.pad)
        return no_register(p, "PADS_QSPI", reg);
    stays(p, c, NEVER);
    return c->qspi.pad[reg / 4];
}
/* Their pulls and OD count, how strong and fast they are does not. */
static void pads_qspi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    value = put(pads_qspi_read(p, c, n, reg), value, how);
    if (reg / 4 < sizeof c->qspi.pad)
        c->qspi.pad[reg / 4] = (uint8_t)value;
    qspi_wires(p, c);
}

static const block_kind pads_qspi_kind = {.read = pads_qspi_read, .write = pads_qspi_write, .reset = pads_qspi_reset};
