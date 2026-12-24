/* regmap.h - the registers of a chip as a table, for models of nh_model.h.
 *
 * To firmware a sensor, a converter or a clock is a table of registers behind I2C or
 * SPI. The table is registers.csv, beside the model that includes this file:
 *
 *     name,address,bytes,reset,writable,pulse,read_clears,one_clears,
 *     "Temp_Result",0x00,2,0x8000,0x0000,0x0000,0x0000,0x0000,
 *     "Configuration",0x01,2,0x0220,0x0ffc,0x0002,0xe000,0x0000,
 *
 *     address      of the register, or of its first byte, see REGMAP_NEXT
 *     bytes        1 to 8
 *     reset        value after power-up
 *     writable     bits that keep what firmware writes
 *     pulse        bits that do something when written as 1 and never read back as 1
 *     read_clears  bits that a read sets to 0
 *     one_clears   bits that writing a 1 sets to 0
 *
 * Bits in no mask can only be read. Numbers are those of C, rows go up by address, and
 * every line ends with a comma: the table is read by the C compiler itself, the first
 * line by the names in regmap_row. `package.nhl` of the part says `use model/regmap`, and
 * its model
 *
 *     #include "nh_model.h"
 *     #include "model/regmap/regmap.h"
 *
 *     typedef struct { regmap map; ...own state... } chip;
 *
 *     static void regmap_reading(nh_part *p, void *state, unsigned address) {..}
 *     static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {..}
 *     static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {..}
 *
 * defines these three:
 *
 *     regmap_reading   the register is about to be sent: the last chance to set it
 *     regmap_read      `value` of it is taken, and read_clears has worked
 *     regmap_written   firmware has written all bytes of `value`; the register holds
 *                      what the table lets it, the pulse bits stand only in `value`
 *
 * It calls regmap_reset() when the power comes, and hands on what the bus brings:
 *
 *     .i2c_start  regmap_start(p, state, &c->map, read)
 *     .i2c_write  regmap_write(p, state, &c->map, byte)
 *     .i2c_read   regmap_next(p, state, &c->map)
 *     .i2c_stop   regmap_stop(p, state, &c->map)
 *
 * Its own registers it reads with regmap_get() and changes with regmap_set(), which
 * ask for no permission. What differs from chip to chip is defined before the include:
 *
 *     REGMAP_TABLE     another file name, for a package with several chips
 *     REGMAP_LITTLE 1  the least significant byte comes first
 *     REGMAP_NEXT      0: a transfer stays at its register, and addresses count
 *                      registers. 1: it goes on with the next byte, and addresses
 *                      count bytes. May be an expression with `p` and `m`, for a chip
 *                      in which a bit of a register or the first byte (m->first) decides
 *     REGMAP_LAST      with REGMAP_NEXT: after this address comes REGMAP_WRAP (or 0)
 *     REGMAP_PAIRS 1   a write is address, byte, address, byte
 *     REGMAP_PARTS 1   a register takes each byte that has come, though the last ones never do
 *     REGMAP_POINTER   bytes of the address, 1 or 2, the most significant first
 *     REGMAP_ADDRESS(first)  the address in the first bytes, where not all bits count
 */
#ifndef REGMAP_H
#define REGMAP_H

#include "nh_model.h"

#ifndef REGMAP_TABLE
#define REGMAP_TABLE "registers.csv"
#endif
#ifndef REGMAP_LITTLE
#define REGMAP_LITTLE 0
#endif
#ifndef REGMAP_NEXT
#define REGMAP_NEXT 0
#endif
#ifndef REGMAP_LAST
#define REGMAP_LAST 0xffffffff
#endif
#ifndef REGMAP_WRAP
#define REGMAP_WRAP 0
#endif
#ifndef REGMAP_PAIRS
#define REGMAP_PAIRS 0
#endif
#ifndef REGMAP_PARTS
#define REGMAP_PARTS 0
#endif
#ifndef REGMAP_POINTER
#define REGMAP_POINTER 1
#endif
#ifndef REGMAP_ADDRESS
#define REGMAP_ADDRESS(first) (first)
#endif

