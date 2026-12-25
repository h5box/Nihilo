/* W25Q flash on SPI, one wire each way. The file of each size says MEGABYTES, DEVICE (the second
 * byte of the JEDEC number, 0x40, is common to all; this is the third) and MODEL, and includes
 * this one.
 *
 * Its contents outlast the supply: the part has no `supply` in its `behavior`, so this model runs
 * all the time and looks at the voltage itself. It is empty in the beginning, 0xff everywhere.
 * It holds what is written in at most SLOTS sectors of 4 KB at once and stops with a fault when
 * firmware fills more, for each snapshot of a simulation copies all of it.
 *
 * Columns: typical and longest times `program` `sector` `block32` `block64` `chip` `status`, and the
 * currents `quiet` `asleep` `reading` (at 50 MHz, taken at any clock while CS is low) `writing`.
 * The stimulus `slowness` goes from the typical to the longest times.
 *
 * Left out: transfers on two and four wires, which are refused; that the block protection bits
 * protect (they can be set, nothing more); suspend, security registers, SFDP; wear; that the time
 * of a program goes with the number of bytes. The supply is looked at every 0.1 ms while it is
 * missing, every 10 ms later: a shorter gap goes unnoticed. */
#include "nh_model.h"

#include <string.h>

#define BYTES ((uint32_t)MEGABYTES << 20)
#define SECTOR 4096u
#define SECTORS (BYTES / SECTOR)
#define PAGE 256u
enum { SLOTS = 32 };

enum {
    WRITE_STATUS1 = 0x01,
    PROGRAM = 0x02,
    READ = 0x03,
    WRITE_DISABLE = 0x04,
    READ_STATUS1 = 0x05,
    WRITE_ENABLE = 0x06,
    FAST_READ = 0x0b,
    WRITE_STATUS3 = 0x11,
    READ_STATUS3 = 0x15,
    ERASE_SECTOR = 0x20,
    WRITE_STATUS2 = 0x31,
    READ_STATUS2 = 0x35,
    UNIQUE_NUMBER = 0x4b,
    VOLATILE_ENABLE = 0x50,
    ERASE_BLOCK32 = 0x52,
    ERASE_CHIP60 = 0x60,
    ENABLE_RESET = 0x66,
    MAKER_AND_DEVICE = 0x90,
    RESET = 0x99,
    JEDEC_NUMBER = 0x9f,
    WAKE_UP = 0xab,
    SLEEP = 0xb9,
    ERASE_CHIP = 0xc7,
    ERASE_BLOCK64 = 0xd8,
};

/* Status register 1. */
enum { BUSY = 1, ENABLED = 2 };
/* Those of the second one: SRL, QE, which is fixed at 1, the locks of the security registers, CMP. */
enum { QUAD = 2, WRITABLE2 = 0x41 };

/* From 2.7 V on it works; below 1 V to 2 V it forgets what it was doing. */
#define LEAST 2.7
#define FORGETS 1.5
#define BEFORE_WRITES (5 * NH_MS) /* limit, after the supply has come */
/* So long it takes no command afterwards. */
#define COMES (20 * NH_US)
#define WAKES (3 * NH_US)
#define RESETS (30 * NH_US)
#define OFTEN (100 * NH_US)
#define SELDOM (10 * NH_MS)

typedef struct flash {
    /* These stay without a supply. */
    uint8_t inverted[SLOTS][SECTOR]; /* so that an empty memory is all zeros */
    uint16_t held[SLOTS];            /* number of the sector + 1; 0: free */
    uint8_t slot[SECTORS];           /* number of the slot + 1; 0: empty */
    uint8_t kept[3];                 /* status registers */
    uint32_t filled;                 /* bytes that a scenario has put into it at the moment `filling` */
    nh_time filling;

    /* And these do not. */
    uint8_t page[PAGE]; /* inverted, to be programmed */
    uint8_t status[3];
    uint8_t command, doing;
    uint8_t given[3];
    uint32_t count, at;              /* bytes of this transfer; address, also of what is being done */
    nh_time ready, look, came, deaf; /* deaf until then */
    bool on, asleep, volatile_too, reset_too, full;
    uint8_t told; /* bits of the list below */
} flash;

enum { WHILE_BUSY = 1, NOT_ENABLED = 2, NOT_READY = 4, ASLEEP = 8 };

static void tell(nh_part *p, flash *f, uint8_t what, const char *text) {
    if (!(f->told & what))
        nh_note(p, "command 0x%02x %s: ignored", f->command, text);
    f->told |= what;
}

/* ------------------------------------------------------------- the cells */

static uint8_t cell(const flash *f, uint32_t at) {
    uint8_t slot = f->slot[at / SECTOR];
    return slot ? (uint8_t)~f->inverted[slot - 1][at % SECTOR] : 0xff;
}

