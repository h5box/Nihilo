/* Models of test/talk: one file, of which each part takes what its names allow. */
#include "nh_model.h"

#define ROOM 64

typedef struct queue {
    uint8_t text[ROOM];
    int first, count, tries;
} queue;

static inline void put(nh_part *p, queue *q, uint8_t byte) {
    if (q->count == ROOM) {
        nh_fault(p, "too much to say");
        return;
    }
    q->text[(q->first + q->count++) % ROOM] = byte;
}
static inline void taken(queue *q) {
    q->first = (q->first + 1) % ROOM;
    q->count--;
}

static inline void write_down(nh_part *p, const nh_msg *m) {
    nh_note(p, "heard %02x%s%s at %.3f us", (unsigned)nh_value(m), m->flags & NH_BAD ? " bad" : "",
            m->flags & NH_BREAK && m->flags & NH_BAD ? " break" : "", (double)nh_now(p) / NH_US);
}

#if defined PARAM_BAUD
#ifdef PORT_BUS
#define PORT PORT_BUS
#else
#define PORT PORT_UART
#endif

static void say(nh_part *p, queue *q) {
    if (q->count) {
        nh_msg m = nh_character(q->text[q->first], (uint32_t)(1e12 / nh_param(p, PARAM_BAUD) + 0.5));
        m.flags = (uint8_t)nh_param(p, PARAM_MODE);
        taken(q);
        nh_send(p, PORT, &m);
    }
}
static void listen(nh_part *p) {
    nh_msg as = nh_character(0, (uint32_t)(1e12 / nh_param(p, PARAM_OWN) + 0.5));
    as.flags = (uint8_t)nh_param(p, PARAM_MODE);
    nh_listen(p, PORT, &as);
}
static void on(nh_part *p, void *state, bool on) {
    (void)state;
#ifdef PIN_TX
    nh_drive(p, PIN_TX, NH_HIGH);
#else
    nh_pull(p, PIN_DATA, NH_HIGH);
#endif
#ifdef PARAM_FROM
    if (on && nh_param(p, PARAM_FROM) > 0) {
        nh_listen(p, PORT, NULL);
        nh_wake_at(p, (nh_time)(nh_param(p, PARAM_FROM) * NH_S + 0.5));
        return;
    }
#endif
    if (on && nh_param(p, PARAM_OWN) > 0) {
        listen(p);
    }
#ifdef PARAM_UNTIL
    if (on && nh_param(p, PARAM_UNTIL) > 0) {
        nh_wake_at(p, (nh_time)(nh_param(p, PARAM_UNTIL) * NH_S + 0.5));
    }
#endif
}
#ifdef PARAM_FROM
static void wake(nh_part *p, void *state) {
    (void)state;
    if (nh_param(p, PARAM_UNTIL) > 0) {
        nh_listen(p, PORT, NULL);
        return;
    }
    listen(p);
}
#endif
static void typed(nh_part *p, void *state, uint8_t byte) {
    queue *q = state;
#ifdef PARAM_MORE
    byte = (uint8_t)(byte + nh_param(p, PARAM_MORE));
#endif
    put(p, q, byte);
    if (nh_can_send(p, PORT)) {
        say(p, q);
    }
}
static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)port, (void)m, (void)good;
    say(p, state);
}
static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)state, (void)port;
    write_down(p, m);
    double own = nh_param(p, PARAM_OWN);
    if (m->flags & NH_BAD && own > 0 && m->bit_ps != (uint32_t)(1e12 / own + 0.5)) {
        nh_note(p, "it was sent with %.0f baud", 1e12 / m->bit_ps);
    }
    nh_console(p, m->data[0]);
}
#ifdef PIN_TX
#define NAME serial
#else
#define NAME onewire
#endif
const nh_model NAME = {
#ifdef PARAM_FROM
    .wake = wake,
#endif
    .name = "talk",
    .state_size = sizeof(queue),
    .power = on,
    .console = typed,
    .sent = sent,
    .heard = heard};

#elif defined PARAM_ID

