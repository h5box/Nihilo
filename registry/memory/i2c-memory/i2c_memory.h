/* EEPROM and FRAM on I2C. The file of each chip says what sets it apart and includes this one:
 *
 *   BYTES     its size
 *   PAGE      so many bytes are written at once, and the address stays within them; 0: no pages
 *   POINTER   bytes of the address
 *   DIALECT   NO_ACK or MUTE: what becomes of the data while the pin PROTECT is high
 *   A0 A1 A2  pins of the address, POWER the supply
 *   MODEL     name of the nh_model
 *
 * Its contents outlast the supply: the part has no `supply` in its `behavior`, so this model runs all
 * the time and looks at the voltage itself. It is empty in the beginning, 0xff everywhere, unless a scenario
 * fills it, from address 0 on.
 *
 * Columns: `cycles`, so many writes the datasheet promises where it is hottest; `write_time` of a page, `quiet` and
 * `writing`, the supply currents; `least`, the voltage from which on it works.
 *
 * Left out: the current of a transfer, what wear does to the bytes, and the identification page. */
#include "nh_model.h"

enum { NO_ACK, MUTE };
/* How often the supply is looked at during a write. */
#define LOOKS 5
#define LONGEST_PAGE 64

typedef struct memory {
    uint8_t inverted[BYTES]; /* so that an empty memory is all zeros */
    uint8_t page[LONGEST_PAGE];
    uint64_t changed; /* bits of `page` that wait for the stop */
    nh_time step;
    uint16_t at;
    uint8_t position; /* in the transfer, up to POINTER */
    uint8_t left;     /* looks until the page is written; 0: at rest */
    bool wired_told, protected_told;
    uint32_t filled; /* bytes that a scenario has put into it at the moment `filling` */
    nh_time filling;
} memory;

static bool works(nh_part *p) {
    return nh_volts(p, POWER) >= nh_param(p, PARAM_LEAST);
}

static void rest(nh_part *p, memory *m) {
    m->left = 0;
    m->changed = 0;
    nh_load(p, POWER, nh_param(p, PARAM_QUIET));
}

/* The package gives the port the address that it has with these pins low. */
static bool wired(nh_part *p, memory *m) {
    if (!nh_level(p, A0) && !nh_level(p, A1) && !nh_level(p, A2))
        return true;
    if (!m->wired_told)
        nh_fault(p, "an address pin is high: only the address with all three low is known to the board");
    m->wired_told = true;
    return false;
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        rest(p, state);
}

static bool start(nh_part *p, void *state, int port, bool read) {
    memory *m = state;
    (void)port;
    /* A START without a STOP before it: what was sent is forgotten. */
    if (!m->left)
        m->changed = 0;
    if (!read)
        m->position = 0;
    return works(p) && !m->left && wired(p, m);
}

static void put(memory *m, uint8_t byte) {
#if PAGE
    m->page[m->at % PAGE] = byte;
    m->changed |= (uint64_t)1 << m->at % PAGE;
    m->at = (uint16_t)((m->at & ~(PAGE - 1)) | ((m->at + 1) & (PAGE - 1)));
#else
    m->inverted[m->at] = (uint8_t)~byte;
    m->at = (uint16_t)((m->at + 1) % BYTES);
#endif
}

static bool take(nh_part *p, void *state, int port, uint8_t byte) {
    memory *m = state;
    (void)port;
    if (!works(p) || m->left)
        return false;
    if (m->position < POINTER) {
        m->at = (uint16_t)((m->position ? m->at << 8 | byte : byte) % BYTES);
        m->position++;
        return true;
    }
    if (nh_level(p, PROTECT)) {
        if (!m->protected_told)
            nh_note(p, "a write while it is protected: nothing changes");
        m->protected_told = true;
        return DIALECT == MUTE;
    }
    put(m, byte);
    return true;
}

static uint8_t give(nh_part *p, void *state, int port) {
    memory *m = state;
    (void)port;
    if (!works(p))
        return 0xff;
    uint8_t byte = (uint8_t)~m->inverted[m->at];
    m->at = (uint16_t)((m->at + 1) % BYTES);
    return byte;
}

static void stop(nh_part *p, void *state, int port) {
    memory *m = state;
    (void)port;
    if (m->left || !m->changed)
        return;
    m->left = LOOKS;
#if PAGE
    /* ST counts for each group of four bytes. */
    for (unsigned i = 0; i < PAGE; i += 4)
        if (m->changed >> i & 15)
            nh_wears(p, (m->at & ~(PAGE - 1u)) + i, 4, nh_param(p, PARAM_CYCLES));
#endif
    m->step = (nh_time)(nh_param(p, PARAM_WRITE_TIME) * 1e12 / LOOKS + 0.5);
    nh_load(p, POWER, nh_param(p, PARAM_WRITING));
    nh_wake_at(p, nh_now(p) + m->step);
}

static void finish(memory *m, uint8_t spoiled) {
#if PAGE
    unsigned first = m->at & ~(PAGE - 1u);
    for (unsigned i = 0; i < PAGE; i++)
        if (m->changed >> i & 1)
            m->inverted[first + i] = (uint8_t)~m->page[i] ^ spoiled;
#else
    (void)m, (void)spoiled;
#endif
}

static void wake(nh_part *p, void *state) {
    memory *m = state;
    if (!works(p)) {
        nh_note(p, "the supply went during a write: nobody knows what the bytes hold now");
        finish(m, 0x5a);
        rest(p, m);
        return;
    }
    if (--m->left) {
        nh_wake_at(p, nh_now(p) + m->step);
        return;
    }
    finish(m, 0);
    rest(p, m);
}

static void fill(nh_part *p, void *state, uint8_t byte) {
    memory *m = state;
    if (m->filling != nh_now(p))
        m->filled = 0;
    m->filling = nh_now(p);
    if (m->filled < BYTES)
        m->inverted[m->filled] = (uint8_t)~byte;
    else if (m->filled == BYTES)
        nh_fault(p, "it is filled with more than the %d bytes that it has", BYTES);
    m->filled++;
}

const nh_model MODEL = {
    .name = "i2c_memory",
    .state_size = sizeof(memory),
    .power = power,
    .wake = wake,
    .i2c_start = start,
    .i2c_write = take,
    .i2c_read = give,
    .i2c_stop = stop,
    .console = fill,
};
