#include "live.h"
#include "hal.h"

/* On the line: frames between zero bytes, each with consistent overhead byte stuffing (S. Cheshire, M. Baker, 1999) and
 * a CRC-16 with the polynomial 0x1021 that begins with 0xffff, least byte first. The first byte says what it is;
 * src/dev/port.rs of nihilo has the other end. */
enum {
    VERSION = 1,
    IS = 'H',      /* version, how it is, channels, sum of the program */
    CHANNEL = 'N', /* which, per unit, name, 0, unit */
    TAKES = 'L',   /* least, most, unit */
    ROW = 'R',     /* number, us, values */
    TEXT = 'T',
    TAKEN = 'K', /* number of the order, whether */
    ASKS = '?',
    ALIVE = 'A',   /* number of the press */
    STOPPED = 'S', /* the same: a sign of it came too late */
    LETS_GO = 'X',
    ORDER = 'O', /* number, bytes */
    FRESH = 1,   /* of how it is: it has not said so since it began */
    LOOK_ONLY = 2,
    LIMITED = 4, /* TAKES comes behind the channels */
    AROUND = 4,  /* bytes of a frame beside its content: one of the stuffing, the sum and the end */
};

/* The sum over the program that it is in, written there when it has been linked. */
#ifndef NIHILO_PROGRAM
#define NIHILO_PROGRAM 0u
#endif
__attribute__((used)) static const volatile uint32_t nh_program = NIHILO_PROGRAM;

static uint16_t summed(uint16_t sum, uint8_t byte) {
    sum ^= (uint16_t)(byte << 8);
    for (int i = 0; i < 8; i++)
        sum = (uint16_t)(sum & 0x8000 ? sum << 1 ^ 0x1021 : sum << 1);
    return sum;
}

/* ------------------------------------------------------------------ out */

typedef struct {
    live *l;
    uint16_t code; /* where the length of the piece without zeros will stand */
    uint8_t run;
} frame;

static uint8_t *place(live *l, uint32_t behind) {
    uint32_t at = l->first + behind;
    return &l->room[at >= l->size ? at - l->size : at];
}

static bool fits(const live *l, size_t content) {
    return content + AROUND <= (size_t)(l->size - l->used);
}

static void stuffed(frame *f, uint8_t byte) {
    live *l = f->l;
    if (byte) {
        *place(l, l->used++) = byte;
        f->run++;
        return;
    }
    *place(l, f->code) = f->run;
    f->code = l->used++;
    f->run = 1;
}

static void add(frame *f, uint8_t byte) {
    f->l->sum = summed(f->l->sum, byte);
    stuffed(f, byte);
}

static void add_word(frame *f, uint32_t word) {
    for (int i = 0; i < 4; i++)
        add(f, (uint8_t)(word >> 8 * i));
}

static frame begins(live *l, uint8_t kind) {
    frame f = {.l = l, .code = l->used++, .run = 1};
    l->sum = 0xffff;
    l->said_ms = hal_millis();
    add(&f, kind);
    return f;
}

static void ends(frame *f) {
    uint16_t sum = f->l->sum;
    stuffed(f, (uint8_t)sum);
    stuffed(f, (uint8_t)(sum >> 8));
    *place(f->l, f->code) = f->run;
    *place(f->l, f->l->used++) = 0;
}

static size_t length_of(const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    return n;
}

static bool has_said_who(const live *l) {
    return l->says > l->count + (l->unit ? 1 : 0);
}