typedef struct regmap_row {
    const char *name;
    unsigned address, bytes;
    uint64_t reset, writable, pulse, read_clears, one_clears;
} regmap_row;

/* The first line of the table becomes a row without bytes, in which nothing is found. */
#define name ""
#define address 0
#define bytes 0
#define reset 0
#define writable 0
#define pulse 0
#define read_clears 0
#define one_clears 0
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-braces"
static const regmap_row REGMAP[] = {
#include REGMAP_TABLE
};
#pragma GCC diagnostic pop
#undef name
#undef address
#undef bytes
#undef reset
#undef writable
#undef pulse
#undef read_clears
#undef one_clears

enum { REGMAP_ROWS = sizeof REGMAP / sizeof REGMAP[0] };

typedef struct regmap {
    uint64_t value[REGMAP_ROWS];
    uint64_t moving;   /* the register that is on the bus: as it is read, or what of it has come */
    uint64_t came;     /* its bits that firmware has sent */
    unsigned pointer;  /* address of the register, or of the next byte */
    unsigned first;    /* the first bytes of the last write, as they came */
    uint8_t addressed; /* bytes of the address that have come in this transfer */
    uint8_t moved;     /* bytes of the register that have been on the bus */
    bool taken;        /* `moving` is what firmware reads */
    uint8_t said;
} regmap;

static void regmap_reading(nh_part *p, void *state, unsigned address);
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value);
static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value);

/* Notes that are worth reading once. */
enum { REGMAP_UNKNOWN = 1, REGMAP_READ_ONLY = 2, REGMAP_TOO_LONG = 4, REGMAP_CUT = 8 };
static inline bool regmap_first(regmap *m, uint8_t what) {
    bool is = !(m->said & what);
    m->said |= what;
    return is;
}

/* The row in which an address lies, 0 if there is none. */
static inline int regmap_find(unsigned address, bool any_byte) {
    for (int i = 1; i < REGMAP_ROWS; i++)
        if (address == REGMAP[i].address ||
            (any_byte && address > REGMAP[i].address && address - REGMAP[i].address < REGMAP[i].bytes))
            return i;
    return 0;
}

static inline int regmap_own(nh_part *p, unsigned address) {
    int i = regmap_find(address, false);
    if (!i)
        nh_fault(p, "the model asks for register 0x%02x, and its table has none", address);
    return i;
}
static inline uint64_t regmap_get(nh_part *p, const regmap *m, unsigned address) {
    return m->value[regmap_own(p, address)];
}
static inline void regmap_set(nh_part *p, regmap *m, unsigned address, uint64_t value) {
    int i = regmap_own(p, address);
    if (i)
        m->value[i] = value;
}

/* All registers as after power-up. The pointer goes to `pointer`. */
static inline void regmap_reset(nh_part *p, regmap *m, unsigned pointer) {
    for (int i = 0; i < REGMAP_ROWS; i++) {
        const regmap_row *r = &REGMAP[i], *before = i > 1 ? r - 1 : r;
        uint64_t all = r->reset | r->writable | r->pulse | r->read_clears | r->one_clears;
        bool fits = !i || (r->bytes >= 1 && r->bytes <= 8 && (r->bytes == 8 || all >> 8 * r->bytes == 0));
        if (!fits || (i > 1 && r->address <= before->address) || (r->writable & r->pulse))
            nh_fault(p, "row %d of the table of registers, %s, cannot be right", i, r->name);
        m->value[i] = r->reset;
    }
    m->pointer = pointer;
}

/* Which bits byte number `k` on the bus holds. */
static inline unsigned regmap_shift(const regmap_row *r, unsigned k) {
    return 8 * (REGMAP_LITTLE ? k : r->bytes - 1 - k);
}

static inline void regmap_advance(nh_part *p, regmap *m) {
    (void)p;
    if (REGMAP_NEXT)
        m->pointer = m->pointer == REGMAP_LAST ? REGMAP_WRAP : m->pointer + 1;
}

