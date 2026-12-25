/* flash.c - SPI1, the controller with which a program reads and writes the flash that it runs out of, and
 * what is behind it: erasing a sector, programming, and that the flash answers nobody meanwhile. The manual
 * leaves the controller out; its registers are as in Espressif's soc/spi_mem_reg.h. Modelled are commands of the
 * program over one data line at a time, and of the flash those that every serial NOR flash knows.
 *
 * What an operation leaves that has lost its supply is not guaranteed. So bits that are on their way stand
 * there from its beginning, and what was asked for from its end. The cache does not hold on to what was in the
 * flash before: a program that writes, and forgets to empty the cache before it reads through it, is not
 * caught. */

/* Offsets / 4 */
enum {
    MEM_CMD,
    MEM_ADDR,
    MEM_CTRL,
    MEM_CLOCK = 0x14 / 4,
    MEM_USER,
    MEM_USER1,
    MEM_USER2,
    MEM_MOSI,
    MEM_MISO,
    MEM_W = 0x58 / 4,          /* 16 of them */
    MEM_CLOCK_GATE = 0xdc / 4, /* whether the clock of the registers rests while nobody uses them */
};
#define MEM_FLASH_PE BIT(17)
#define MEM_USR BIT(18)
#define MEM_FASTRD BIT(13)
#define MEM_DUAL BIT(14)
#define MEM_DUMMY_OUT BIT(3)
#define MEM_Q_POL BIT(18)
#define MEM_D_POL BIT(19)
#define MEM_WP BIT(21)
#define MEM_DIO BIT(23)
#define MEM_SYSCLK BIT(31)
#define MEM_USR_DUMMY BIT(29)
#define MEM_REST (BIT(21) | BIT(19) | BIT(18)) /* MEM_CTRL: levels of the lines while they rest */
#define MEM_USR_MOSI BIT(27)
#define MEM_USR_MISO BIT(28)
#define MEM_USR_ADDR BIT(30)
#define MEM_USR_COMMAND BIT(31)

static const reg flash_regs[] = {
    {MEM_CMD, 1, PLAIN, 0, MEM_FLASH_PE | MEM_USR, "SPI_MEM_CMD_REG"},
    {MEM_ADDR, 1, PLAIN, 0, ~0u, "SPI_MEM_ADDR_REG"},
    {MEM_CTRL, 1, PLAIN, 0x2ca000, 0x2ca000, "SPI_MEM_CTRL_REG"},
    {MEM_CLOCK, 1, PLAIN, 0x30103, 0xffffff, "SPI_MEM_CLOCK_REG"},
    {MEM_USER, 1, PLAIN, MEM_USR_COMMAND, MEM_USR_COMMAND | MEM_USR_ADDR | MEM_USR_MISO | MEM_USR_MOSI,
     "SPI_MEM_USER_REG"},
    {MEM_USER1, 1, PLAIN, 0x5c000007, 63u << 26 | 63, "SPI_MEM_USER1_REG"},
    {MEM_USER2, 1, PLAIN, 0x70000000, 15u << 28 | 0xffff, "SPI_MEM_USER2_REG"},
    {MEM_MOSI, 1, PLAIN, 0, 0x3ff, "SPI_MEM_MOSI_DLEN_REG"},
    {MEM_MISO, 1, PLAIN, 0, 0x3ff, "SPI_MEM_MISO_DLEN_REG"},
    {MEM_W, FLASH_BUFFER / 4, PLAIN, 0, ~0u, "SPI_MEM_Wn_REG"},
    {MEM_CLOCK_GATE, 1, PLAIN, 1, 1, "SPI_MEM_CLOCK_GATE_REG"},
};

/* SPI0, which fills the cache. The values are those that the ROM leaves, read on a chip of revision 0.4. */
static const reg fill_regs[] = {
    {MEM_CTRL, 1, PLAIN, MEM_WP, MEM_FASTRD | MEM_DUAL | MEM_DIO | MEM_DUMMY_OUT | MEM_Q_POL | MEM_D_POL,
     "SPI_MEM_CTRL_REG"},
    {MEM_CLOCK, 1, PLAIN, 0x30103, 0x80ffffff, "SPI_MEM_CLOCK_REG"},
    {MEM_USER, 1, PLAIN, 0xc0, MEM_USR_DUMMY, "SPI_MEM_USER_REG"},
    {MEM_USER1, 1, PLAIN, 23u << 26 | 7, 63u << 26 | 63, "SPI_MEM_USER1_REG"},
    {MEM_USER2, 1, PLAIN, 7u << 28 | 0x03, 15u << 28 | 0xffff, "SPI_MEM_USER2_REG"},
    {MEM_CLOCK_GATE, 1, PLAIN, 1, 1, "SPI_MEM_CLOCK_GATE_REG"},
};

/* DS table 5-10, typical */
#define PROGRAM_TIME (800 * NH_US)
#define ERASE_TIME (70 * NH_MS)
/* An estimate from other flash of this kind, W25Q32JV: 10 ms, typical. No document of Espressif has it. */
#define STATUS_TIME (10 * NH_MS)