static void say(nh_part *p, queue *q) {
    if (!q->count || !nh_can_send(p, PORT_CAN) || q->tries) {
        return;
    }
    nh_msg m = {.id = (uint32_t)nh_param(p, PARAM_ID),
                .bit_ps = (uint32_t)(1e12 / nh_param(p, PARAM_RATE) + 0.5),
                .flags = (uint8_t)nh_param(p, PARAM_MODE),
                .length = (uint8_t)nh_param(p, PARAM_LENGTH)};
    m.fast_ps = nh_param(p, PARAM_FAST) > 0 ? (uint32_t)(1e12 / nh_param(p, PARAM_FAST) + 0.5) : 0;
    for (int i = 0; i < m.length; i++) {
        m.data[i] = q->text[q->first];
    }
    q->tries = 1;
    nh_send(p, PORT_CAN, &m);
}
static void on(nh_part *p, void *state, bool on) {
    (void)state;
    nh_msg as = {.bit_ps = (uint32_t)(1e12 / nh_param(p, PARAM_RATE) + 0.5), .flags = (uint8_t)nh_param(p, PARAM_MODE)};
    as.fast_ps = nh_param(p, PARAM_FAST) > 0 ? (uint32_t)(1e12 / nh_param(p, PARAM_FAST) + 0.5) : 0;
    if (on) {
        nh_drive(p, PIN_TX, NH_HIGH);
        nh_listen(p, PORT_CAN, &as);
    }
}
static void typed(nh_part *p, void *state, uint8_t byte) {
    put(p, state, byte);
    say(p, state);
}
static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    queue *q = state;
    nh_note(p, "sent %02x%s at %.3f us", m->data[0],
            good                ? ""
            : m->flags & NH_BAD ? " broken"
                                : " unheard",
            (double)nh_now(p) / NH_US);
    if (good || q->tries >= nh_param(p, PARAM_TRIES)) {
        taken(q);
        q->tries = 0;
        say(p, q);
        return;
    }
    q->tries++;
    nh_msg again = *m;
    again.flags &= (uint8_t)~NH_BAD;
    nh_send(p, port, &again);
}
static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)state, (void)port;
    nh_note(p, "heard %02x from %x%s at %.3f us", m->data[0], m->id, m->flags & NH_BAD ? " bad" : "",
            (double)nh_now(p) / NH_US);
}
const nh_model cannode = {
    .name = "can", .state_size = sizeof(queue), .power = on, .console = typed, .sent = sent, .heard = heard};

#elif defined PARAM_PID

static void typed(nh_part *p, void *state, uint8_t byte) {
    (void)state;
    nh_msg m = {.id = (uint32_t)nh_param(p, PARAM_PID) | (uint32_t)nh_param(p, PARAM_TOKEN) << 8,
                .bit_ps = NH_USB_BIT_PS,
                .length = (uint8_t)nh_param(p, PARAM_LENGTH)};
    for (int i = 0; i < m.length; i++) {
        m.data[i] = byte;
    }
    nh_send(p, PORT_USB, &m);
}
static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)state, (void)port;
    nh_note(p, "heard %05x and %d times %02x%s at %.3f us", m->id, m->length, m->data[0],
            m->flags & NH_BAD ? " bad" : "", (double)nh_now(p) / NH_US);
}
const nh_model usbend = {.name = "usb", .console = typed, .heard = heard};

#elif defined PIN_H

static void follow(nh_part *p) {
    bool on = !nh_level(p, PIN_S);
    nh_pass(p, PORT_CAN, PORT_BUS, 60 * NH_NS, on);
    nh_pass(p, PORT_BUS, PORT_CAN, 60 * NH_NS, on);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_pull(p, PIN_S, NH_HIGH);
        follow(p);
    }
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)high;
    if (pin == PIN_S) {
        follow(p);
    }
}
const nh_model candriver = {.name = "can driver", .power = power, .edge = edge};

#elif defined PIN_VCC && !defined PIN_DE && !defined STIM_EDGES

typedef struct diary {
    int flash, ram;
} diary;

static void power(nh_part *p, void *state, bool on) {
    diary *s = state;
    if (on) {
        nh_note(p, "on %d %d", ++s->flash, ++s->ram);
    }
}
const nh_model diary_model = {
    .name = "diary", .state_size = sizeof(diary), .keeps = offsetof(diary, ram), .power = power};

#elif defined PIN_NRE

