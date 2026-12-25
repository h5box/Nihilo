#include "mcp2518fd_drv.h"

/* Of the register OSC, DS20006027B, pages 16 and 17. */
enum { PLLEN = 1 << 0, CLKO_BY_10 = 3 << 5, PLLRDY = 1 << 8, OSCRDY = 1 << 10 };
enum { READ = 0x3, WRITE = 0x2 };
enum { CON = 0x000, NBT = 0x004, DBT = 0x008, TDC = 0x00c, TREC = 0x034, TXQ = 0x050, RX = 0x05c, FILTER = 0x1d0 };
enum { STATUS = 4, PLACE = 8, RAM = 0x400, OSC = 0xe00, ECC = 0xe0c };
enum { RECEIVED = 1, FULL_LOST = 8, SENDABLE = 1, IDLE = 4 };
enum { CONFIGURATION = 4, NORMAL = 0, QUEUE = 8, WAITING = 16 };

static uint8_t swap(const mcp2518fd *d, uint8_t out) {
    uint8_t in = 0;
    for (int bit = 7; bit >= 0; bit--) {
        hal_pin_write(d->sdi, out >> bit & 1);
        hal_pin_write(d->sck, true);
        in = (uint8_t)(in << 1 | hal_pin_read(d->sdo));
        hal_pin_write(d->sck, false);
    }
    return in;
}

static void begin(const mcp2518fd *d, uint8_t command, uint16_t at) {
    hal_pin_write(d->cs, false);
    swap(d, (uint8_t)(command << 4 | at >> 8));
    swap(d, (uint8_t)at);
}
static void end(const mcp2518fd *d) {
    hal_pin_write(d->cs, true);
}

static uint32_t word(const mcp2518fd *d, uint32_t out) {
    uint32_t in = 0;
    for (int i = 0; i < 4; i++)
        in |= (uint32_t)swap(d, (uint8_t)(out >> (8 * i))) << (8 * i);
    return in;
}

static uint32_t get(const mcp2518fd *d, uint16_t at) {
    begin(d, READ, at);
    uint32_t v = word(d, 0);
    end(d);
    return v;
}
static void put(const mcp2518fd *d, uint16_t at, uint32_t v) {
    begin(d, WRITE, at);
    word(d, v);
    end(d);
}
static void put_byte(const mcp2518fd *d, uint16_t at, uint8_t v) {
    begin(d, WRITE, at);
    swap(d, v);
    end(d);
}

/* Waits until the bits below `mask` read `want`. */
static int wait(const mcp2518fd *d, uint16_t at, uint32_t mask, uint32_t want) {
    uint32_t begun = hal_millis();
    while ((get(d, at) & mask) != want)
        if (hal_millis() - begun > 20)
            return HAL_ETIMEOUT;
    return 0;
}

/* Quanta of one period of the clock as long as they fit, sampled after four fifths of the bit. */
static bool split(uint32_t clock, uint32_t rate, uint32_t most, uint32_t *before, uint32_t *after) {
    if (!rate || clock % rate || clock / rate < 5 || clock / rate > most)
        return false;
    uint32_t n = clock / rate;
    *after = n / 5;
    *before = n - 1 - *after;
    return true;
}

int mcp2518fd_start(const mcp2518fd *d, uint32_t clock, uint32_t rate, uint32_t fast) {
    uint32_t before, after, quick, slow;
    bool multiply = clock == 4000000;
    clock = multiply ? 40000000 : clock;
    if (!split(clock, rate, 320, &before, &after) || !split(clock, fast, 40, &quick, &slow))
        return HAL_ERANGE;
    hal_pin_write(d->cs, true);
    hal_pin_write(d->sck, false);
    hal_pin_write(d->sdi, false);
    hal_pin_mode(d->cs, HAL_OUT);
    hal_pin_mode(d->sck, HAL_OUT);
    hal_pin_mode(d->sdi, HAL_OUT);
    hal_pin_mode(d->sdo, HAL_IN);
    hal_sleep_ms(1);
    /* A reset is only for the configuration; a chip that is awake and on the bus is brought there first. */
    put_byte(d, OSC, CLKO_BY_10);
    put_byte(d, CON + 3, CONFIGURATION);
    int e = wait(d, CON, 7u << 21, (uint32_t)CONFIGURATION << 21);
    if (e)
        return HAL_EDATA;
    begin(d, 0, 0);
    end(d);
    /* First the crystal, or what comes in at OSC1; then, on its own bit, the PLL that makes ten times as much of it.
     * Everything after this needs the system clock. */
    put_byte(d, OSC, CLKO_BY_10);
    e = wait(d, OSC, OSCRDY, OSCRDY);
    if (!e && multiply) {
        put_byte(d, OSC, CLKO_BY_10 | PLLEN);
        e = wait(d, OSC, PLLRDY, PLLRDY);
    }
    if (e)
        return e;
    /* The memory is checked from now on, so it has to hold something. */
    put_byte(d, ECC, 1);
    begin(d, WRITE, RAM);
    for (int i = 0; i < 512; i++)
        word(d, i ? 0 : 0x5a17c33c);
    end(d);
    if (get(d, RAM) != 0x5a17c33c)
        return HAL_EDATA;
    /* ISO checksums and the transmit queue, no store of what was sent. */
    put(d, CON, (uint32_t)CONFIGURATION << 24 | 0x00100760);
    put(d, NBT, (before - 1) << 16 | (after - 1) << 8 | (after - 1));
    put(d, DBT, (quick - 1) << 16 | (slow - 1) << 8 | (slow - 1));
    /* The delay of the transceiver is measured, and a bit sampled that much later. */
    put(d, TDC, 2u << 16 | (quick & 63) << 8);
    put(d, TXQ, 7u << 29 | (QUEUE - 1) << 24 | 0x00600000);
    put(d, RX, 7u << 29 | (uint32_t)(WAITING - 1) << 24 | 0x00600000);
    /* Filter 0 takes everything into FIFO 1; its mask is 0 after the reset. */
    put_byte(d, FILTER, 0x81);
    put_byte(d, CON + 3, NORMAL);
    return wait(d, CON, 7u << 21, (uint32_t)NORMAL << 21);
}

