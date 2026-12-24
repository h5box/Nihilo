/* A broker of MQTT 3.1.1 after the standard of OASIS (https://docs.oasis-open.org/mqtt/mqtt/v3.1.1/); numbers in
 * brackets are its sections. A client that breaks a rule is a fault and loses its connection. On the console stands
 * every message as `topic text`, whoever publishes it.
 *
 * Quality 2 and sessions that outlast a connection are refused with a fault. A message of quality 1 goes to its
 * subscribers once: over a connection that loses nothing it comes again only when a session is resumed. */
#include "nh_net.h"

enum {
    CLIENTS = 16,
    OUT = 8192,
    IN = 4096,
    TOPICS = 10,
    KEPT = 16,
    TOPIC = 128, /* longest that this knows; the standard allows 65535 */
    TEXT = 2048,
};
enum {
    CONNECT = 1,
    CONNACK,
    PUBLISH,
    PUBACK,
    SUBSCRIBE = 8,
    SUBACK,
    UNSUBSCRIBE,
    UNSUBACK,
    PINGREQ,
    PINGRESP,
    DISCONNECT
};

typedef struct message {
    char topic[TOPIC + 1];
    uint8_t text[TEXT];
    size_t length;
    bool stays; /* RETAIN */
} message;

typedef struct client {
    bool open, known; /* a connection; and CONNECT has been accepted */
    bool on_its_way;  /* a packet that the other side has not taken yet */
    bool ends;        /* as soon as all has been said */
    bool cut;         /* while the broker was frozen; it notices afterwards */
    nh_time speaks, expires;
    char id[257];
    uint16_t keepalive, number;
    bool has_will;
    message will;
    struct {
        char filter[TOPIC + 1];
        uint8_t quality;
    } subscribed[TOPICS];
    int topics;
    uint8_t in[IN], out[OUT];
    size_t got, waiting;
} client;

typedef struct broker_state {
    client clients[CLIENTS];
    message kept[KEPT];
    /* An answer to somebody who wants to connect. */
    nh_time answers[CLIENTS];
    uint8_t answer[CLIENTS];
    char typed[TOPIC + TEXT + 2];
    size_t count;
} broker_state;

static nh_time soon(nh_part *p) {
    return nh_now(p) + (nh_time)(nh_stimulus(p, STIM_DELAY) * (double)NH_S);
}

static void send_kind(nh_part *p, int to, uint8_t kind) {
    nh_packet m = {
        .kind = kind, .wired = true, .network = (uint16_t)nh_param(p, PARAM_NETWORK), .station = (uint16_t)to};
    nh_net_send(p, &m);
}

/* ------------------------------------------------------------------- saying */

static void speak(nh_part *p, broker_state *b, int who) {
    client *c = &b->clients[who];
    c->speaks = NH_NEVER;
    if (!c->open || c->on_its_way || nh_stimulus(p, STIM_FROZEN) >= 0.5)
        return;
    if (!c->waiting) {
        if (c->ends) {
            c->open = false;
            send_kind(p, who, NH_NET_CLOSE);
        }
        return;
    }
    nh_packet m = {
        .kind = NH_NET_DATA, .wired = true, .network = (uint16_t)nh_param(p, PARAM_NETWORK), .station = (uint16_t)who};
    m.length = (uint16_t)(c->waiting < NH_NET_BYTES ? c->waiting : NH_NET_BYTES);
    memcpy(m.data, c->out, m.length);
    c->waiting -= m.length;
    memmove(c->out, c->out + m.length, c->waiting);
    c->on_its_way = true;
    nh_net_send(p, &m);
}

/* `first`: kind and flags (2.2) */
static void say(nh_part *p, client *c, uint8_t first, const uint8_t *body, size_t n) {
    uint8_t head[5] = {first};
    size_t at = 1;
    for (size_t left = n;; left /= 128) { /* 2.2.3 */
        head[at++] = (uint8_t)(left % 128 | (left > 127 ? 128 : 0));
        if (left < 128)
            break;
    }
    if (c->waiting + at + n > OUT) {
        nh_fault(p, "more than %d bytes wait for client `%s`", OUT, c->id);
        return;
    }
    memcpy(c->out + c->waiting, head, at);
    memcpy(c->out + c->waiting + at, body, n);
    c->waiting += at + n;
    if (c->speaks == NH_NEVER)
        c->speaks = soon(p);
}