static void follow(nh_part *p) {
    nh_pass(p, PORT_UART, PORT_BUS, 20 * NH_NS, nh_level(p, PIN_DE));
    nh_pass(p, PORT_BUS, PORT_UART, 30 * NH_NS, !nh_level(p, PIN_NRE));
#ifdef ELEM_AH_CLOSED
    nh_tune(p, ELEM_AH_CLOSED, nh_level(p, PIN_DE));
    nh_tune(p, ELEM_BL_CLOSED, nh_level(p, PIN_DE));
#endif
#ifdef ELEM_HIGH_A_CLOSED
    bool on = nh_level(p, PIN_DE), high = nh_level(p, PIN_D);
    nh_tune(p, ELEM_HIGH_A_CLOSED, on && high);
    nh_tune(p, ELEM_LOW_B_CLOSED, on && high);
    nh_tune(p, ELEM_LOW_A_CLOSED, on && !high);
    nh_tune(p, ELEM_HIGH_B_CLOSED, on && !high);
#endif
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        follow(p);
    }
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)high;
    if (pin == PIN_D || pin == PIN_DE || pin == PIN_NRE) {
        follow(p);
    }
}
const nh_model pairdriver = {.name = "pair driver", .power = power, .edge = edge};

#ifdef STIM_REST
static void minded(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index;
    nh_drive(p, PIN_R, value > 1 ? NH_Z : value > 0 ? NH_HIGH : NH_LOW);
}
const nh_model pairminded = {.name = "pair minded", .power = power, .edge = edge, .stimulus = minded};
#else
/* Drives R itself while nothing is passed on to it, once, and says that again and again. */
static void keep(nh_part *p, void *state, bool on) {
    power(p, state, on);
    if (on) {
        nh_drive(p, PIN_R, NH_LOW);
    }
}
const nh_model pairkeeper = {.name = "pair keeper", .power = keep, .edge = edge};
#endif

#elif defined PARAM_RATE

static void say(nh_part *p, queue *q) {
    if (!q->count) {
        nh_drive(p, PIN_CS, NH_HIGH);
        return;
    }
    int bytes = ((int)nh_param(p, PARAM_BITS) + 7) / 8;
    uint32_t word = 0;
    for (int i = 0; i < bytes && q->count; i++) {
        word = word << 8 | q->text[q->first];
        taken(q);
    }
    nh_msg m = nh_spi_word(word, (int)nh_param(p, PARAM_BITS), (uint32_t)(1e12 / nh_param(p, PARAM_RATE) + 0.5),
                           (uint8_t)nh_param(p, PARAM_MODE));
    nh_send(p, PORT_SPI, &m);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_drive(p, PIN_CS, NH_HIGH);
        nh_drive(p, PIN_SCK, (int)nh_param(p, PARAM_MODE) & NH_CPOL ? NH_HIGH : NH_LOW);
        nh_drive(p, PIN_MOSI, NH_LOW);
    }
}
static void typed(nh_part *p, void *state, uint8_t byte) {
    queue *q = state;
    bool first = !q->count, lead = nh_param(p, PARAM_LEAD) > 0;
    put(p, q, byte);
    if (first) {
        nh_drive(p, PIN_CS, NH_LOW);
    }
    if (first && lead) {
        nh_wake_at(p, nh_now(p) + NH_US);
    } else if (!lead && nh_can_send(p, PORT_SPI)) {
        say(p, q);
    }
}
static void wake(nh_part *p, void *state) {
    say(p, state);
}
static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)port;
    nh_note(p, "got %0*x at %.3f us", (m->bits + 3) / 4, (unsigned)nh_value(m), (double)nh_now(p) / NH_US);
    if (((queue *)state)->count) {
        say(p, state);
    } else { /* CS after the last edge of the clock */
        nh_wake_at(p, nh_now(p) + 20 * NH_NS);
    }
}
const nh_model spihost = {
    .name = "spi", .state_size = sizeof(queue), .power = power, .console = typed, .wake = wake, .heard = heard};

#elif defined PIN_EITHER

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    (void)state, (void)port;
    if (bits) {
        nh_note(p, "word %02x", (unsigned)in);
    }
    return 0x5a;
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state;
    if (pin != PIN_CS) {
        nh_note(p, pin == PIN_SCK ? "clock %d" : "data %d", high);
    }
}
const nh_model spiboth = {.name = "spi either way", .spi = spi, .edge = edge};

#elif defined PIN_NSS

typedef struct shift {
    uint32_t in, out, kept;
    int count;
} shift;

