/* A controller that asks five encoders in turn, one word every 200 us, and prints what they say:
 * the angle in tenths of a degree with `A` to `D` or `K` in front, and a letter for a warning. It moves
 * the wires one by one, or with `words` lets the runtime carry bytes as the SPI of a controller does. */
#include "nh_model.h"
#include <stdio.h>

#define HALF (100 * NH_NS)
#define GAP (500 * NH_NS)

/* clock, select, data out, data in, and how the clock rests; then what is said. */
typedef struct bus {
    int clock, select, out, in;
    bool rests_high, late; /* late: data is taken at the falling edge */
    int port;
} bus;
static const bus BUS[5] = {
    {PIN_CLK_A, PIN_CS_A, PIN_MOSI_A, PIN_MISO_A, false, true, PORT_A},
    {PIN_CLK_B, PIN_CS_B, PIN_CLK_A, PIN_MISO_B, false, true, PORT_B},
    {PIN_CLK_C, PIN_CS_C, PIN_MOSI_C, PIN_MISO_C, true, false, PORT_C},
    {PIN_CLK_D, PIN_CS_D, PIN_MOSI_D, PIN_MISO_D, true, false, PORT_D},
    {PIN_CLK_K, PIN_CS_K, PIN_MOSI_K, PIN_MISO_K, true, false, PORT_K},
};

typedef struct reader {
    uint8_t turn; /* which of the transfers */
    uint8_t half; /* of a bit */
    bool set;     /* what is written has been written, or nobody wants it */
    uint8_t left; /* bits that have not been sent */
    uint32_t got;
    uint16_t first;
} reader;

typedef struct transfer {
    uint8_t bus, bits;
    uint64_t word;
} transfer;
/* The angle with compensation, twice, since an answer comes with the next word; SSI has no
 * question; registers 3 and 4; gain; the error register after a word with a bad parity; the
 * fourth on and on from register 3; the fifth, whose first word may answer the command before.
 * Then 999 into registers 7 and 8 of the fourth, 0 into register 9 of the fifth. */
static const transfer STORY[] = {{0, 16, 0xffff},   {0, 16, 0xffff},         {1, 24, 0},      {2, 16, 0x8300},
                                 {2, 16, 0x8400},   {0, 16, 0xfffc},         {0, 16, 0x7fff}, {0, 16, 0x4001},
                                 {0, 16, 0xc000},   {3, 48, 0xa00300000000}, {4, 16, 0},      {4, 32, 0},
                                 {3, 24, 0x60070f}, {3, 24, 0x60089c},       {4, 16, 0x8900}};
enum { STORIES = sizeof STORY / sizeof *STORY, SETUP = STORIES - 3 };

static void say(nh_part *p, char who, unsigned code, const char *more) {
    char text[40];
    int n = snprintf(text, sizeof text, "%c=%u%s ", who, (unsigned)(code * 3600ull >> 14), more);
    for (int i = 0; i < n; i++)
        nh_console(p, (uint8_t)text[i]);
}

static bool odd(uint32_t x) {
    int n = 0;
    for (; x; x &= x - 1)
        n++;
    return n & 1;
}

