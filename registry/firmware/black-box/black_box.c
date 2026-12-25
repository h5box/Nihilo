#include "black_box.h"

#include "hal.h"

/* What a room begins with. Behind it, for each channel, the value it had before the oldest change
 * that is kept, and the latest that was kept; then the changes, two words each. */
enum {
    MAGIC,
    LAYOUT, /* of another firmware the numbers of the channels mean something else */
    NEXT,   /* where the next change goes */
    USED,
    CHECK, /* NEXT and USED once more: the supply may fail between two writes */
    STOPPED,
    SEEN,       /* hal_micros() when anybody was here last */
    SINCE,      /* microseconds from the latest change to that moment, 64 bits */
    FROM = 9,   /* microseconds from the start to the oldest change that was overwritten, 64 bits */
    CAUSE = 11, /* of the latest start that was overwritten */
    BEFORE,     /* one bit for each channel whose first value is known */
    LATEST,
    FIRST_VALUES = 15,
};

#define IS_BOX 0x31584f42u /* "BOX1" */
/* A change is its channel, 5 bits, and the microseconds since the one before. */
#define SHIFT 27
#define LONGEST ((1u << SHIFT) - 1)
enum { WAIT = 30, START = 31 };

static uint32_t *first(const black_box *b) {
    return b->room + FIRST_VALUES;
}

static uint32_t *latest(const black_box *b) {
    return b->room + FIRST_VALUES + b->count;
}

static uint32_t *entry(const black_box *b, uint32_t i) {
    return b->room + FIRST_VALUES + 2 * b->count + 2 * i;
}

static uint64_t wide(const uint32_t *at) {
    return (uint64_t)at[1] << 32 | at[0];
}

static void set_wide(uint32_t *at, uint64_t value) {
    at[0] = (uint32_t)value;
    at[1] = (uint32_t)(value >> 32);
}

static uint32_t mixed(uint32_t hash, uint32_t value) {
    return (hash ^ value) * 16777619u;
}

static uint32_t layout(const black_box *b) {
    uint32_t hash = mixed(2166136261u, b->entries);
    for (uint8_t i = 0; i < b->count; i++) {
        const box_channel *c = &b->channels[i];
        for (const char *s = c->name; *s; s++)
            hash = mixed(hash, (uint8_t)*s);
        hash = mixed(mixed(mixed(hash, c->kind), (uint32_t)c->per_unit), (uint32_t)c->step);
    }
    return hash;
}

static uint32_t check(const uint32_t *room) {
    return ~(room[NEXT] << 16 ^ room[USED]);
}

/* Whether this firmware has left a box in the room, and it is whole. */
static bool is_ours(const black_box *b) {
    const uint32_t *room = b->room;
    return room[MAGIC] == IS_BOX && room[LAYOUT] == layout(b) && room[CHECK] == check(room) &&
           room[NEXT] < b->entries && room[USED] <= b->entries;
}

static bool is_text(const black_box *b, uint32_t id) {
    return id < b->count && (b->channels[id].kind == BOX_COMMAND || b->channels[id].kind == BOX_EVENT);
}

/* The oldest change goes; what it said becomes what was before. */
static void forget(black_box *b, const uint32_t *old) {
    uint32_t *room = b->room, id = old[0] >> SHIFT;
    uint64_t from = wide(&room[FROM]) + (old[0] & LONGEST);
    if (id == START) {
        room[CAUSE] = old[1];
        room[BEFORE] = 0;
        from = 0;
    } else if (id == WAIT) {
        from += (uint64_t)old[1] << SHIFT;
    } else if (id < b->count && !is_text(b, id)) {
        first(b)[id] = old[1];
        room[BEFORE] |= 1u << id;
    }
    set_wide(&room[FROM], from);
}

static void keep(black_box *b, uint32_t id, uint32_t dt, uint32_t value) {
    uint32_t *room = b->room, *to = entry(b, room[NEXT]);
    if (room[USED] == b->entries)
        forget(b, to);
    else
        room[USED]++;
    to[0] = id << SHIFT | dt;
    to[1] = value;
    room[NEXT] = room[NEXT] + 1 == b->entries ? 0 : room[NEXT] + 1;
    room[CHECK] = check(room);
}