static uint8_t *flash_buffer(chip *c, uint32_t at) {
    return (uint8_t *)&c->spi1[MEM_W] + at; /* of a little-endian machine, as all are on which this runs */
}

/* Bytes of the operation under way as they are at its end or, before that, broken off. */
static void flash_changes(nh_part *p, chip *c, bool done) {
    uint8_t piece[FLASH_BUFFER];
    for (uint32_t at = 0; at < c->flash.bytes; at += sizeof piece) {
        uint32_t from = c->flash.at + at, n = c->flash.bytes - at < sizeof piece ? c->flash.bytes - at : sizeof piece;
        nh_flash_load(p, FLASH_CODE + from, piece, n);
        for (uint32_t i = 0; i < n; i++) {
            uint8_t chance = done ? 0 : (uint8_t)(rubbish(from + i) >> 8);
            if (c->flash.erases)
                piece[i] |= done ? 0xff : chance;
            else
                piece[i] &= c->flash.data[i] | chance;
        }
        nh_flash_store(p, FLASH_CODE + from, piece, n);
    }
}

static void flash_due(nh_part *p, chip *c) {
    /* Whoever wants something of the flash in between gets nonsense. The runtime makes the core wait then and
     * clears the time. */
    if (!c->cpu.flash_until)
        nh_fault(
            p,
            "the core reads the flash while that erases or programs; such code has to run in RAM, without interrupts");
    flash_changes(p, c, true);
    c->flash.bytes = 0;
}

static void flash_begins(nh_part *p, chip *c, uint32_t at, uint32_t bytes, bool erases) {
    if (!c->flash.enabled) {
        nh_fault(p, "the flash does not erase or program without the command `write enable` before");
        return;
    }
    c->flash.enabled = false;
    c->flash.at = at, c->flash.bytes = bytes, c->flash.erases = erases;
    if (erases)
        nh_wears(p, at, bytes, 100e3); /* DS 2.5 table 5-10 */
    memcpy(c->flash.data, flash_buffer(c, 0), sizeof c->flash.data);
    flash_changes(p, c, false);
    nh_time until = c->now + (erases ? ERASE_TIME : PROGRAM_TIME);
    wait_for(c, WAIT_FLASH, until);
    nh_flash_waits(p, until);
}

/* What the flash does with a command. `said` and `got`: bytes of data that go there and come back */
static void flash_command(nh_part *p, chip *c, uint32_t command, bool address, uint32_t said, uint32_t got) {
    uint32_t at = c->spi1[MEM_ADDR] & (FLASH_BYTES - 1);
    bool wants_address = command == 0x03 || command == 0x02 || command == 0x20;
    if (address != wants_address || (said != 0) != (command == 0x02) ||
        (got != 0) != (command == 0x03 || command == 0x05)) {
        nh_fault(p, "the command 0x%02x for the flash with %s, %u bytes there and %u back is not modelled",
                 (unsigned)command, address ? "an address" : "no address", (unsigned)said, (unsigned)got);
    } else if (command == 0x06 || command == 0x04) {
        c->flash.enabled = command == 0x06;
    } else if (command == 0x05) {
        memset(flash_buffer(c, 0), c->flash.enabled ? 2 : 0, got);
    } else if (command == 0x03) {
        nh_flash_load(p, FLASH_CODE + at, flash_buffer(c, 0), got);
    } else if (command == 0x20) {
        flash_begins(p, c, at & ~4095u, 4096, true);
    } else if (at % 256 + said > 256) {
        nh_fault(p, "programming the flash beyond the end of a page of 256 bytes begins at its start again");
    } else {
        flash_begins(p, c, at, said, false);
    }
}

static void flash_wrote(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    uint32_t *r = c->spi1, user = r[MEM_USER];
    if (at != MEM_CMD || !(value & MEM_USR))
        return;
    if (c->flash.until > c->now) {
        nh_fault(p, "SPI1 is started while it is busy (SPI_MEM_USR)");
        return;
    }
    uint32_t said = user & MEM_USR_MOSI ? r[MEM_MOSI] + 1 : 0, got = user & MEM_USR_MISO ? r[MEM_MISO] + 1 : 0;
    uint32_t clock = r[MEM_CLOCK], n = clock >> 16;
    bool address = user & MEM_USR_ADDR;
    if (!(user & MEM_USR_COMMAND) || r[MEM_USER2] >> 28 != 7 || (address && r[MEM_USER1] >> 26 != 23) ||
        (said && got) || said % 8 || got % 8 || said + got > 8 * FLASH_BUFFER) {
        refuse(p, "SPI1 with anything but a command of 8 bits, an address of 24 and whole bytes one way");
        return;
    }
    if (!n || (clock & 0xff) != n || (clock >> 8 & 0xff) != (n + 1) / 2 - 1) {
        nh_fault(p, "SPI_MEM_CLOCK_REG: of a period of %u the lower half has to be %u and the upper one %u",
                 (unsigned)n + 1, (unsigned)n, (unsigned)(n + 1) / 2 - 1);
        return;
    }
    /* What comes while the flash erases or programs a chip of revision 0.4 drops: the bits of the command go away at
     * once, nothing goes to the flash, and the buffer stays as it is
     * (examples/truth/records/store-revision-0.4.txt). Whoever waits for the flash does so on purpose. */
    c->flash.dropped = c->flash.bytes;
    if (c->flash.dropped) {
        if ((r[MEM_USER2] & 0xff) != 0x05)
            nh_fault(p, "SPI1 drops the command 0x%02x: the flash still erases or programs",
                     (unsigned)(r[MEM_USER2] & 0xff));
        c->flash.until = c->now + 8 * c->period;
        wait_for(c, WAIT_SPI1, c->flash.until);
        return;
    }
    /* The bits of the command go away when the last clock is over. */
    c->flash.until = c->now + (8 + (address ? 24 : 0) + said + got) * (nh_time)(n + 1) * apb_period(c);
    wait_for(c, WAIT_SPI1, c->flash.until);
}