static void done(nh_part *p, reader *r) {
    uint32_t got = r->got;
    switch (r->turn) {
    case 1:
        say(p, 'A', got & 0x3fff, odd(got) ? " parity" : got >> 14 & 1 ? " error" : "");
        break;
    case 2: {
        /* Dividing all 24 bits by x^6 + x + 1 leaves nothing. */
        uint32_t rest = got;
        for (int i = 23; i >= 6; i--)
            if (rest >> i & 1)
                rest ^= 0x43u << (i - 6);
        say(p, 'B', got >> 10, rest ? " crc" : got >> 6 & 3 ? " field" : "");
        break;
    }
    case 3:
        r->first = got & 0xff;
        break;
    case 4: {
        unsigned code = r->first << 8 | (got & 0xff);
        say(p, 'C', code >> 2, odd(code) ? " parity" : code & 2 ? " field" : "");
        break;
    }
    case 6:
        if (got & 1 << 11)
            say(p, 'W', 0, " weak");
        break;
    case 8: /* it has to complain about the parity of the word before the last */
        say(p, 'E', 0, (got & 0x3fff) == 4 ? " told" : " missed");
        break;
    case 9: {
        /* Dividing all 32 bits by x^8 + x^2 + x + 1 leaves nothing. */
        uint32_t rest = got;
        for (int i = 31; i >= 8; i--)
            if (rest >> i & 1)
                rest ^= 0x107u << (i - 8);
        say(p, 'D', got >> 18, rest ? " crc" : got >> 8 & 7 ? " field" : "");
        break;
    }
    case 11: /* the same twice */
        say(p, 'K', got >> 18, got >> 16 != (got & 0xffff) ? " parity" : "");
        break;
    default:
        break;
    }
}

static void send(nh_part *p, reader *r) {
    const transfer *t = &STORY[r->turn];
    const bus *b = &BUS[t->bus];
    r->left = (uint8_t)(r->left - 8);
    nh_msg m = nh_spi_word(t->word >> r->left & 0xff, 8, 2 * HALF, b->rests_high ? NH_CPOL | NH_CPHA : NH_CPHA);
    nh_send(p, b->port, &m);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    reader *r = state;
    const transfer *t = &STORY[r->turn];
    (void)port;
    r->got = r->got << 8 | nh_value(m);
    if (r->left) {
        send(p, r);
        return;
    }
    r->half = (uint8_t)(2 * t->bits + 1);
    nh_wake_at(p, nh_now(p) + GAP);
}

static void wake(nh_part *p, void *state) {
    reader *r = state;
    const transfer *t = &STORY[r->turn];
    const bus *b = &BUS[t->bus];
    nh_time next = HALF;
    bool now = !r->set && nh_stimulus(p, STIM_SETUP) >= 0.5;
    if (r->turn >= SETUP ? !now : nh_stimulus(p, STIM_READ) < 0.5) {
        r->turn = now ? SETUP : 0;
        nh_wake_at(p, nh_now(p) + 100 * NH_US);
        return;
    }
    if (r->half == 0) {
        nh_drive(p, b->select, NH_LOW);
        r->got = 0;
        next = GAP;
    } else if (r->half == 1 && nh_stimulus(p, STIM_WORDS) >= 0.5) {
        r->left = t->bits;
        send(p, r);
        nh_wake_at(p, NH_NEVER);
        return;
    } else if (r->half <= 2 * t->bits) {
        unsigned bit = t->bits - 1 - (r->half - 1) / 2;
        bool front = r->half & 1;
        nh_drive(p, b->clock, front != b->rests_high ? NH_HIGH : NH_LOW);
        if (front)
            nh_drive(p, b->out, t->word >> bit & 1 ? NH_HIGH : NH_LOW);
        else {
            r->got = r->got << 1 | nh_level(p, b->in);
            next = r->half == 2 * t->bits ? GAP : HALF;
        }
    } else {
        nh_drive(p, b->select, NH_HIGH);
        done(p, r);
        r->set |= r->turn == STORIES - 1;
        r->turn = (uint8_t)((r->turn + 1) % STORIES);
        r->half = 0;
        nh_wake_at(p, nh_now(p) + (r->turn ? 10 * NH_US : NH_MS));
        return;
    }
    r->half++;
    nh_wake_at(p, nh_now(p) + next);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    for (int i = 0; i < 5; i++) {
        nh_drive(p, BUS[i].select, NH_HIGH);
        nh_drive(p, BUS[i].clock, BUS[i].rests_high ? NH_HIGH : NH_LOW);
    }
    nh_wake_at(p, NH_US);
}

const nh_model reader_model = {
    .name = "reader", .state_size = sizeof(reader), .power = power, .wake = wake, .heard = heard};