/* ------------------------------------------------------------------ topics */

/* 4.7: `+` stands for one level, `#` for all that follow and the one above. */
static bool matches(const char *filter, const char *topic) {
    if (*topic == '$' && *filter != '$')
        return false; /* 4.7.2 */
    while (*filter) {
        if (*filter == '#')
            return true;
        if (*filter == '+') {
            filter++;
            topic += strcspn(topic, "/");
        } else if (*filter == *topic) {
            filter++, topic++;
        } else {
            return !*topic && !strcmp(filter, "/#");
        }
    }
    return !*topic;
}

/* Wildcards fill a level, and `#` is the last one. */
static bool is_filter(const char *filter) {
    for (const char *at = filter; *at; at++) {
        bool alone = (at == filter || at[-1] == '/') && (!at[1] || at[1] == '/');
        if ((*at == '+' || *at == '#') && !alone)
            return false;
        if (*at == '#' && at[1])
            return false;
    }
    return *filter;
}

static void pass_on(nh_part *p, client *c, const message *m, uint8_t quality, bool stays) {
    uint8_t body[TOPIC + TEXT + 4];
    size_t topic = strlen(m->topic), n = 2 + topic;
    body[0] = (uint8_t)(topic >> 8), body[1] = (uint8_t)topic;
    memcpy(body + 2, m->topic, topic);
    if (quality) {
        c->number = c->number == 65535 ? 1 : c->number + 1; /* 2.3.1: never 0 */
        body[n++] = (uint8_t)(c->number >> 8), body[n++] = (uint8_t)c->number;
    }
    memcpy(body + n, m->text, m->length);
    say(p, c, (uint8_t)(PUBLISH << 4 | quality << 1 | stays), body, n + m->length);
}

static void publish(nh_part *p, broker_state *b, const message *m, uint8_t quality) {
    for (const char *at = m->topic; *at; at++)
        nh_console(p, (uint8_t)*at);
    nh_console(p, ' ');
    for (size_t i = 0; i < m->length; i++)
        nh_console(p, m->text[i]);
    nh_console(p, '\n');
    if (m->stays) { /* 3.3.1.3: the last one of a topic, an empty one takes it away */
        message *place = NULL;
        for (int i = KEPT - 1; i >= 0; i--)
            if (!b->kept[i].topic[0])
                place = &b->kept[i];
        for (int i = 0; i < KEPT; i++)
            if (!strcmp(b->kept[i].topic, m->topic))
                place = &b->kept[i];
        if (!place)
            nh_fault(p, "more than %d topics with a message that stays", KEPT);
        else if (m->length)
            *place = *m;
        else
            place->topic[0] = 0;
    }
    for (int i = 0; i < CLIENTS; i++) {
        client *c = &b->clients[i];
        int most = -1; /* 3.3.5: once, with the best quality that it has asked for */
        for (int k = 0; c->known && k < c->topics; k++)
            if (matches(c->subscribed[k].filter, m->topic) && c->subscribed[k].quality > most)
                most = c->subscribed[k].quality;
        if (most >= 0)
            pass_on(p, c, m, quality < most ? quality : (uint8_t)most, false);
    }
}

/* ----------------------------------------------------------------- hearing */

/* `well`: after DISCONNECT, which takes the will away (3.14.4) */
static void leave(nh_part *p, broker_state *b, client *c, bool well) {
    bool tells = c->known && c->has_will && !well;
    message will = c->will;
    c->open = c->known = c->has_will = c->ends = c->cut = false;
    c->speaks = c->expires = NH_NEVER;
    c->got = c->waiting = 0;
    c->topics = 0;
    if (tells)
        publish(p, b, &will, 0);
}

static void breaks(nh_part *p, broker_state *b, client *c, const char *what) {
    nh_fault(p, "client `%s` %s", c->id, what);
    send_kind(p, (int)(c - b->clients), NH_NET_CLOSE);
    leave(p, b, c, false);
}

typedef struct reader {
    const uint8_t *at, *end;
    bool broken;
} reader;

static uint32_t number(reader *r, int bytes) {
    uint32_t v = 0;
    if (r->end - r->at < bytes) {
        r->broken = true;
        return 0;
    }
    while (bytes--)
        v = v << 8 | *r->at++;
    return v;
}