static uint8_t *sector(nh_part *p, flash *f, uint32_t number) {
    if (f->slot[number])
        return f->inverted[f->slot[number] - 1];
    for (int i = 0; i < SLOTS; i++)
        if (!f->held[i]) {
            f->held[i] = (uint16_t)(number + 1);
            f->slot[number] = (uint8_t)(i + 1);
            return f->inverted[i];
        }
    if (!f->full)
        nh_fault(p, "the model holds %d sectors with data at once, and this is one more", SLOTS);
    f->full = true;
    return NULL;
}

static void empty(flash *f, uint32_t number) {
    int slot = f->slot[number];
    if (!slot)
        return;
    memset(f->inverted[slot - 1], 0, SECTOR);
    f->held[slot - 1] = 0;
    f->slot[number] = 0;
}

/* How much the command that is under way erases, from `at` on. */
static uint32_t extent(uint8_t command) {
    return command == ERASE_SECTOR    ? SECTOR
           : command == ERASE_BLOCK32 ? 8 * SECTOR
           : command == ERASE_BLOCK64 ? 16 * SECTOR
                                      : BYTES;
}

/* ----------------------------------------------------------- what it does */

static void set_load(nh_part *p, const flash *f, bool selected) {
    int amps = f->doing ? PARAM_WRITING : f->asleep ? PARAM_ASLEEP : selected ? PARAM_READING : PARAM_QUIET;
    nh_load(p, PIN_VCC, f->on ? nh_param(p, amps) : 0);
}

static void ask(nh_part *p, const flash *f) {
    nh_wake_at(p, f->doing && f->ready < f->look ? f->ready : f->look);
}

static void begin(nh_part *p, flash *f, int typical, int longest) {
    double t = nh_param(p, typical), slow = nh_stimulus(p, STIM_SLOWNESS);
    t += (nh_param(p, longest) - t) * slow;
    f->doing = f->command;
    if (f->doing == ERASE_SECTOR || f->doing == ERASE_BLOCK32 || f->doing == ERASE_BLOCK64 || f->doing == ERASE_CHIP ||
        f->doing == ERASE_CHIP60)
        nh_wears(p, f->at & ~(extent(f->doing) - 1), extent(f->doing), nh_param(p, PARAM_CYCLES));
    f->ready = nh_now(p) + (nh_time)(t * 1e12 + 0.5);
    f->status[0] |= BUSY;
}

static void finish(nh_part *p, flash *f) {
    uint8_t *to;
    switch (f->doing) {
    case PROGRAM:
        to = sector(p, f, f->at / SECTOR);
        for (unsigned i = 0; to && i < PAGE; i++) /* bits only ever go from 1 to 0 */
            to[(f->at & ~(PAGE - 1)) % SECTOR + i] |= f->page[i];
        break;
    case ERASE_SECTOR:
    case ERASE_BLOCK32:
    case ERASE_BLOCK64:
    case ERASE_CHIP:
    case ERASE_CHIP60: {
        uint32_t size = extent(f->doing), first = f->at & ~(size - 1);
        for (uint32_t i = 0; i < size / SECTOR; i++)
            empty(f, first / SECTOR + i);
        break;
    }
    default:
        break;
    }
    f->doing = 0;
    f->status[0] &= (uint8_t) ~(BUSY | ENABLED);
}

/* The supply goes in the middle: cells between 0 and 1, and nobody knows how they will be read. */
static void spoil(nh_part *p, flash *f) {
    uint32_t size = f->doing == PROGRAM ? PAGE : extent(f->doing), first = f->at & ~(size - 1);
    if (f->doing == WRITE_STATUS1 || f->doing == WRITE_STATUS2 || f->doing == WRITE_STATUS3)
        return;
    nh_note(p, "the supply goes while 0x%02x is at work: nobody knows what 0x%06x to 0x%06x hold now", f->doing,
            (unsigned)first, (unsigned)(first + size - 1));
    if (f->doing == PROGRAM) {
        uint8_t *to = sector(p, f, first / SECTOR);
        for (unsigned i = 0; to && i < PAGE; i++)
            to[first % SECTOR + i] |= f->page[i] & 0x5a;
        return;
    }
    for (uint32_t i = first / SECTOR; i < (first + size) / SECTOR; i++)
        for (unsigned at = 0; f->slot[i] && at < SECTOR; at++)
            f->inverted[f->slot[i] - 1][at] &= 0x5a;
}

static void start_up(nh_part *p, flash *f) {
    memcpy(f->status, f->kept, sizeof f->status);
    f->status[1] |= QUAD;
    f->on = true;
    f->came = nh_now(p);
    f->deaf = f->came + COMES;
    f->asleep = f->volatile_too = f->reset_too = false;
    f->doing = f->command = 0;
}