static void keep_now(black_box *b, uint32_t id, uint32_t value) {
    uint64_t since = wide(&b->room[SINCE]);
    if (since >> SHIFT)
        keep(b, WAIT, 0, (uint32_t)(since >> SHIFT));
    keep(b, id, (uint32_t)since & LONGEST, value);
    set_wide(&b->room[SINCE], 0);
}

static void look_at_clock(black_box *b) {
    uint32_t now = hal_micros();
    set_wide(&b->room[SINCE], wide(&b->room[SINCE]) + (uint32_t)(now - b->room[SEEN]));
    b->room[SEEN] = now;
}

void box_empty(black_box *b) {
    if (!b->entries)
        return;
    for (uint32_t i = 0; i < FIRST_VALUES; i++)
        b->room[i] = 0;
    b->room[LAYOUT] = layout(b);
    b->room[SEEN] = hal_micros();
    b->room[FROM] = b->room[SEEN];
    b->room[CHECK] = check(b->room);
    b->room[MAGIC] = IS_BOX;
}

bool box_begin(black_box *b, uint32_t *room, size_t bytes, const box_channel *channels, uint8_t count, int cause) {
    size_t words = bytes / 4, head = FIRST_VALUES + 2u * count;
    b->room = room;
    b->channels = channels;
    b->count = count;
    b->entries = 0;
    if (count > BOX_CHANNELS || words < head + 16)
        return false;
    b->entries = (uint32_t)(words - head) / 2;
    if (b->entries > UINT16_MAX)
        b->entries = UINT16_MAX;
    if (!is_ours(b))
        box_empty(b);
    if (room[STOPPED])
        return true;
    /* With the time for which it had still been heard of. Nobody knows how long the device was off. */
    keep_now(b, START, (uint32_t)cause);
    set_wide(&room[SINCE], hal_micros());
    room[SEEN] = hal_micros();
    room[LATEST] = 0;
    return true;
}

void box_note(black_box *b, uint8_t channel, int32_t value) {
    if (!b->entries || channel >= b->count || b->room[STOPPED])
        return;
    look_at_clock(b);
    uint32_t *known = &b->room[LATEST], bit = 1u << channel, *old = &latest(b)[channel];
    uint32_t change = value > (int32_t)*old ? (uint32_t)value - *old : *old - (uint32_t)value;
    if (*known & bit && change <= (uint32_t)b->channels[channel].step)
        return;
    *known |= bit;
    *old = (uint32_t)value;
    keep_now(b, channel, (uint32_t)value);
}

/* Four bytes at a time; a piece with a zero in it is the last one, and there always is one. */
void box_text(black_box *b, uint8_t channel, const char *text, size_t n) {
    if (!b->entries || channel >= b->count || b->room[STOPPED])
        return;
    look_at_clock(b);
    for (size_t i = 0; i <= n; i += 4) {
        uint32_t piece = 0;
        for (size_t k = 0; k < 4 && i + k < n; k++)
            piece |= (uint32_t)(uint8_t)text[i + k] << (8 * k);
        keep_now(b, channel, piece);
    }
}

void box_stop(black_box *b) {
    if (b->entries && !b->room[STOPPED]) {
        look_at_clock(b);
        b->room[STOPPED] = 1;
    }
}

void box_go_on(black_box *b) {
    if (!b->entries || !b->room[STOPPED])
        return;
    uint32_t cause = b->room[CAUSE];
    box_empty(b);
    b->room[CAUSE] = cause;
}

bool box_copy(const black_box *b, black_box *copy, uint32_t *room, size_t bytes) {
    size_t words = bytes / 4, head = FIRST_VALUES + 2u * b->count;
    *copy = (black_box){.room = room, .channels = b->channels, .count = b->count};
    if (!b->entries || words < head + 16)
        return false;
    copy->entries = (uint32_t)(words - head) / 2 < b->entries ? (uint32_t)(words - head) / 2 : b->entries;
    for (uint32_t i = 0; i < words; i++)
        room[i] = i < head ? b->room[i] : 0;
    room[LAYOUT] = layout(copy);
    room[NEXT] = room[USED] = 0;
    uint32_t at = b->room[USED] < b->entries ? 0 : b->room[NEXT];
    for (uint32_t n = b->room[USED]; n; n--) {
        const uint32_t *e = entry(b, at);
        keep(copy, e[0] >> SHIFT, e[0] & LONGEST, e[1]);
        at = at + 1 == b->entries ? 0 : at + 1;
    }
    room[CHECK] = check(room);
    box_stop(copy);
    return true;
}