/* 1.5.3: a length and so many bytes, without a 0. Returns their number. */
static size_t text(reader *r, char *to, size_t most) {
    size_t n = number(r, 2);
    if (r->broken || (size_t)(r->end - r->at) < n || n > most || memchr(r->at, 0, n)) {
        r->broken = true;
        *to = 0;
        return 0;
    }
    memcpy(to, r->at, n);
    to[n] = 0;
    r->at += n;
    return n;
}

/* 3.1 */
static void greeted(nh_part *p, broker_state *b, client *c, reader r) {
    char protocol[8], user[65] = "", password[65] = "";
    text(&r, protocol, 7);
    uint32_t level = number(&r, 1), flags = number(&r, 1);
    c->keepalive = (uint16_t)number(&r, 2);
    text(&r, c->id, 256);
    if (r.broken || strcmp(protocol, "MQTT") != 0 || flags & 1 || (!(flags & 4) && flags & 0x38) ||
        (flags & 0x18) == 0x18 || (flags & 0xc0) == 0x40) {
        breaks(p, b, c, "greets with a CONNECT that the standard does not allow");
        return;
    }
    c->has_will = flags & 4;
    if (c->has_will) {
        text(&r, c->will.topic, TOPIC);
        c->will.length = number(&r, 2);
        if (r.broken || c->will.length > TEXT || (size_t)(r.end - r.at) < c->will.length) {
            breaks(p, b, c, "sends a will that is broken or too long for this broker");
            return;
        }
        memcpy(c->will.text, r.at, c->will.length);
        r.at += c->will.length;
        c->will.stays = flags & 0x20;
    }
    if (flags & 0x80)
        text(&r, user, 64);
    if (flags & 0x40)
        text(&r, password, 64);
    if (r.broken || r.at != r.end) {
        breaks(p, b, c, "sends a CONNECT with too much or too little in it");
        return;
    }
    if (!(flags & 2))
        nh_fault(p, "client `%s` wants a session that is kept, which this broker does not have", c->id);
    uint8_t why = level != 4                                                         ? 1
                  : !strcmp(user, "espressif") && strcmp(password, "123456789") != 0 ? 4
                                                                                     : 0; /* 3.2.2.3 */
    uint8_t body[2] = {0, why};
    say(p, c, CONNACK << 4, body, 2);
    if (why) {
        c->ends = true;
        c->has_will = false;
        return;
    }
    /* 3.1.4: whoever had this name before is thrown out. */
    for (int i = 0; i < CLIENTS; i++) {
        client *other = &b->clients[i];
        if (other != c && other->known && !strcmp(other->id, c->id)) {
            nh_note(p, "client `%s` connects a second time, so the first one is thrown out", c->id);
            send_kind(p, i, NH_NET_CLOSE);
            leave(p, b, other, false);
        }
    }
    c->known = true;
}

/* 3.3 */
static void published(nh_part *p, broker_state *b, client *c, uint8_t flags, reader r) {
    message m;
    uint8_t quality = flags >> 1 & 3, id[2];
    text(&r, m.topic, TOPIC);
    if (quality)
        id[0] = (uint8_t)number(&r, 1), id[1] = (uint8_t)number(&r, 1);
    if (r.broken || !m.topic[0] || strpbrk(m.topic, "+#") || quality == 3 || (quality && !(id[0] | id[1]))) {
        breaks(p, b, c, "publishes to a topic that is none, or with a broken packet");
        return;
    }
    m.length = (size_t)(r.end - r.at);
    m.stays = flags & 1;
    if (quality == 2 || m.length > TEXT) {
        breaks(p, b, c, "publishes with quality 2 or more than 2048 bytes, which this broker does not take");
        return;
    }
    memcpy(m.text, r.at, m.length);
    if (quality)
        say(p, c, PUBACK << 4, id, 2);
    publish(p, b, &m, quality);
}