static void look(nh_part *p, flash *f) {
    double volts = nh_volts(p, PIN_VCC);
    if (f->on && volts < FORGETS) {
        if (f->doing)
            spoil(p, f);
        f->on = false;
        f->doing = f->command = 0;
    } else if (!f->on && volts >= LEAST) {
        start_up(p, f);
    }
    f->look = nh_now(p) + (f->on ? SELDOM : OFTEN);
}

/* -------------------------------------------------------------- transfers */

/* Commands that change something work when CS goes high, right behind the last byte they need. */
static void carry_out(nh_part *p, flash *f) {
    bool writes = false;
    int typical = 0, longest = 0;
    switch (f->command) {
    case WRITE_ENABLE:
        f->status[0] |= ENABLED;
        return;
    case WRITE_DISABLE:
        f->status[0] &= (uint8_t)~ENABLED;
        return;
    case VOLATILE_ENABLE:
        f->volatile_too = true;
        return;
    case SLEEP:
        f->asleep = true;
        return;
    case ENABLE_RESET:
        f->reset_too = true;
        return;
    case RESET:
        if (f->reset_too) {
            nh_time came = f->came;
            start_up(p, f);
            f->came = came;
            f->deaf = nh_now(p) + RESETS;
        }
        return;
    case PROGRAM:
        writes = f->count > 4;
        typical = PARAM_PROGRAM, longest = PARAM_PROGRAM_MAX;
        break;
    case ERASE_SECTOR:
        writes = f->count == 4;
        typical = PARAM_SECTOR, longest = PARAM_SECTOR_MAX;
        break;
    case ERASE_BLOCK32:
        writes = f->count == 4;
        typical = PARAM_BLOCK32, longest = PARAM_BLOCK32_MAX;
        break;
    case ERASE_BLOCK64:
        writes = f->count == 4;
        typical = PARAM_BLOCK64, longest = PARAM_BLOCK64_MAX;
        break;
    case ERASE_CHIP:
    case ERASE_CHIP60:
        writes = f->count == 1;
        f->at = 0;
        typical = PARAM_CHIP, longest = PARAM_CHIP_MAX;
        break;
    case WRITE_STATUS1:
    case WRITE_STATUS2:
    case WRITE_STATUS3:
        writes = f->count >= 2;
        typical = PARAM_STATUS, longest = PARAM_STATUS_MAX;
        break;
    default:
        return;
    }
    if (!writes)
        return;
    if (nh_now(p) - f->came < BEFORE_WRITES) {
        tell(p, f, NOT_READY, "less than 5 ms after the supply came");
        return;
    }
    bool status = typical == PARAM_STATUS;
    if (!(f->status[0] & ENABLED) && !(status && f->volatile_too)) {
        tell(p, f, NOT_ENABLED, "without a write enable before it");
        return;
    }
    if (status) {
        bool lasts = f->status[0] & ENABLED;
        int n = f->command == WRITE_STATUS1 ? 0 : f->command == WRITE_STATUS2 ? 1 : 2;
        for (int i = 0; i < 2 && n + i < 3 && (uint32_t)i + 1 < f->count; i++) {
            /* Only 0x01 may bring the second register along. */
            if (i && f->command != WRITE_STATUS1)
                break;
            uint8_t value = f->given[i];
            value = n + i == 0 ? value & 0xfc : n + i == 1 ? (value & WRITABLE2) | QUAD : value & 0x64;
            f->status[n + i] = (uint8_t)(value | (n + i == 0 ? f->status[0] & ENABLED : 0));
            if (lasts)
                f->kept[n + i] = value;
        }
        if (!lasts)
            return;
    }
    begin(p, f, typical, longest);
}

static bool is_status(uint8_t command) {
    return command == READ_STATUS1 || command == READ_STATUS2 || command == READ_STATUS3;
}

static void take_command(nh_part *p, flash *f, uint8_t command) {
    static const uint8_t known[] = {
        WRITE_STATUS1, PROGRAM,         READ,          WRITE_DISABLE, READ_STATUS1,  WRITE_ENABLE,
        FAST_READ,     WRITE_STATUS3,   READ_STATUS3,  ERASE_SECTOR,  WRITE_STATUS2, READ_STATUS2,
        UNIQUE_NUMBER, VOLATILE_ENABLE, ERASE_BLOCK32, ERASE_CHIP60,  ENABLE_RESET,  MAKER_AND_DEVICE,
        RESET,         JEDEC_NUMBER,    WAKE_UP,       SLEEP,         ERASE_CHIP,    ERASE_BLOCK64};
    f->command = command;
    if (command != RESET && command != ENABLE_RESET)
        f->reset_too = false;
    if (nh_now(p) < f->deaf || (f->asleep && command != WAKE_UP)) {
        tell(p, f, ASLEEP, f->asleep ? "in power-down" : "too early after the supply, a reset or a wake-up");
        f->command = 0;
        return;
    }
    if (f->doing && !is_status(command)) {
        tell(p, f, WHILE_BUSY, "while it writes or erases");
        f->command = 0;
        return;
    }
    if (command == 0xff) /* lets go of modes that this model does not have */
        return;
    if (!memchr(known, command, sizeof known)) {
        nh_fault(p, "command 0x%02x is unknown to this model, or to the chip", command);
        f->command = 0;
    }
    if (command == PROGRAM)
        memset(f->page, 0, sizeof f->page);
}