/* A reset does not reach the flash. With EN low the chip switches it off, which is an assumption: nothing says
 * so of the supply that it gives the flash. */
static void flash_reset(nh_part *p, chip *c) {
    if (c->flash.bytes && c->enabled) {
        nh_fault(p, "a reset while the flash erases or programs: the ROM finds no program");
        flash_changes(p, c, true);
    }
    c->flash.bytes = 0;
    c->flash.enabled = c->flash.dropped = false;
}

/* The last bit has gone over the wire. */
static void spi1_due(nh_part *p, chip *c) {
    const uint32_t *r = c->spi1;
    uint32_t user = r[MEM_USER];
    c->flash.until = 0;
    c->spi1[MEM_CMD] = 0;
    if (c->flash.dropped) {
        c->flash.dropped = false;
        return;
    }
    flash_command(p, c, r[MEM_USER2] & 0xff, user & MEM_USR_ADDR, user & MEM_USR_MOSI ? (r[MEM_MOSI] + 1) / 8 : 0,
                  user & MEM_USR_MISO ? (r[MEM_MISO] + 1) / 8 : 0);
}

/* How long the core waits for 32 bytes that the cache does not hold, or 0 if the registers of SPI0 ask for something
 * that is not modelled or that a chip of revision 0.4 did not read right. It took the clocks of the flash and some
 * cycles more, within 1 % for all that is let through here (examples/truth/records/flash-reading-revision-0.4.txt).
 * Before the PLL is on the clock comes from the crystal. */
static uint32_t line_wait(const chip *c) {
    const uint32_t *r = c->spi0;
    const uint32_t high = MEM_DUMMY_OUT | MEM_D_POL | MEM_Q_POL;
    uint32_t ctrl = r[MEM_CTRL], how = ctrl & (MEM_FASTRD | MEM_DUAL | MEM_DIO), clock = r[MEM_CLOCK];
    uint32_t n = clock & MEM_SYSCLK ? 1 : (clock & 0xff) + 1, command = r[MEM_USER2] & 0xffff, clocks = 0;
    uint32_t dummies = r[MEM_USER] & MEM_USR_DUMMY ? (r[MEM_USER1] & 63) + 1 : 0;
    if (r[MEM_USER1] >> 26 != 23 || r[MEM_USER2] >> 28 != 7 || n > 4 ||
        clock != (n == 1 ? MEM_SYSCLK : (n - 1) << 16 | (n / 2 - 1) << 8 | (n - 1)))
        return 0;
    if (command == 0x03 && !how && !dummies && n > 1)
        clocks = 8 + 24 + 8 * 32;
    else if (command == 0x3b && how == (MEM_FASTRD | MEM_DUAL) && dummies == 8)
        clocks = 8 + 24 + 8 + 4 * 32;
    /* Were the lines not high meanwhile, the flash could take what it sees for its continuous mode. */
    else if (command == 0xbb && how == (MEM_FASTRD | MEM_DIO) && dummies == 4 && (ctrl & high) == high)
        clocks = 8 + 12 + 4 + 4 * 32;
    else
        return 0;
    static const uint8_t more[] = {16, 18, 18, 23};
    return (uint32_t)(clocks * n * (nh_time)(from_pll(c) ? 12500 : XTAL_PS) / c->period) + more[n - 1];
}
static uint32_t line_cycles(const chip *c) {
    uint32_t cycles = line_wait(c);
    return cycles && cycles < NH_FILL_MAX ? cycles : NH_FILL_MAX;
}

static void spi0_wrote(nh_part *p, chip *c) {
    /* The core has done with a write when the next instruction is on its way. */
    if (c->cpu.pc - FLASH_CODE < FLASH_BYTES) {
        nh_fault(p, "SPI0 is changed by code in flash, for which it is needed: such code has to run in RAM");
        return;
    }
    nh_core_cache(p, &c->cache, sizeof c->cache, line_cycles(c));
    /* The registers change one after the other. */
    wait_for(c, WAIT_SPI0, c->now + 10 * NH_US);
}
static void spi0_due(nh_part *p, const chip *c) {
    if (!line_wait(c))
        refuse(p,
               "SPI0 with anything but the commands 0x03, up to 40 MHz, 0x3b and 0xbb as the ROM and ESP-IDF set them");
}