/* 3.8 */
static void subscribed(nh_part *p, broker_state *b, client *c, reader r) {
    uint8_t body[2 + TOPICS];
    size_t n = 0;
    int first = c->topics;
    body[n++] = (uint8_t)number(&r, 1), body[n++] = (uint8_t)number(&r, 1);
    if (!(body[0] | body[1]) || r.at == r.end)
        r.broken = true;
    while (!r.broken && r.at < r.end) {
        char filter[TOPIC + 1];
        text(&r, filter, TOPIC);
        uint8_t quality = (uint8_t)number(&r, 1);
        if (r.broken || !is_filter(filter) || quality > 2) {
            r.broken = true;
            break;
        }
        int k = 0;
        while (k < c->topics && strcmp(c->subscribed[k].filter, filter) != 0)
            k++;
        if (k == TOPICS || n == sizeof body) {
            breaks(p, b, c, "subscribes to more than this broker remembers");
            return;
        }
        strcpy(c->subscribed[k].filter, filter);
        body[n++] = c->subscribed[k].quality = quality > 1 ? 1 : quality;
        c->topics += k == c->topics;
        first = k < first ? k : first;
    }
    if (r.broken) {
        breaks(p, b, c, "subscribes with a broken packet or filter");
        return;
    }
    say(p, c, SUBACK << 4, body, n);
    for (int i = 0; i < KEPT; i++)
        for (int k = first; k < c->topics; k++)
            if (b->kept[i].topic[0] && matches(c->subscribed[k].filter, b->kept[i].topic)) {
                pass_on(p, c, &b->kept[i], 0, true);
                break;
            }
}

/* 3.10 */
static void unsubscribed(nh_part *p, broker_state *b, client *c, reader r) {
    uint8_t id[2] = {(uint8_t)number(&r, 1), (uint8_t)number(&r, 1)};
    while (!r.broken && r.at < r.end) {
        char filter[TOPIC + 1];
        text(&r, filter, TOPIC);
        for (int k = 0; !r.broken && k < c->topics; k++)
            if (!strcmp(c->subscribed[k].filter, filter))
                c->subscribed[k--] = c->subscribed[--c->topics];
    }
    if (r.broken)
        breaks(p, b, c, "unsubscribes with a broken packet");
    else
        say(p, c, UNSUBACK << 4, id, 2);
}

static void packet(nh_part *p, broker_state *b, client *c, uint8_t first, reader r) {
    int kind = first >> 4;
    uint8_t flags = first & 15;
    if (c->known == (kind == CONNECT)) {
        breaks(p, b, c, "does not begin with CONNECT, or says it twice (3.1)");
        return;
    }
    if (kind != PUBLISH && flags != (kind == SUBSCRIBE || kind == UNSUBSCRIBE ? 2 : 0)) {
        breaks(p, b, c, "sends flags that are reserved (2.2.2)");
        return;
    }
    switch (kind) {
    case CONNECT:
        greeted(p, b, c, r);
        break;
    case PUBLISH:
        published(p, b, c, flags, r);
        break;
    case PUBACK:
        break;
    case SUBSCRIBE:
        subscribed(p, b, c, r);
        break;
    case UNSUBSCRIBE:
        unsubscribed(p, b, c, r);
        break;
    case PINGREQ:
        say(p, c, PINGRESP << 4, NULL, 0);
        break;
    case DISCONNECT:
        leave(p, b, c, true);
        break;
    default:
        breaks(p, b, c, "sends a packet that only a broker sends, or one of quality 2");
    }
}

static void heard(nh_part *p, broker_state *b, client *c, const uint8_t *bytes, size_t n) {
    if (c->got + n > IN) {
        breaks(p, b, c, "sends a packet of more than 4096 bytes");
        return;
    }
    memcpy(c->in + c->got, bytes, n);
    c->got += n;
    while (c->open && !c->ends && c->got >= 2) {
        size_t length = 0, at = 1;
        for (int shift = 0;; shift += 7) {
            if (shift == 28) {
                breaks(p, b, c, "sends a length of more than four bytes (2.2.3)");
                return;
            }
            if (at == c->got)
                return;
            length |= (size_t)(c->in[at] & 127) << shift;
            if (!(c->in[at++] & 128))
                break;
        }
        if (at + length > c->got)
            return;
        uint8_t whole[IN];
        size_t all = at + length;
        memcpy(whole, c->in, all);
        c->got -= all;
        memmove(c->in, c->in + all, c->got);
        packet(p, b, c, whole[0], (reader){whole + at, whole + all, false});
    }
}

/* --------------------------------------------------------------- callbacks */

static void plan(nh_part *p, const broker_state *b) {
    nh_time t = NH_NEVER;
    for (int i = 0; i < CLIENTS; i++) {
        t = b->answers[i] < t ? b->answers[i] : t;
        t = b->clients[i].speaks < t ? b->clients[i].speaks : t;
        t = b->clients[i].expires < t ? b->clients[i].expires : t;
    }
    nh_wake_at(p, t);
}