static uint8_t code(uint8_t length) {
    static const uint8_t longer[7] = {12, 16, 20, 24, 32, 48, 64};
    if (length <= 8)
        return length;
    for (uint8_t i = 0; i < 7; i++)
        if (longer[i] == length)
            return (uint8_t)(9 + i);
    return 255;
}

int mcp2518fd_send(const mcp2518fd *d, const mcp2518fd_frame *f) {
    uint8_t dlc = code(f->length);
    bool wide = f->flags & MCP2518FD_EXTENDED, fd = f->flags & MCP2518FD_FD;
    if (dlc > (fd ? 15 : 8) || f->id > (wide ? 0x1fffffffu : 0x7ffu))
        return HAL_ERANGE;
    if (!(get(d, TXQ + STATUS) & SENDABLE))
        return HAL_ELATE;
    uint16_t at = (uint16_t)(RAM + get(d, TXQ + PLACE));
    begin(d, WRITE, at);
    word(d, wide ? f->id >> 18 | (f->id & 0x3ffff) << 11 : f->id);
    word(d, (uint32_t)dlc | (wide ? 0x10u : 0) | (f->flags & MCP2518FD_REMOTE ? 0x20u : 0) |
                (fd && f->flags & MCP2518FD_FAST ? 0x40u : 0) | (fd ? 0x80u : 0));
    for (int i = 0; i < f->length || i % 4; i++)
        swap(d, i < f->length ? f->data[i] : 0);
    end(d);
    put_byte(d, TXQ + 1, 3);
    return 0;
}

int mcp2518fd_receive(const mcp2518fd *d, mcp2518fd_frame *f) {
    static const uint8_t lengths[16] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64};
    if (!(get(d, RX + STATUS) & RECEIVED))
        return HAL_ELATE;
    uint16_t at = (uint16_t)(RAM + get(d, RX + PLACE));
    begin(d, READ, at);
    uint32_t id = word(d, 0), with = word(d, 0);
    bool wide = with & 0x10, fd = with & 0x80;
    f->id = wide ? (id & 0x7ff) << 18 | (id >> 11 & 0x3ffff) : id & 0x7ff;
    f->flags = (uint8_t)((wide ? MCP2518FD_EXTENDED : 0) | (with & 0x20 ? MCP2518FD_REMOTE : 0) |
                         (with & 0x40 ? MCP2518FD_FAST : 0) | (fd ? MCP2518FD_FD : 0));
    f->length = lengths[with & 15];
    if (!fd && f->length > 8)
        f->length = 8;
    for (int i = 0; i < f->length || i % 4; i++) {
        uint8_t v = swap(d, 0);
        if (i < f->length)
            f->data[i] = v;
    }
    end(d);
    put_byte(d, RX + 1, 1);
    return 0;
}

bool mcp2518fd_busy(const mcp2518fd *d) {
    return !(get(d, TXQ + STATUS) & IDLE);
}

int mcp2518fd_state(const mcp2518fd *d) {
    uint32_t v = get(d, TREC) >> 16;
    int state = (v & 1 ? MCP2518FD_WARNING : 0) | (v & 0x18 ? MCP2518FD_PASSIVE : 0) | (v & 0x20 ? MCP2518FD_OFF : 0);
    if (get(d, RX + STATUS) & FULL_LOST) {
        state |= MCP2518FD_LOST;
        put_byte(d, RX + STATUS, (uint8_t)~FULL_LOST);
    }
    return state;
}