/* Who this is comes in pieces, for the room may be small. False: there is none for the next one. */
static bool introduces(live *l) {
    if (l->says == 0) {
        if (!fits(l, 8))
            return false;
        frame f = begins(l, IS);
        add(&f, VERSION);
        add(&f, (uint8_t)((l->fresh ? FRESH : 0) | (l->look_only ? LOOK_ONLY : 0) | (l->unit ? LIMITED : 0)));
        add(&f, l->count);
        add_word(&f, nh_program);
        ends(&f);
        l->fresh = false;
    } else if (l->says > l->count) {
        size_t unit = length_of(l->unit);
        if (unit > 16)
            unit = 0;
        if (!fits(l, 9 + unit))
            return false;
        frame f = begins(l, TAKES);
        add_word(&f, (uint32_t)l->least);
        add_word(&f, (uint32_t)l->most);
        for (size_t i = 0; i < unit; i++)
            add(&f, (uint8_t)l->unit[i]);
        ends(&f);
    } else {
        const live_channel *c = &l->channels[l->says - 1];
        size_t name = length_of(c->name), unit = length_of(c->unit);
        if (name + unit > 56)
            name = unit = 0;
        if (!fits(l, 7 + name + unit))
            return false;
        frame f = begins(l, CHANNEL);
        add(&f, (uint8_t)(l->says - 1));
        add_word(&f, (uint32_t)c->per_unit);
        for (size_t i = 0; i < name; i++)
            add(&f, (uint8_t)c->name[i]);
        add(&f, 0);
        for (size_t i = 0; i < unit; i++)
            add(&f, (uint8_t)c->unit[i]);
        ends(&f);
    }
    l->says++;
    return true;
}

bool live_begin(live *l, const live_channel *channels, uint8_t count, uint8_t *room, size_t bytes, uint32_t baud,
                uint8_t at_once, void (*put)(void *to, const uint8_t *bytes, size_t n), void *to) {
    *l = (live){.channels = channels, .put = put, .to = to, .room = room, .at_once = at_once, .count = count};
    if (count > LIVE_CHANNELS || bytes < LIVE_LEAST_ROOM || bytes < 2u * (4u * count + 9u) || bytes > UINT16_MAX)
        return false;
    l->size = (uint16_t)bytes;
    l->silence_ms = LIVE_SILENCE_MS;
    l->fresh = true;
    l->sent_us = hal_micros();
    l->byte_ns = baud ? 1000000000u / baud * 10u : 0;
    /* Whatever has been on the line before ends here. */
    *place(l, l->used++) = 0;
    return true;
}

/* What became of an order and who this is stand before all else that is said, as far as there is room for them. */
static void goes_first(live *l) {
    if (l->answers && fits(l, 3)) {
        frame f = begins(l, TAKEN);
        add(&f, l->last);
        add(&f, l->taken);
        ends(&f);
        l->answers = false;
    }
    live_ordered(l);
    if (l->tells_late && fits(l, 2)) {
        frame f = begins(l, STOPPED);
        add(&f, l->press);
        ends(&f);
        l->tells_late = false;
    }
    while (!has_said_who(l) && introduces(l)) {
    }
}

void live_beat(live *l) {
    if (!l->size)
        return;
    goes_first(l);
    /* Whoever is silent for a second counts as gone. */
    if (!l->used && hal_millis() - l->said_ms >= 250) {
        frame f = begins(l, TEXT);
        ends(&f);
    }
    uint32_t some = l->at_once;
    if (l->byte_ns) {
        /* So many have left since. More than the hardware holds it cannot have sent. */
        uint32_t now = hal_micros(), gone_us = now - l->sent_us;
        if (gone_us > 1000000)
            gone_us = 1000000;
        uint32_t gone_ns = gone_us * 1000u + l->rest_ns;
        for (some = 0; some < l->at_once && gone_ns >= l->byte_ns; some++)
            gone_ns -= l->byte_ns;
        l->sent_us = now;
        l->rest_ns = some < l->at_once ? gone_ns : 0;
    }
    if (some > l->used)
        some = l->used;
    while (some) {
        uint32_t end = l->size - l->first, n = some < end ? some : end;
        l->put(l->to, &l->room[l->first], n);
        l->first = (uint16_t)(n == end ? 0 : l->first + n);
        l->used = (uint16_t)(l->used - n);
        some -= n;
    }
}

static bool has_room(live *l, size_t content) {
    if (l->size) {
        goes_first(l);
        if (!l->answers && has_said_who(l) && fits(l, content))
            return true;
    }
    l->lost++;
    return false;
}