/* What goes out during byte number `count` of the transfer, the command being number 0. */
static uint8_t answer(flash *f) {
    static const uint8_t number[8] = {0xd1, 0x64, 0x3c, 0x81, 0x27, 0x5e, 0x90, 0x4b}; /* made up */
    static const uint8_t jedec[3] = {0xef, 0x40, DEVICE};
    uint32_t n = f->count;
    switch (f->command) {
    case READ_STATUS1:
        return f->status[0];
    case READ_STATUS2:
        return f->status[1];
    case READ_STATUS3:
        return f->status[2];
    case JEDEC_NUMBER:
        return jedec[(n - 1) % 3];
    case WAKE_UP:
        return n < 4 ? 0 : DEVICE - 1;
    case MAKER_AND_DEVICE:
        return n < 4 ? 0 : (n - 4 + f->at) % 2 ? DEVICE - 1 : 0xef;
    case UNIQUE_NUMBER:
        return n < 5 ? 0 : number[(n - 5) % 8];
    case READ:
    case FAST_READ:
        if (n < (f->command == READ ? 4u : 5u))
            return 0;
        f->at = (f->at + 1) % BYTES;
        return cell(f, (f->at + BYTES - 1) % BYTES);
    default:
        return 0;
    }
}

static uint32_t word(nh_part *p, void *state, int port, uint32_t in, int bits) {
    flash *f = state;
    if (!bits) {
        /* Modes 0 and 3: the level at which the clock rests tells them apart. */
        nh_listen(p, port, &(nh_msg){.flags = nh_level(p, PIN_CLK) ? NH_CPOL | NH_CPHA : 0});
        f->count = 0;
        f->command = 0;
        look(p, f);
        ask(p, f);
        set_load(p, f, true);
        return 0;
    }
    if (!f->on)
        return 0;
    if (f->count == 0) {
        take_command(p, f, (uint8_t)in);
        set_load(p, f, true);
    } else if (f->command == PROGRAM && f->count >= 4) {
        /* Behind the end of the page it begins again, and the last 256 bytes count. */
        f->page[(f->at + f->count - 4) % PAGE] = (uint8_t)~in;
    } else if (is_status(f->command)) {
        /* Nothing comes with it, and the address of what it is doing stays. */
    } else if (f->count < 4 && f->command) {
        f->given[f->count - 1] = (uint8_t)in;
        f->at = (f->count == 1 ? 0 : f->at << 8) | (uint8_t)in;
        if (f->count == 3)
            f->at %= BYTES;
    }
    f->count++;
    return f->command ? answer(f) : 0;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    flash *f = state;
    if (pin != PIN_CS || !high || !f->on)
        return;
    if (f->command == WAKE_UP && f->asleep) {
        f->asleep = false;
        f->deaf = nh_now(p) + WAKES;
    }
    if (f->command)
        carry_out(p, f);
    f->command = 0;
    set_load(p, f, false);
    ask(p, f);
}

static void power(nh_part *p, void *state, bool on) {
    flash *f = state;
    if (!on)
        return;
    look(p, f);
    set_load(p, f, false);
    ask(p, f);
}

static void wake(nh_part *p, void *state) {
    flash *f = state;
    if (f->look <= nh_now(p))
        look(p, f);
    if (f->doing && f->ready <= nh_now(p))
        finish(p, f);
    set_load(p, f, !nh_level(p, PIN_CS));
    ask(p, f);
}

/* A scenario fills it, from address 0 on. */
static void fill(nh_part *p, void *state, uint8_t byte) {
    flash *f = state;
    if (f->filling != nh_now(p))
        f->filled = 0;
    f->filling = nh_now(p);
    uint32_t at = f->filled++;
    if (at == BYTES)
        nh_fault(p, "it is filled with more than the %u bytes that it has", (unsigned)BYTES);
    if (at >= BYTES || byte == cell(f, at))
        return;
    uint8_t *to = sector(p, f, at / SECTOR);
    if (to)
        to[at % SECTOR] = (uint8_t)~byte;
}

const nh_model MODEL = {
    .name = "spi_flash",
    .state_size = sizeof(flash),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = word,
    .console = fill,
};