/* Which row the next byte belongs to and which of its bytes it is. */
static inline int regmap_place(nh_part *p, regmap *m, unsigned *byte) {
    (void)p;
    int i = regmap_find(m->pointer, REGMAP_NEXT);
    *byte = REGMAP_NEXT ? m->pointer - REGMAP[i].address : m->moved;
    if (!i && regmap_first(m, REGMAP_UNKNOWN))
        nh_note(p, "there is no register 0x%02x", m->pointer);
    if (i && *byte >= REGMAP[i].bytes && regmap_first(m, REGMAP_TOO_LONG))
        nh_note(p, "%s has %u bytes, and firmware goes on after them", REGMAP[i].name, REGMAP[i].bytes);
    return i && *byte < REGMAP[i].bytes ? i : 0;
}

/* What has come of a register gets into it. */
static inline void regmap_commit(nh_part *p, void *state, regmap *m, int i) {
    const regmap_row *r = &REGMAP[i];
    uint64_t came = m->came, sent = m->moving, old = m->value[i];
    if (!((r->writable | r->pulse | r->one_clears) & came) && regmap_first(m, REGMAP_READ_ONLY))
        nh_note(p, "write to %s, which can only be read", r->name);
    m->value[i] = ((old & ~(r->writable & came)) | (sent & r->writable & came)) & ~(sent & came & r->one_clears);
    m->moving = m->came = 0;
    regmap_written(p, state, r->address, (old & ~came) | (sent & came));
}

/* The transfer ends or starts anew with a part of a register sent. A chip whose
 * addresses count bytes has taken them, the others wait for the last one. */
static inline void regmap_stop(nh_part *p, void *state, regmap *m) {
    unsigned last = m->pointer - 1;
    if (m->came && REGMAP_NEXT)
        regmap_commit(p, state, m, regmap_find(last, true));
    else if (m->came && REGMAP_PARTS)
        regmap_commit(p, state, m, regmap_find(m->pointer, false));
    else if (m->came && regmap_first(m, REGMAP_CUT))
        nh_note(p, "a write ended within register 0x%02x, which keeps what it had", m->pointer);
    m->moving = m->came = 0;
    m->moved = 0;
    m->taken = false;
}

static inline bool regmap_start(nh_part *p, void *state, regmap *m, bool read) {
    (void)read;
    regmap_stop(p, state, m);
    m->addressed = 0;
    return true;
}

static inline bool regmap_write(nh_part *p, void *state, regmap *m, uint8_t byte) {
    if (m->addressed < REGMAP_POINTER) {
        m->first = m->addressed++ ? m->first << 8 | byte : byte;
        if (m->addressed == REGMAP_POINTER)
            m->pointer = REGMAP_ADDRESS(m->first);
        return true;
    }
    unsigned k;
    int i = regmap_place(p, m, &k);
    regmap_advance(p, m);
    m->moved = m->moved < 255 ? m->moved + 1 : 255;
    if (i) {
        m->moving |= (uint64_t)byte << regmap_shift(&REGMAP[i], k);
        m->came |= (uint64_t)0xff << regmap_shift(&REGMAP[i], k);
        if (k == REGMAP[i].bytes - 1)
            regmap_commit(p, state, m, i);
    }
    if (REGMAP_PAIRS)
        m->addressed = 0;
    return true;
}

/* The next byte to firmware. What a chip sends where it has no register is not
 * published by most; here it leaves the line alone. */
static inline uint8_t regmap_next(nh_part *p, void *state, regmap *m) {
    unsigned k;
    int i = regmap_place(p, m, &k);
    uint8_t byte = 0xff;
    if (i) {
        const regmap_row *r = &REGMAP[i];
        if (!m->taken) {
            regmap_reading(p, state, r->address);
            m->moving = m->value[i];
            m->value[i] &= ~r->read_clears;
            regmap_read(p, state, r->address, m->moving);
        }
        byte = (uint8_t)(m->moving >> regmap_shift(r, k));
        m->taken = REGMAP_NEXT ? k + 1 < r->bytes : true;
    }
    regmap_advance(p, m);
    m->moved = m->moved < 255 ? m->moved + 1 : 255;
    return byte;
}

#endif