bool live_row(live *l, const int32_t *values) {
    if (!has_room(l, 6 + 4u * l->count))
        return false;
    frame f = begins(l, ROW);
    add(&f, l->rows++);
    add_word(&f, hal_micros());
    for (int i = 0; i < l->count; i++)
        add_word(&f, (uint32_t)values[i]);
    ends(&f);
    return true;
}

bool live_text(live *l, const void *text, size_t n) {
    if (n > LIVE_ORDER || !has_room(l, 1 + n))
        return false;
    frame f = begins(l, TEXT);
    for (size_t i = 0; i < n; i++)
        add(&f, ((const uint8_t *)text)[i]);
    ends(&f);
    return true;
}

/* ------------------------------------------------------------------ in */

static void forgets_order(live *l) {
    l->order_length = l->order_read = 0;
}

bool live_ordered(live *l) {
    if (l->alive && hal_millis() - l->alive_ms >= l->silence_ms) {
        l->alive = false;
        l->late = l->tells_late = true;
    }
    if (!l->alive)
        forgets_order(l);
    return l->alive;
}

static void hears(live *l, uint8_t length) {
    const uint8_t *in = l->in;
    if (in[0] == ASKS && length == 1) {
        /* Somebody has just come: numbers begin anew, and nobody has held the button yet. */
        l->says = 0;
        l->alive = l->late = l->tells_late = l->has_last = false;
        forgets_order(l);
    } else if (in[0] == ALIVE && length == 2) {
        live_ordered(l);
        if (l->late && in[1] == l->press) {
            /* A machine that has stopped by itself does not go on by itself. Said again, for the first word may be
             * lost. */
            l->tells_late = true;
            return;
        }
        l->late = l->tells_late = false;
        l->press = in[1];
        l->alive = !l->look_only;
        l->alive_ms = hal_millis();
    } else if (in[0] == LETS_GO && length == 1) {
        l->alive = false;
        forgets_order(l);
    } else if (in[0] == ORDER && length > 2) {
        /* One that comes twice is answered twice and done once. */
        if (!l->has_last || in[1] != l->last) {
            l->taken = live_ordered(l) && !l->order_length;
            if (l->taken) {
                l->order_length = (uint8_t)(length - 2);
                for (int i = 0; i < l->order_length; i++)
                    l->order[i] = in[2 + i];
            }
            l->last = in[1];
            l->has_last = true;
        }
        l->answers = true;
    }
}

static void keeps(live *l, uint8_t byte) {
    if (l->length < sizeof l->in)
        l->in[l->length++] = byte;
    else
        l->damaged = true;
}

void live_byte(live *l, uint8_t byte) {
    if (!l->size)
        return;
    if (!byte) {
        if (!l->damaged && !l->left && l->length > 2) {
            uint8_t length = (uint8_t)(l->length - 2);
            uint16_t sum = 0xffff;
            for (int i = 0; i < length; i++)
                sum = summed(sum, l->in[i]);
            if (l->in[length] == (uint8_t)sum && l->in[length + 1] == sum >> 8)
                hears(l, length);
        }
        l->length = l->left = 0;
        l->damaged = l->zero = false;
    } else if (l->left) {
        l->left--;
        keeps(l, byte);
    } else {
        /* The length of the next piece, and with it the zero behind the one before. */
        if (l->zero)
            keeps(l, 0);
        l->zero = byte != 0xff;
        l->left = (uint8_t)(byte - 1);
    }
}

void live_takes(live *l, const char *unit, int32_t least, int32_t most) {
    if (has_said_who(l))
        l->says = (uint8_t)(l->count + 1);
    l->unit = unit;
    l->least = least;
    l->most = most;
}

int live_get(live *l) {
    if (!live_ordered(l) || !l->order_length)
        return -1;
    uint8_t byte = l->order[l->order_read++];
    if (l->order_read == l->order_length)
        forgets_order(l);
    return byte;
}

uint32_t live_lost(const live *l) {
    return l->lost;
}
