#include "mcp2515_drv.h"

enum { RESET = 0xc0, READ = 0x03, WRITE = 0x02, MODIFY = 0x05, LOAD = 0x40, SEND = 0x80, TAKE = 0x90, STATUS = 0xa0 };
enum { CANSTAT = 0x0e, CANCTRL = 0x0f, CNF3 = 0x28, EFLG = 0x2d, RXB0CTRL = 0x60, RXB1CTRL = 0x70 };
enum { CONFIGURATION = 0x80, EVERYTHING = 0x60, ROLL_OVER = 0x04 };

static uint8_t swap(const mcp2515 *d, uint8_t out) {
    uint8_t in = 0;
    for (int bit = 7; bit >= 0; bit--) {
        hal_pin_write(d->si, out >> bit & 1);
        hal_pin_write(d->sck, true);
        in = (uint8_t)(in << 1 | hal_pin_read(d->so));
        hal_pin_write(d->sck, false);
    }
    return in;
}

static void begin(const mcp2515 *d, uint8_t command) {
    hal_pin_write(d->cs, false);
    swap(d, command);
}
static void end(const mcp2515 *d) {
    hal_pin_write(d->cs, true);
}

static uint8_t get(const mcp2515 *d, uint8_t at) {
    begin(d, READ);
    swap(d, at);
    uint8_t v = swap(d, 0);
    end(d);
    return v;
}
static void put(const mcp2515 *d, uint8_t at, uint8_t v) {
    begin(d, WRITE);
    swap(d, at);
    swap(d, v);
    end(d);
}
static uint8_t status(const mcp2515 *d) {
    begin(d, STATUS);
    uint8_t v = swap(d, 0);
    end(d);
    return v;
}

static int wait_mode(const mcp2515 *d, uint8_t mode) {
    uint32_t begun = hal_millis();
    while ((get(d, CANSTAT) & 0xe0) != mode)
        if (hal_millis() - begun > 20)
            return HAL_EDATA;
    return 0;
}

int mcp2515_start(mcp2515 *d, uint32_t clock, uint32_t rate) {
    /* As many quanta as go, the last quarter of them after the sample. */
    uint32_t half = clock / 2, quanta = 20;
    while (quanta >= 8 && (!rate || half % rate || half / rate % quanta || half / rate / quanta > 64))
        quanta--;
    if (quanta < 8 || half / rate == 0)
        return HAL_ERANGE;
    uint8_t after = (uint8_t)(quanta / 4), before = (uint8_t)(quanta - 1 - after), first = before / 2;
    d->next = 0;
    hal_pin_write(d->cs, true);
    hal_pin_write(d->sck, false);
    hal_pin_write(d->si, false);
    hal_pin_mode(d->cs, HAL_OUT);
    hal_pin_mode(d->sck, HAL_OUT);
    hal_pin_mode(d->si, HAL_OUT);
    hal_pin_mode(d->so, HAL_IN);
    /* A crystal has to run before the chip hears anything. */
    hal_sleep_ms(10);
    begin(d, RESET);
    end(d);
    hal_sleep_ms(1);
    int e = wait_mode(d, CONFIGURATION);
    if (e)
        return e;
    begin(d, WRITE);
    swap(d, CNF3);
    swap(d, (uint8_t)(after - 1));
    swap(d, (uint8_t)(0x80 | (before - first - 1) << 3 | (first - 1)));
    swap(d, (uint8_t)(half / rate / quanta - 1));
    end(d);
    put(d, RXB0CTRL, EVERYTHING | ROLL_OVER);
    put(d, RXB1CTRL, EVERYTHING);
    put(d, CANCTRL, 0);
    return wait_mode(d, 0);
}

int mcp2515_send(const mcp2515 *d, const mcp2515_frame *f) {
    bool wide = f->flags & MCP2515_EXTENDED;
    if (f->length > 8 || f->id > (wide ? 0x1fffffffu : 0x7ffu))
        return HAL_ERANGE;
    /* Of buffers with one priority the highest number goes first, so they are filled from there down. */
    uint8_t waiting = status(d), n = 3;
    for (uint8_t i = 3; i-- > 0;)
        n = waiting >> (2 + 2 * i) & 1 ? i : n;
    if (!n)
        return HAL_ELATE;
    n--;
    uint32_t sid = wide ? f->id >> 18 : f->id;
    begin(d, (uint8_t)(LOAD | n << 1));
    swap(d, (uint8_t)(sid >> 3));
    swap(d, (uint8_t)(sid << 5 | (wide ? 8 | (f->id >> 16 & 3) : 0)));
    swap(d, wide ? (uint8_t)(f->id >> 8) : 0);
    swap(d, wide ? (uint8_t)f->id : 0);
    swap(d, (uint8_t)((f->flags & MCP2515_REMOTE ? 0x40 : 0) | f->length));
    for (int i = 0; i < f->length; i++)
        swap(d, f->data[i]);
    end(d);
    begin(d, (uint8_t)(SEND | 1 << n));
    end(d);
    return 0;
}

int mcp2515_receive(mcp2515 *d, mcp2515_frame *f) {
    uint8_t full = status(d) & 3;
    if (!full)
        return HAL_ELATE;
    uint8_t n = full == 3 ? d->next : full >> 1;
    begin(d, (uint8_t)(TAKE | n << 2));
    uint8_t high = swap(d, 0), low = swap(d, 0), more = swap(d, 0), least = swap(d, 0), with = swap(d, 0);
    bool wide = low & 8;
    uint32_t sid = (uint32_t)high << 3 | low >> 5;
    f->id = wide ? sid << 18 | (low & 3u) << 16 | (uint32_t)more << 8 | least : sid;
    f->flags = (uint8_t)((wide ? MCP2515_EXTENDED : 0) | ((wide ? with & 0x40 : low & 0x10) ? MCP2515_REMOTE : 0));
    f->length = (with & 15) > 8 ? 8 : with & 15;
    for (int i = 0; i < f->length; i++)
        f->data[i] = swap(d, 0);
    /* This empties the buffer. The first one is filled first, so if the other is full now, that one is older than
     * whatever comes. */
    end(d);
    d->next = status(d) >> (1 - n) & 1 ? 1 - n : 0;
    return 0;
}

bool mcp2515_busy(const mcp2515 *d) {
    return status(d) & 0x54;
}

int mcp2515_state(const mcp2515 *d) {
    uint8_t v = get(d, EFLG);
    if (v & 0xc0) {
        begin(d, MODIFY);
        swap(d, EFLG);
        swap(d, 0xc0);
        swap(d, 0);
        end(d);
    }
    return (v & 0x07 ? MCP2515_WARNING : 0) | (v & 0x18 ? MCP2515_PASSIVE : 0) | (v & 0x20 ? MCP2515_OFF : 0) |
           (v & 0xc0 ? MCP2515_LOST : 0);
}
