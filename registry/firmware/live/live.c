#include "live.h"
#include "hal.h"

/* On the line: frames between zero bytes, each with consistent overhead byte stuffing (S. Cheshire, M. Baker, 1999) and
 * a CRC-16 with the polynomial 0x1021 that begins with 0xffff, least byte first. The first byte says what it is;
 * src/dev/port.rs of nihilo has the other end. */
enum {
    VERSION = 2,
    IS = 'H',      /* version, how it is, channels, numbers, sum of the program */
    CHANNEL = 'N', /* which, per unit, name, 0, unit */
    TAKES = 'L',   /* which, per unit, least, most, name, 0, unit */
    ROW = 'R',     /* number, us, values */
    TEXT = 'T',
    TAKEN = 'K', /* number of the order, whether */
    ASKS = '?',
    ALIVE = 'A',   /* number of the press */
    HEARS = 'W',   /* the same: whether the board has heard of it, and back from there if what is ordered counts now */
    STOPPED = 'S', /* the same: a sign of it came too late */
    LETS_GO = 'X',
    ORDER = 'O', /* number, bytes */
    SETS = 'V',  /* number, and as often as need be: which, value */
    FRESH = 1,   /* of how it is: it has not said so since it began */
    LOOK_ONLY = 2,
    TEXTS = 4,  /* it takes ORDER */
    AROUND = 4, /* bytes of a frame beside its content: one of the stuffing, the sum and the end */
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
    return &l->is.room[at >= l->size ? at - l->size : at];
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

static void add_names(frame *f, const char *name, size_t of_name, const char *unit, size_t of_unit) {
    for (size_t i = 0; i < of_name; i++)
        add(f, (uint8_t)name[i]);
    add(f, 0);
    for (size_t i = 0; i < of_unit; i++)
        add(f, (uint8_t)unit[i]);
}

static bool has_said_who(const live *l) {
    return l->introduced > l->is.channels && !l->limits;
}

/* Who this is comes in pieces, for the room may be small. False: there is none for the next one. */
static bool introduces(live *l) {
    if (!l->introduced) {
        if (!fits(l, 9))
            return false;
        frame f = begins(l, IS);
        add(&f, VERSION);
        add(&f, (uint8_t)((l->fresh ? FRESH : 0) | (l->is.look_only ? LOOK_ONLY : 0) | (l->is.text ? TEXTS : 0)));
        add(&f, l->is.channels);
        add(&f, l->is.numbers);
        add_word(&f, nh_program);
        ends(&f);
        l->fresh = false;
        l->introduced = 1;
        return true;
    }
    bool channel = l->introduced <= l->is.channels;
    uint8_t which = 0;
    if (channel)
        which = (uint8_t)(l->introduced - 1);
    else
        while (!(l->limits >> which & 1))
            which++;
    const live_number *n = channel ? 0 : &l->is.takes[which];
    const char *name = channel ? l->is.says[which].name : n->name, *unit = channel ? l->is.says[which].unit : n->unit;
    size_t of_name = length_of(name), of_unit = length_of(unit);
    if (of_name + of_unit > 56)
        of_name = of_unit = 0;
    if (!fits(l, (channel ? 7u : 15u) + of_name + of_unit))
        return false;
    frame f = begins(l, channel ? CHANNEL : TAKES);
    add(&f, which);
    add_word(&f, (uint32_t)(channel ? l->is.says[which].per_unit : n->per_unit));
    if (!channel) {
        add_word(&f, (uint32_t)n->least);
        add_word(&f, (uint32_t)n->most);
    }
    add_names(&f, name, of_name, unit, of_unit);
    ends(&f);
    if (channel)
        l->introduced++;
    else
        l->limits &= (uint16_t) ~(1u << which);
    return true;
}

static uint16_t each_number(const live *l) {
    return (uint16_t)((1u << l->is.numbers) - 1);
}

bool live_begin(live *l, const live_setup *is) {
    *l = (live){.is = *is};
    if (is->channels > LIVE_CHANNELS || is->numbers > LIVE_NUMBERS || is->bytes < LIVE_LEAST_ROOM ||
        is->bytes < 2u * (4u * is->channels + 9u) || is->bytes > UINT16_MAX || !is->at_once || !is->put)
        return false;
    l->size = (uint16_t)is->bytes;
    if (!l->is.silence_ms)
        l->is.silence_ms = LIVE_SILENCE_MS;
    l->limits = each_number(l);
    l->fresh = true;
    l->sent_us = hal_micros();
    l->byte_ns = is->baud ? 1000000000u / is->baud * 10u : 0;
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
    if (l->tells_heard && fits(l, 2)) {
        frame f = begins(l, HEARS);
        add(&f, l->press);
        ends(&f);
        l->tells_heard = false;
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
    uint32_t some = l->is.at_once;
    if (l->byte_ns) {
        /* So many have left since. More than the hardware holds it cannot have sent. */
        uint32_t now = hal_micros(), gone_us = now - l->sent_us;
        if (gone_us > 1000000)
            gone_us = 1000000;
        uint32_t gone_ns = gone_us * 1000u + l->rest_ns;
        for (some = 0; some < l->is.at_once && gone_ns >= l->byte_ns; some++)
            gone_ns -= l->byte_ns;
        l->sent_us = now;
        l->rest_ns = some < l->is.at_once ? gone_ns : 0;
    }
    if (some > l->used)
        some = l->used;
    while (some) {
        uint32_t end = l->size - l->first, n = some < end ? some : end;
        l->is.put(l->is.to, &l->is.room[l->first], n);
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
    if (!has_room(l, 6 + 4u * l->is.channels))
        return false;
    frame f = begins(l, ROW);
    add(&f, l->rows++);
    add_word(&f, hal_micros());
    for (int i = 0; i < l->is.channels; i++)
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
    l->ordered = 0;
}

bool live_ordered(live *l) {
    if (l->alive && hal_millis() - l->alive_ms >= l->is.silence_ms) {
        l->alive = false;
        l->late = l->tells_late = true;
    }
    if (!l->alive) {
        l->tells_heard = false;
        forgets_order(l);
    }
    return l->alive;
}

static bool in_words(live *l, const uint8_t *from, size_t n) {
    if (!l->is.text)
        return false;
    for (size_t i = 0; i < n; i++)
        l->order[i] = from[i];
    l->order_length = (uint8_t)n;
    return true;
}

static bool is_within(const live_number *n, int32_t value) {
    return value >= n->least && value <= n->most;
}

/* All of them or none. */
static bool in_numbers(live *l, const uint8_t *from, size_t n) {
    uint16_t which = 0;
    if (n % 5)
        return false;
    for (size_t i = 0; i < n; i += 5) {
        const uint8_t *at = &from[i];
        int32_t value = (int32_t)(at[1] | (uint32_t)at[2] << 8 | (uint32_t)at[3] << 16 | (uint32_t)at[4] << 24);
        if (at[0] >= l->is.numbers || which >> at[0] & 1 || !is_within(&l->is.takes[at[0]], value))
            return false;
        which |= (uint16_t)(1u << at[0]);
        l->values[at[0]] = value;
    }
    l->ordered = which;
    return true;
}

static void hears(live *l, uint8_t length) {
    const uint8_t *in = l->in;
    if (in[0] == ASKS && length == 1) {
        /* Somebody has just come: numbers begin anew, and nobody has held the button yet. */
        l->introduced = 0;
        l->limits = each_number(l);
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
        l->alive = !l->is.look_only;
        l->alive_ms = hal_millis();
    } else if (in[0] == HEARS && length == 2) {
        l->tells_heard = live_ordered(l) && in[1] == l->press;
    } else if (in[0] == LETS_GO && length == 1) {
        l->alive = false;
        forgets_order(l);
    } else if ((in[0] == ORDER || in[0] == SETS) && length > 2) {
        /* One that comes twice is answered twice and done once. */
        if (!l->has_last || in[1] != l->last) {
            l->taken = live_ordered(l) && !l->order_length && !l->ordered &&
                       (in[0] == ORDER ? in_words(l, &in[2], length - 2u) : in_numbers(l, &in[2], length - 2u));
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

bool live_told(live *l, uint8_t which, int32_t *value) {
    if (!live_ordered(l) || which >= l->is.numbers || !(l->ordered >> which & 1))
        return false;
    l->ordered &= (uint16_t) ~(1u << which);
    if (!is_within(&l->is.takes[which], l->values[which]))
        return false;
    *value = l->values[which];
    return true;
}

void live_changed(live *l, uint8_t which) {
    if (which < l->is.numbers)
        l->limits |= (uint16_t)(1u << which);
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