bool box_open(black_box *b, uint32_t *room, size_t bytes, const box_channel *channels, uint8_t count) {
    size_t words = bytes / 4, head = FIRST_VALUES + 2u * count;
    *b = (black_box){.room = room, .channels = channels, .count = count};
    if (count > BOX_CHANNELS || words < head + 16)
        return false;
    b->entries = (uint32_t)(words - head) / 2;
    /* The original may have had less room than this. */
    while (b->entries >= 8 && !is_ours(b))
        b->entries--;
    if (b->entries < 8)
        b->entries = 0;
    return b->entries;
}

bool box_stopped(const black_box *b) {
    return b->entries && b->room[STOPPED];
}

typedef struct {
    void (*put)(void *to, const char *text, size_t n);
    void *to;
    uint32_t crc; /* CRC-32 of IEEE 802.3 over all but the ends of the lines */
} printer;

static void print(printer *p, const char *text) {
    size_t n = 0;
    for (; text[n]; n++) {
        if (text[n] == '\r' || text[n] == '\n')
            continue;
        p->crc ^= (uint8_t)text[n];
        for (int bit = 0; bit < 8; bit++)
            p->crc = p->crc >> 1 ^ (p->crc & 1 ? 0xedb88320u : 0);
    }
    p->put(p->to, text, n);
}

static void print_number(printer *p, uint64_t value, bool negative) {
    char text[24], *at = text + sizeof text;
    *--at = 0;
    do
        *--at = (char)('0' + value % 10);
    while (value /= 10);
    if (negative)
        *--at = '-';
    *--at = ' ';
    print(p, at);
}

static void print_signed(printer *p, int32_t value) {
    print_number(p, value < 0 ? 0u - (uint32_t)value : (uint32_t)value, value < 0);
}

void box_print(const black_box *b, const char *device, const char *ask,
               void (*put)(void *to, const char *text, size_t n), void *to) {
    static const char *const KINDS[] = {" input ", " measured ", " state ", " count ", " command ", " event "};
    printer p = {put, to, ~0u};
    if (!b->entries)
        return;
    const uint32_t *room = b->room;
    print(&p, "\r\n@box 1 ");
    print(&p, device);
    print(&p, " ");
    print(&p, ask);
    for (uint8_t i = 0; i < b->count; i++) {
        const box_channel *c = &b->channels[i];
        print(&p, "\r\n@channel");
        print_number(&p, i, false);
        print(&p, KINDS[c->kind]);
        print(&p, c->name);
        print_signed(&p, c->per_unit);
        print_signed(&p, c->step);
        print(&p, " ");
        print(&p, c->unit);
    }
    uint32_t at = room[USED] < b->entries ? 0 : room[NEXT];
    if (!room[USED] || entry(b, at)[0] >> SHIFT != START) {
        print(&p, "\r\n@from");
        print_number(&p, wide(&room[FROM]), false);
        print_number(&p, room[CAUSE], false);
        for (uint8_t i = 0; i < b->count; i++)
            if (room[BEFORE] >> i & 1) {
                print(&p, "\r\n@before");
                print_number(&p, i, false);
                print_signed(&p, (int32_t)first(b)[i]);
            }
    }
    /* Whoever prints has been seen, but the box itself is not changed by being read. */
    uint64_t now = wide(&room[SINCE]) + (room[STOPPED] ? 0 : (uint32_t)(hal_micros() - room[SEEN]));
    uint64_t waited = 0;
    for (uint32_t n = room[USED]; n; n--) {
        const uint32_t *e = entry(b, at);
        uint32_t id = e[0] >> SHIFT;
        at = at + 1 == b->entries ? 0 : at + 1;
        if (id == WAIT) {
            waited = (uint64_t)e[1] << SHIFT;
            continue;
        }
        print(&p, id == START ? "\r\n@start" : "\r\n@");
        print_number(&p, waited + (e[0] & LONGEST), false);
        if (id != START)
            print_number(&p, id, false);
        print_signed(&p, (int32_t)e[1]);
        waited = 0;
    }
    print(&p, room[STOPPED] ? "\r\n@stopped" : "\r\n@now");
    print_number(&p, now, false);
    print(&p, "\r\n@end");
    print_number(&p, ~p.crc, false);
    print(&p, "\r\n");
}