static void show(nh_part *p, shift *s) {
    int bits = (int)nh_param(p, PARAM_BITS);
    nh_drive(p, PIN_MISO, s->out >> (bits - 1 - s->count % bits) & 1 ? NH_HIGH : NH_LOW);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    shift *s = state;
    int bits = (int)nh_param(p, PARAM_BITS), mode = (int)nh_param(p, PARAM_MODE);
    if (pin == PIN_NSS) {
        if (high && s->count) {
            nh_fault(p, "let go after %d bits", s->count);
        }
        *s = (shift){.out = 0xa5a5a5a5};
        nh_drive(p, PIN_MISO, NH_Z);
        if (!high && !(mode & NH_CPHA)) {
            show(p, s);
        }
        return;
    }
    if (pin != PIN_SCK || nh_level(p, PIN_NSS)) {
        return;
    }
    bool first = high != !!(mode & NH_CPOL);
    if (first != !!(mode & NH_CPHA)) {
        s->in = s->in << 1 | nh_level(p, PIN_MOSI);
        if (++s->count == bits) {
            nh_note(p, "word %0*x at %.3f us", (bits + 3) / 4, (unsigned)s->in, (double)nh_now(p) / NH_US);
            *s = (shift){.out = s->in};
        }
    } else {
        show(p, s);
    }
}
const nh_model spiedges = {.name = "spi by edges", .state_size = sizeof(shift), .edge = edge};

#elif defined PIN_MISO && !defined PARAM_BITS

const nh_model spimute = {.name = "spi mute"};

#elif defined PIN_MISO

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_pull(p, PIN_CS, NH_HIGH);
        nh_msg as = nh_spi_word(0, (int)nh_param(p, PARAM_BITS), 0, (uint8_t)nh_param(p, PARAM_MODE));
        nh_listen(p, PORT_SPI, &as);
    }
}
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    (void)state;
    nh_when w = nh_when_of(p, port);
    double late = nh_param(p, PARAM_LATE);
    if (late > 0) {
        nh_note(p, "from %.3f to %.3f, bits of %u", (double)w.from / NH_US, (double)w.until / NH_US,
                (unsigned)w.bit_ps);
        nh_answer_from(p, port, w.until + (nh_time)(late * (double)NH_S), 0);
        return ~0u;
    }
    if (!bits) {
        return 0xa5a5a5a5;
    }
    nh_note(p, "word %0*x at %.3f us", (bits + 3) / 4, in, (double)nh_now(p) / NH_US);
    return in;
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    bool *selected = state;
    if (pin == PIN_CS) {
        if (high && *selected) {
            nh_note(p, "let go");
        }
        *selected = !high;
    }
}
const nh_model spipart = {.name = "spi part", .state_size = sizeof(bool), .power = power, .spi = spi, .edge = edge};

#elif defined STIM_DUTY

static void turned(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    nh_note(p, nh_pulses_heard(p, PIN_OUT) ? "will be told" : "will be seen");
    if (nh_stimulus(p, STIM_HERTZ) > 0) {
        (nh_stimulus(p, STIM_AROUND) != 0 ? nh_pwm_around : nh_pwm)(p, PIN_OUT, nh_stimulus(p, STIM_HERTZ),
                                                                    nh_stimulus(p, STIM_DUTY));
    } else {
        nh_drive(p, PIN_OUT, NH_LOW);
    }
}
const nh_model pulser = {.name = "pulser", .stimulus = turned};

#elif defined STIM_WARMTH

static void warm(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index;
    nh_tell(p, NH_TEMPERATURE, value);
}
const nh_model mat = {.name = "mat", .stimulus = warm};

#elif defined STIM_TORQUE

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
        nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRY), nh_param(p, PARAM_VISCOUS));
    }
}
static void turned(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_TORQUE) {
        nh_torque(p, PIN_SHAFT, value);
    } else if (index == STIM_STOP) {
        nh_stops(p, PIN_SHAFT, -value, value);
    } else {
        nh_shaft_load others = nh_on_shaft(p, PIN_SHAFT);
        nh_note(p, "angle %.12g speed %.12g amps %.9g %.9g %.9g others %g %g", nh_angle(p, PIN_SHAFT),
                nh_speed(p, PIN_SHAFT), nh_amps(p, ELEMENT_R), nh_amps(p, ELEMENT_L), nh_amps(p, ELEMENT_D),
                others.torque, others.inertia);
    }
}
const nh_model motor = {.name = "motor", .power = power, .stimulus = turned};