/* 3.1.2.10: silent for one and a half times what it has promised */
static void still_there(nh_part *p, client *c) {
    c->expires = c->known && c->keepalive ? nh_now(p) + c->keepalive * NH_S * 3 / 2 : NH_NEVER;
}

static void power(nh_part *p, void *state, bool on) {
    broker_state *b = state;
    if (!on)
        return;
    for (int i = 0; i < CLIENTS; i++)
        b->answers[i] = b->clients[i].speaks = b->clients[i].expires = NH_NEVER;
    plan(p, b);
}

static void wake(nh_part *p, void *state) {
    broker_state *b = state;
    nh_time now = nh_now(p);
    for (int i = 0; i < CLIENTS; i++) {
        client *c = &b->clients[i];
        if (b->answers[i] <= now) {
            b->answers[i] = NH_NEVER;
            if (b->answer[i] == NH_NET_OPENED) {
                leave(p, b, c, false);
                c->open = true;
                c->on_its_way = false;
                c->id[0] = 0;
            }
            send_kind(p, i, b->answer[i]);
        }
        if (c->expires <= now) {
            nh_note(p, "client `%s` has been silent for too long", c->id);
            send_kind(p, i, NH_NET_CLOSE);
            leave(p, b, c, false);
        }
        if (c->speaks <= now)
            speak(p, b, i);
    }
    plan(p, b);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    broker_state *b = state;
    nh_packet m;
    if (!nh_net_read(&m, bytes, length) || !m.wired || m.network != nh_param(p, PARAM_NETWORK) || m.station >= CLIENTS)
        return;
    client *c = &b->clients[m.station];
    bool frozen = nh_stimulus(p, STIM_FROZEN) >= 0.5;
    if (m.kind == NH_NET_OPEN && m.address == 0xc0a80300u + (uint32_t)nh_param(p, PARAM_HOST) && !frozen) {
        bool takes = nh_stimulus(p, STIM_CONNECTED) >= 0.5 && m.port == nh_param(p, PARAM_PORT);
        b->answer[m.station] = takes ? NH_NET_OPENED : NH_NET_REFUSED;
        b->answers[m.station] = soon(p);
    } else if (c->open && m.kind == NH_NET_DATA && !frozen) {
        heard(p, b, c, m.data, m.length);
        still_there(p, c);
    } else if (c->open && m.kind == NH_NET_TAKEN) {
        c->on_its_way = false;
        speak(p, b, m.station);
    } else if (c->open && m.kind == NH_NET_CLOSE) {
        c->cut = frozen;
        if (!frozen)
            leave(p, b, c, false);
    }
    plan(p, b);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    broker_state *b = state;
    for (int i = 0; i < CLIENTS; i++) {
        client *c = &b->clients[i];
        if (index == STIM_CONNECTED && value < 0.5) {
            if (c->open)
                send_kind(p, i, NH_NET_CLOSE);
            c->known = false; /* it has died, so it tells no wills */
            leave(p, b, c, true);
            b->answers[i] = NH_NEVER;
        }
        if (index == STIM_FROZEN && value >= 0.5)
            c->expires = b->answers[i] = NH_NEVER;
        if (index == STIM_FROZEN && value < 0.5 && c->open) {
            still_there(p, c);
            speak(p, b, i);
            if (c->cut)
                leave(p, b, c, false);
        }
    }
    plan(p, b);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    broker_state *b = state;
    if (byte != '\n') {
        if (b->count == sizeof b->typed - 1)
            nh_fault(p, "a line of more than %d bytes", (int)sizeof b->typed - 1);
        else
            b->typed[b->count++] = (char)byte;
        return;
    }
    message m;
    char *line = b->typed, *gap = memchr(line, ' ', b->count);
    size_t topic = gap ? (size_t)(gap - line) : 0, n = b->count;
    b->count = 0;
    if (!topic || topic > TOPIC || n - topic - 1 > TEXT) {
        nh_fault(p, "a line for the broker is a topic, a space and the text");
        return;
    }
    memcpy(m.topic, line, topic);
    m.topic[topic] = 0;
    m.length = n - topic - 1;
    m.stays = false;
    memcpy(m.text, gap + 1, m.length);
    publish(p, b, &m, 1);
    plan(p, b);
}

const nh_model broker = {
    .name = "broker",
    .state_size = sizeof(broker_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .console = console,
    .radio = radio,
};