#elif defined ELEMENT_E

static void looked(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    nh_note(p, "amps %.9g %.9g %.9g %.9g", nh_amps(p, ELEMENT_E), nh_amps(p, ELEMENT_R), nh_amps(p, ELEMENT_L),
            nh_amps(p, ELEMENT_D));
}
const nh_model push = {.name = "push", .stimulus = looked};

#elif defined PARAM_FRAMES

/* Each letter is a frame: left the letter, right what it lacks to 0xff, both in the uppermost of 24 bits. */
static void say(nh_part *p, queue *q) {
    uint32_t c = q->text[q->first];
    taken(q);
    nh_msg m = nh_sound_frame(c << 24 | 0x100, (0xff - c) << 24, (int)nh_param(p, PARAM_BITS),
                              (uint32_t)(1e12 / nh_param(p, PARAM_FRAMES) / 2 / nh_param(p, PARAM_BITS) + 0.5));
    nh_send(p, PORT_SOUND, &m);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_drive(p, PIN_BCK, NH_LOW);
        nh_drive(p, PIN_WS, NH_LOW);
        nh_drive(p, PIN_PLAY, NH_LOW);
    }
}
static void typed(nh_part *p, void *state, uint8_t byte) {
    put(p, state, byte);
    if (nh_can_send(p, PORT_SOUND)) {
        say(p, state);
    }
}
static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)port;
    nh_note(p, "got %08x %08x at %.3f us", (unsigned)nh_sample(m, 0), (unsigned)nh_sample(m, 1),
            (double)nh_now(p) / NH_US);
    if (((queue *)state)->count) {
        say(p, state);
    }
}
const nh_model soundhost = {
    .name = "sound", .state_size = sizeof(queue), .power = power, .console = typed, .heard = heard};

#elif defined PARAM_CHANNELS

static unsigned sound(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]) {
    (void)state, (void)port;
    nh_note(p, "frame %08x %08x of %d at %.3f us", (unsigned)nh_sample(in, 0), (unsigned)nh_sample(in, 1), in->bits,
            (double)nh_now(p) / NH_US);
    out[0] = nh_sample(in, 0) ^ 0xffffffff;
    out[1] = nh_sample(in, 1) ^ 0xffffffff;
    return (unsigned)nh_param(p, PARAM_CHANNELS);
}
const nh_model soundpart = {.name = "sound part", .sound = sound};

#elif defined PARAM_SLOT

/* Reads the bus as the specification of Philips says, bit by bit: the first bit of a channel comes at the second
 * rising edge of the clock after `ws` has changed. */
typedef struct ear {
    bool ws, begun;
    uint32_t value;
    int bits;
} ear;
static void edge(nh_part *p, void *state, int pin, bool high) {
    ear *e = state;
    if (pin != PIN_BCK || !high) {
        return;
    }
    e->value = e->value << 1 | nh_level(p, PIN_PLAY);
    e->bits++;
    if (nh_level(p, PIN_WS) != e->ws) { /* this was the last bit of the channel before */
        if (e->begun) {
            nh_note(p, "%s %0*x at %.3f us", e->ws ? "right" : "left", e->bits / 4, (unsigned)e->value,
                    (double)nh_now(p) / NH_US);
        }
        *e = (ear){.ws = !e->ws, .begun = true};
    }
}
const nh_model soundedges = {.name = "sound by edges", .state_size = sizeof(ear), .edge = edge};

#else

/* Follower and Watcher. */
#ifdef STIM_EDGES
static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *t) {
    (void)state, (void)pin;
    nh_note(p, "%.1f Hz %.4f%s from %.3f at %.3f us", t->hertz, t->duty, t->around ? " around" : "",
            (double)t->start / NH_US, (double)nh_now(p) / NH_US);
    return nh_stimulus(p, STIM_EDGES) == 0;
}
static void taste(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    nh_pulses_again(p, PIN_IN);
}
#endif
static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)pin;
    nh_note(p, "%s at %.3f us", high ? "up" : "down", (double)nh_now(p) / NH_US);
}
#ifdef STIM_EDGES
const nh_model follower = {.name = "follower", .pwm = pwm, .edge = edge, .stimulus = taste};
#else
const nh_model watcher = {.name = "watcher", .edge = edge};
#endif
#endif
