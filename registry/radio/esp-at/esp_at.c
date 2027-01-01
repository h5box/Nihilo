/* A module that runs Espressif's ESP-AT firmware, as whoever is at its serial port gets to know it.
 *
 * What it says and when follows the ESP-AT user guide (https://docs.espressif.com/projects/esp-at): the commands
 * below as a station with one TCP connection, which it opens or waits for, or one to a broker of MQTT. The guide has no
 * times and does not show empty lines; those of the times that are not in the package are estimates here and marked.
 * Every other command ends in a fault, for the firmware may well know it. */
#include "nh_net.h"

#include <assert.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

enum {
    LINE = 256,     /* bytes of a command that this keeps; the longest it knows needs 200 */
    OUT = 16384,    /* room for what waits for the serial line */
    WINDOW = 5760,  /* guide, AT+CIPRECVTYPE: "socket receive window" */
    REPORT = 2920,  /* same place: most bytes behind one +IPD */
    SENDING = 8192, /* guide, AT+CIPSEND */
    ARGS = 10,
    CALLS_FROM = 49152,  /* the port of a caller, whom nobody here asks: the first of those that anybody may take */
    MQTT_TOPICS = 10,    /* guide, AT+MQTTSUB */
    MQTT_LONGEST = 1024, /* bytes of a message; the firmware has more */
};

#define BOOT (600 * NH_MS)      /* estimate: from EN to `ready` */
#define STRAPS (1 * NH_MS)      /* estimate: when IO9 is read, after its pull-up has had time */
#define SEARCH (5 * NH_S)       /* estimate: nobody of this name has answered by then */
#define DHCP (300 * NH_MS)      /* estimate: from the handshake to the address */
#define CONNECTING (18 * NH_S)  /* estimate: gives up if nobody answers at an address */
#define MISSING (6 * NH_S)      /* without a beacon; the default of esp_wifi_set_inactive_time() in ESP-IDF */
#define QUIET (10 * NH_S)       /* estimate: after so long without a packet a station shows that it is there */
#define LISTENS (3 * NH_MS)     /* estimate: awake around a beacon */
#define AIR_BIT (1 * NH_US)     /* 802.11b at 1 Mbit/s, as at the edge of its range */
#define AIR_START (300 * NH_US) /* estimate: preamble, header and acknowledgement at that rate */

/* Datasheet of the module, tables 6-4 and 6-6, at 160 MHz. */
#define AMPS_SENDS 0.350
#define AMPS_LISTENS 0.084
#define AMPS_RUNS 0.028
#define AMPS_IDLE 0.021

typedef enum { DOWN, SEEKS, SHAKEN, JOINED } wifi_phase;
typedef enum { FREE, JOINING, OPENING, COLLECTING, MQTT_CONNECTING, MQTT_WAITING } job;

/* See mqtt.c. */
typedef struct mqtt_client {
    enum { NO_CLIENT, KNOWS_USER, HAS_CONNECTED } phase;
    enum { CUT, REACHES, GREETS, TALKS } line;
    char id[257], user[65], password[65];
    char will_topic[129], will[129], host[65];
    uint16_t port, keepalive; /* s */
    uint8_t will_quality;
    bool will_stays, reconnect;
    struct {
        char topic[129];
        uint8_t quality;
    } subscribed[MQTT_TOPICS];
    int topics;
    /* The command under way. */
    char topic[129];
    uint8_t quality, awaits; /* the kind of packet that ends it */
    bool stays, raw;
    nh_time patience;
    uint16_t number; /* of the last packet that wants an answer */
    bool unanswered; /* a PINGREQ */
    nh_time pings, retries, gives_up, clean;
} mqtt_client;

typedef struct modem {
    /* What the flash keeps. */
    struct {
        uint8_t station; /* AT+CWMODE */
        uint8_t no_autoconn;
        char name[33], word[65];
    } saved;

    bool runs, ready, restarts, echo, stores;
    uint8_t mode;
    char name[33], word[65];
    nh_time looks, boots;

    uint32_t bit_ps, next_bit_ps; /* the second one from the time on that all has been said */
    uint16_t first, waiting, under_way;
    char out[OUT];

    char line[LINE];
    uint16_t length;
    job doing;
    nh_time gives_up; /* the job */
    uint16_t wanted, collected;
    uint8_t data[SENDING];

    wifi_phase wifi;
    bool told; /* somebody waits for the end of joining */
    bool was_in;
    uint16_t network, again_after; /* s */
    nh_time joins, hears, retries, shows;
    uint32_t address, gateway, mask;

    bool open, ended, passive, reported, owes; /* ended: by the other side, unread bytes are left */
    char remote[65];
    uint16_t port, local_port;
    /* AT+CIPMUX=1, AT+CIPSERVER. The only connection has the number 0 then. */
    bool several, only_one, called; /* called: the other side has opened it */
    uint16_t serves;                /* at this port, 0: nobody may call */
    uint32_t caller;
    uint16_t got;
    uint8_t window[WINDOW];

    mqtt_client mqtt;
    nh_time sends_until, listens_until;
} modem;

/* ---------------------------------------------------------------- serial line */

static void push(nh_part *p, modem *m) {
    while (m->waiting && nh_can_send(p, PORT_AT)) {
        nh_msg c = nh_character((uint8_t)m->out[m->first], m->bit_ps);
        m->first = (m->first + 1) % OUT;
        m->waiting--;
        m->under_way++;
        nh_send(p, PORT_AT, &c);
    }
}

static void put(nh_part *p, modem *m, const void *bytes, size_t count) {
    if (count > (size_t)(OUT - m->waiting)) {
        nh_fault(p, "more than %d bytes wait for the serial line", OUT);
        return;
    }
    for (size_t i = 0; i < count; i++)
        m->out[(m->first + m->waiting++) % OUT] = ((const char *)bytes)[i];
    push(p, m);
}

static __attribute__((format(printf, 3, 4))) void say(nh_part *p, modem *m, const char *format, ...) {
    char text[400];
    va_list list;
    va_start(list, format);
    int n = vsnprintf(text, sizeof text, format, list);
    va_end(list);
    put(p, m, text, (size_t)n);
}

static void good(nh_part *p, modem *m) {
    say(p, m, "\r\nOK\r\n");
}

static void bad(nh_part *p, modem *m) {
    say(p, m, "\r\nERROR\r\n");
}

static void listens(nh_part *p, const modem *m) {
    nh_msg as = nh_character(0, m->bit_ps);
    nh_listen(p, PORT_AT, m->ready ? &as : NULL);
}

/* ---------------------------------------------------------------------- radio */

static void load(nh_part *p, const modem *m) {
    nh_time now = nh_now(p);
    double amps = !m->runs ? 1e-6 : m->ready ? AMPS_IDLE : AMPS_RUNS;
    if (m->runs && (m->wifi == SEEKS || m->wifi == SHAKEN || m->listens_until > now))
        amps = AMPS_LISTENS;
    if (m->runs && m->sends_until > now)
        amps = AMPS_SENDS;
    nh_load(p, PIN_3V3, amps);
}

static uint16_t station(nh_part *p) {
    return (uint16_t)nh_param(p, PARAM_STATION);
}

/* How long the transmitter is on for these bytes is what the supply notices. */
static void transmit(nh_part *p, modem *m, nh_packet *packet) {
    packet->station = station(p);
    packet->network = m->network;
    if (m->called && packet->kind >= NH_NET_OPENED && !packet->address)
        packet->address = m->caller;
    nh_net_send(p, packet);
    m->shows = nh_now(p) + QUIET;
    nh_time from = m->sends_until > nh_now(p) ? m->sends_until : nh_now(p);
    m->sends_until = from + AIR_START + (nh_time)(packet->length + 64) * 8 * AIR_BIT;
}

static void tell(nh_part *p, modem *m, uint8_t kind) {
    nh_packet packet = {.kind = kind};
    transmit(p, m, &packet);
}

static void seek(nh_part *p, modem *m) {
    m->wifi = SEEKS;
    m->retries = NH_NEVER;
    m->joins = nh_now(p) + SEARCH;
    nh_packet packet = {.kind = NH_NET_JOIN};
    memcpy(packet.name, m->name, sizeof m->name);
    memcpy(packet.word, m->word, sizeof m->word);
    transmit(p, m, &packet);
}

/* Guide, "AT Messages": the number of the connection stands in front if there may be several. */
static void say_of_link(nh_part *p, modem *m, const char *what) {
    say(p, m, m->several ? "0,%s\r\n" : "%s\r\n", what);
}

static void connection_over(nh_part *p, modem *m) {
    if (!m->open)
        return;
    m->open = false;
    /* Guide, AT+CIPRECVTYPE: CLOSED does not come before the last byte has been read. */
    m->ended = m->passive && m->got;
    if (!m->ended) {
        m->got = 0;
        say_of_link(p, m, "CLOSED");
    }
}

static void mqtt_over(nh_part *p, modem *m, int refusal);

/* A job that needed the network ends with it. */
static void network_gone(nh_part *p, modem *m, bool wants_back) {
    bool was = m->wifi == JOINED;
    m->wifi = DOWN;
    m->hears = m->joins = NH_NEVER;
    if (was)
        say(p, m, "WIFI DISCONNECT\r\n");
    connection_over(p, m);
    mqtt_over(p, m, 0);
    if (m->doing == OPENING || (m->doing == COLLECTING && !m->mqtt.raw)) {
        m->doing = FREE;
        bad(p, m);
    }
    m->retries = wants_back && m->again_after ? nh_now(p) + m->again_after * NH_S : NH_NEVER;
}

static void joining_failed(nh_part *p, modem *m, int why) {
    m->wifi = DOWN;
    m->joins = NH_NEVER;
    if (m->doing == JOINING) {
        m->doing = FREE;
        say(p, m, "+CWJAP:%d\r\n", why);
        bad(p, m);
    } else if (m->again_after) {
        m->retries = nh_now(p) + m->again_after * NH_S;
    }
}

static void joined(nh_part *p, modem *m) {
    m->wifi = JOINED;
    m->joins = NH_NEVER;
    m->hears = nh_now(p) + MISSING;
    say(p, m, "WIFI GOT IP\r\n");
    if (m->doing == JOINING) {
        m->doing = FREE;
        good(p, m);
    }
}

/* ------------------------------------------------------------- received bytes */

/* The other side may go on as soon as another packet fits. */
static void make_room(nh_part *p, modem *m) {
    if (m->owes && (m->open || m->mqtt.line != CUT) && WINDOW - m->got >= NH_NET_BYTES) {
        m->owes = false;
        tell(p, m, NH_NET_TAKEN);
    }
}

static void take(modem *m, uint16_t count) {
    m->got -= count;
    memmove(m->window, m->window + count, m->got);
}

/* In the active mode bytes go out as they come, but not into the middle of an answer. */
static void hand_over(nh_part *p, modem *m) {
    if (m->mqtt.line != CUT) {
        make_room(p, m); /* these bytes are the client's */
        return;
    }
    if (m->passive) {
        if (m->got && !m->reported) {
            m->reported = true;
            say(p, m, m->several ? "\r\n+IPD,0,%d\r\n" : "\r\n+IPD,%d\r\n", m->got);
        }
        return;
    }
    while (m->got && m->waiting < REPORT) {
        uint16_t count = m->got < REPORT ? m->got : REPORT;
        say(p, m, m->several ? "\r\n+IPD,0,%d:" : "\r\n+IPD,%d:", count);
        put(p, m, m->window, count);
        take(m, count);
    }
    make_room(p, m);
}

/* ------------------------------------------------------------------- commands */

/* What stands between the commas; a pair of quotation marks is gone, and `\` has freed what is behind it. */
typedef struct args {
    int count;
    bool broken;
    char *text[ARGS];
    bool quoted[ARGS];
} args;

static args split(char *s) {
    args a = {0};
    char *to = s;
    while (a.count < ARGS) {
        int n = a.count++;
        a.text[n] = to;
        a.quoted[n] = *s == '"';
        s += a.quoted[n];
        while (*s && (a.quoted[n] ? *s != '"' : *s != ',')) {
            if (*s == '\\' && s[1])
                s++;
            *to++ = *s++;
        }
        a.broken |= a.quoted[n] && *s != '"';
        s += a.quoted[n] && *s == '"';
        bool more = *s == ',';
        a.broken |= *s && !more;
        *to++ = 0;
        if (!more || a.broken)
            return a;
        s++;
    }
    a.broken = true;
    return a;
}

/* A number within bounds, or `otherwise` where nothing stands; -1 for everything else. */
static long long whole(const args *a, int i, long long low, long long high, long long otherwise) {
    if (i >= a->count || (!a->quoted[i] && !a->text[i][0]))
        return otherwise;
    char *end;
    long long v = strtoll(a->text[i], &end, 10);
    return a->quoted[i] || *end || v < low || v > high ? -1 : v;
}

/* With AT+CIPMUX=1 the number of a connection stands first and is taken away here; `all` stands for each of them.
 * False: there is no such connection. */
static bool is_link(const modem *m, args *a, long long all) {
    if (!m->several)
        return true;
    long long link = whole(a, 0, 0, 5, -1);
    if (link != 0 && (link != all || link < 0))
        return false;
    a->count--;
    for (int i = 0; i < a->count; i++) {
        a->text[i] = a->text[i + 1];
        a->quoted[i] = a->quoted[i + 1];
    }
    return true;
}

static bool is_text(const args *a, int i, size_t most) {
    return i < a->count && a->quoted[i] && strlen(a->text[i]) <= most;
}

/* 0: no address. */
static uint32_t address(const char *text) {
    unsigned a, b, c, d;
    char rest;
    if (sscanf(text, "%3u.%3u.%3u.%3u%c", &a, &b, &c, &d, &rest) != 4 || a > 255 || b > 255 || c > 255 || d > 255)
        return 0;
    return a << 24 | b << 16 | c << 8 | d;
}

static void show_address(nh_part *p, modem *m, const char *what, uint32_t a) {
    if (m->wifi != JOINED)
        a = 0;
    say(p, m, "+CIPSTA:%s:\"%u.%u.%u.%u\"\r\n", what, a >> 24, a >> 16 & 255, a >> 8 & 255, a & 255);
}

static bool restart(nh_part *p, modem *m, args *a) {
    if (a->count) {
        long long mode = whole(a, 0, 0, 1, -1);
        if (mode < 0)
            return false;
        if (mode == 1)
            nh_fault(p, "AT+RST=1: the module waits for new firmware, which this does not model");
    }
    good(p, m);
    m->restarts = true; /* once all has been said, see sent() */
    m->ready = false;
    listens(p, m);
    return true;
}

static bool mode(nh_part *p, modem *m, args *a) {
    long long wanted = whole(a, 0, 0, 3, -1);
    if (wanted < 0 || whole(a, 1, 0, 1, 1) < 0)
        return false;
    if (wanted > 1) {
        nh_fault(p, "AT+CWMODE=%lld: this model is a station only, no access point", wanted);
        return false;
    }
    bool leaves = m->mode && !wanted;
    m->mode = (uint8_t)wanted;
    if (m->stores)
        m->saved.station = m->mode;
    if (leaves) {
        if (m->wifi == JOINED)
            tell(p, m, NH_NET_LEAVE);
        network_gone(p, m, false);
    }
    good(p, m);
    return true;
}

static bool join(nh_part *p, modem *m, args *a) {
    if (!m->mode)
        return false;
    if (a->count) {
        long long again = whole(a, 4, 0, 7200, 1);
        if (!is_text(a, 0, 32) || !a->text[0][0] || (a->count > 1 && !is_text(a, 1, 64)) || again < 0)
            return false;
        strcpy(m->name, a->text[0]);
        strcpy(m->word, a->count > 1 ? a->text[1] : "");
        m->again_after = (uint16_t)again;
        if (m->stores) {
            strcpy(m->saved.name, m->name);
            strcpy(m->saved.word, m->word);
        }
    } else if (!m->name[0]) {
        return false;
    }
    if (m->wifi == JOINED) {
        tell(p, m, NH_NET_LEAVE);
        network_gone(p, m, false);
    }
    m->doing = JOINING;
    seek(p, m);
    return true;
}

static bool open_connection(nh_part *p, modem *m, args *a) {
    if (m->several) {
        nh_fault(p, "AT+CIPSTART with AT+CIPMUX=1: this model opens a connection only while it is the only one");
        return false;
    }
    long long port = whole(a, 2, 1, 65535, -1), patience = whole(a, 5, 0, 60000, 0);
    if (!is_text(a, 0, 6) || !is_text(a, 1, 64) || port < 0 || patience < 0)
        return false;
    if (strcmp(a->text[0], "TCP") != 0) {
        nh_fault(p, "AT+CIPSTART of type %s: this model knows TCP only", a->text[0]);
        return false;
    }
    if (m->wifi != JOINED || m->open || m->ended)
        return false;
    if (m->mqtt.line != CUT) {
        nh_fault(p, "AT+CIPSTART while the client of MQTT is connected: this model has one connection for both");
        return false;
    }
    strcpy(m->remote, a->text[1]);
    m->port = (uint16_t)port;
    nh_packet packet = {.kind = NH_NET_OPEN, .port = m->port, .address = address(m->remote)};
    if (!packet.address)
        strcpy(packet.name, m->remote);
    m->doing = OPENING;
    m->gives_up = nh_now(p) + (patience ? patience * NH_MS : CONNECTING);
    transmit(p, m, &packet);
    return true;
}

static bool send_bytes(nh_part *p, modem *m, args *a) {
    if (!a->count) {
        nh_fault(p, "AT+CIPSEND without a length: this model has no passthrough mode");
        return false;
    }
    if (!is_link(m, a, -1))
        return false;
    long long count = whole(a, 0, 1, SENDING, -1);
    if (count < 0 || !m->open)
        return false;
    m->doing = COLLECTING;
    m->wanted = (uint16_t)count;
    m->collected = 0;
    good(p, m);
    say(p, m, "\r\n>");
    return true;
}

static bool close_connection(nh_part *p, modem *m, args *a) {
    if (!is_link(m, a, 5) || a->count || (!m->open && !m->ended))
        return false;
    if (m->open)
        tell(p, m, NH_NET_CLOSE);
    m->open = m->ended = m->reported = m->owes = false;
    m->got = 0;
    say_of_link(p, m, "CLOSED");
    good(p, m);
    return true;
}

/* 0 for nobody: a server that is there stays, and so does its connection unless `all` go. */
static bool serve(nh_part *p, modem *m, args *a) {
    long long on = whole(a, 0, 0, 1, -1);
    if (on < 0 || !m->several || a->count > (on ? 5 : 2))
        return false;
    if (!on) {
        long long all = whole(a, 1, 0, 1, 0);
        if (all < 0 || !m->serves)
            return false;
        m->serves = 0;
        if (all && m->open)
            tell(p, m, NH_NET_CLOSE);
        if (all && (m->open || m->ended)) {
            m->open = m->ended = m->reported = m->owes = false;
            m->got = 0;
            say_of_link(p, m, "CLOSED");
        }
        good(p, m);
        return true;
    }
    long long port = whole(a, 1, 1, 65535, 333);
    if (port < 0 || m->serves || (a->count > 2 && !is_text(a, 2, 6)))
        return false;
    if (a->count > 3 || (a->count > 2 && strcmp(a->text[2], "TCP") != 0)) {
        nh_fault(p, "AT+CIPSERVER with more than a port and \"TCP\": this model knows no other");
        return false;
    }
    if (m->mqtt.line != CUT) {
        nh_fault(p, "AT+CIPSERVER while the client of MQTT is connected: this model has one connection for both");
        return false;
    }
    m->serves = (uint16_t)port;
    good(p, m);
    return true;
}

/* So far only for one: the guide does not say what a second one gets, and here nobody listens for it. */
static bool most_callers(nh_part *p, modem *m, args *a) {
    long long most = whole(a, 0, 1, 5, -1);
    if (most < 0 || a->count != 1)
        return false;
    if (most != 1) {
        nh_fault(p, "AT+CIPSERVERMAXCONN=%lld: this model has one connection", most);
        return false;
    }
    m->only_one = true;
    good(p, m);
    return true;
}

static bool several(nh_part *p, modem *m, args *a) {
    long long on = whole(a, 0, 0, 1, -1);
    if (on < 0 || a->count != 1 || m->open || m->ended || (!on && m->serves))
        return false;
    m->several = on;
    good(p, m);
    return true;
}

/* Somebody has called at `address`; the caller tells its own as `gateway`. */
static void somebody_calls(nh_part *p, modem *m, const nh_packet *n) {
    nh_packet answer = {.kind = NH_NET_REFUSED, .address = n->gateway};
    if (n->port != m->serves || !m->serves || n->address != m->address || m->open || m->ended) {
        transmit(p, m, &answer);
        return;
    }
    if (!m->only_one)
        nh_note_once(p, "called without AT+CIPSERVERMAXCONN=1: the firmware would let in five, this model lets in one");
    m->open = m->called = true;
    m->ended = m->reported = m->owes = false;
    m->got = 0;
    m->caller = n->gateway;
    snprintf(m->remote, sizeof m->remote, "%u.%u.%u.%u", m->caller >> 24, m->caller >> 16 & 255, m->caller >> 8 & 255,
             m->caller & 255);
    m->port = CALLS_FROM;
    m->local_port = n->port;
    answer.kind = NH_NET_OPENED;
    transmit(p, m, &answer);
    say_of_link(p, m, "CONNECT");
}

static bool read_bytes(nh_part *p, modem *m, args *a) {
    if (!is_link(m, a, -1))
        return false;
    long long most = whole(a, 0, 1, 0x7fffffff, -1);
    if (most < 0 || !m->passive || !m->got)
        return false;
    uint16_t count = most < m->got ? (uint16_t)most : m->got;
    say(p, m, "+CIPRECVDATA:%d,", count);
    put(p, m, m->window, count);
    take(m, count);
    good(p, m);
    m->reported = false;
    make_room(p, m);
    if (m->ended && !m->got) {
        m->ended = false;
        say_of_link(p, m, "CLOSED");
    }
    return true;
}

static bool receive_type(nh_part *p, modem *m, args *a) {
    if (!is_link(m, a, 5))
        return false;
    long long type = whole(a, 0, 0, 1, -1);
    if (type < 0 || whole(a, 1, 0, 1, 0) < 0)
        return false;
    m->passive = type;
    good(p, m);
    hand_over(p, m);
    return true;
}

static bool uart(nh_part *p, modem *m, args *a) {
    long long baud = whole(a, 0, 80, 5000000, -1);
    if (baud < 0 || a->count != 5)
        return false;
    if (whole(a, 1, 8, 8, -1) < 0 || whole(a, 2, 1, 1, -1) < 0 || whole(a, 3, 0, 0, -1) < 0 ||
        whole(a, 4, 0, 0, -1) < 0) {
        nh_fault(p, "AT+UART_CUR: this model knows 8 data bits, 1 stop bit, no parity and no flow control only");
        return false;
    }
    good(p, m);
    m->next_bit_ps = (uint32_t)(1e12 / (double)baud + 0.5);
    return true;
}

static void version(nh_part *p, modem *m) {
    say(p, m,
        "AT version:4.1.1.0(simulated - ESP32C3)\r\nSDK version:simulated\r\ncompile time:none\r\n"
        "Bin version:v4.1.1.0(MINI-1)\r\n");
    good(p, m);
}

#include "mqtt.c"

/* 0, 1 or a list of settings that hold on until the next start. False: ERROR. */
static bool setting(nh_part *p, modem *m, args *a, uint8_t *what, long long most) {
    long long v = whole(a, 0, 0, most, -1);
    if (v < 0 || a->count != 1)
        return false;
    *what = (uint8_t)v;
    good(p, m);
    return true;
}

static void state_of_wifi(nh_part *p, modem *m) {
    int s = m->wifi == JOINED ? 2 : m->wifi == SHAKEN ? 1 : m->wifi == SEEKS || m->retries != NH_NEVER ? 3 : 0;
    s = !s && m->was_in ? 4 : s;
    say(p, m, "+CWSTATE:%d,\"%s\"\r\n", s, m->name);
    good(p, m);
}

static bool query(nh_part *p, modem *m, const char *name) {
    if (!strcmp(name, "CWSTATE")) {
        state_of_wifi(p, m);
        return true;
    }
    if (!strcmp(name, "CWJAP")) {
        /* The address and the strength are those of no real access point. */
        if (m->wifi == JOINED)
            say(p, m, "+CWJAP:\"%s\",\"02:00:00:00:00:%02x\",6,-50,0,%d,3,0,1\r\n", m->name, m->network,
                m->again_after);
    } else if (!strcmp(name, "CIPSTA")) {
        show_address(p, m, "ip", m->address);
        show_address(p, m, "gateway", m->gateway);
        show_address(p, m, "netmask", m->mask);
    } else if (!strcmp(name, "CIPSTATE")) {
        if (m->open)
            say(p, m, "+CIPSTATE:0,\"TCP\",\"%s\",%d,%d,%d\r\n", m->remote, m->port, m->local_port, m->called);
    } else if (!strcmp(name, "CIPRECVLEN")) {
        say(p, m, "+CIPRECVLEN:%d,,,,\r\n", m->got);
    } else if (!strcmp(name, "CWMODE")) {
        say(p, m, "+CWMODE:%d\r\n", m->mode);
    } else if (!strcmp(name, "CIPMUX")) {
        say(p, m, "+CIPMUX:%d\r\n", m->several);
    } else if (!strcmp(name, "CIPSERVER")) {
        say(p, m, m->serves ? "+CIPSERVER:1,%d,\"TCP\",0,0\r\n" : "+CIPSERVER:0\r\n", m->serves);
    } else if (!strcmp(name, "CIPRECVTYPE")) {
        say(p, m, "+CIPRECVTYPE:0,%d\r\n", m->passive);
    } else if (!strcmp(name, "SYSSTORE")) {
        say(p, m, "+SYSSTORE:%d\r\n", m->stores);
    } else if (!strcmp(name, "CWAUTOCONN")) {
        say(p, m, "+CWAUTOCONN:%d\r\n", !m->saved.no_autoconn);
    } else if (!strcmp(name, "UART_CUR")) {
        say(p, m, "+UART_CUR:%.0f,8,1,0,0\r\n", 1e12 / m->bit_ps);
    } else {
        return false;
    }
    good(p, m);
    return true;
}

static bool unknown(nh_part *p, const char *command) {
    nh_fault(p, "%s: this model does not know the command, the firmware itself may", command);
    return false;
}

/* False: ERROR. */
static bool obey(nh_part *p, modem *m, char *line) {
    char copy[LINE];
    strcpy(copy, line);
    if (!strcmp(line, "AT")) {
        good(p, m);
        return true;
    }
    if (!strcmp(line, "ATE0") || !strcmp(line, "ATE1")) {
        m->echo = line[3] == '1';
        good(p, m);
        return true;
    }
    if (strncmp(line, "AT+", 3) != 0)
        return false;
    char *name = line + 3, *rest = name + strcspn(name, "=?");
    char kind = *rest;
    *rest++ = 0;
    if (kind == '?')
        return *rest ? false : query(p, m, name) || unknown(p, copy);
    args a = kind ? split(rest) : (args){0};
    if (a.broken)
        return false;
    bool sets = kind == '=', does = !kind;
    if (!strcmp(name, "RST"))
        return restart(p, m, &a);
    if (!strcmp(name, "CWMODE") && sets)
        return mode(p, m, &a);
    if (!strcmp(name, "CWJAP"))
        return join(p, m, &a);
    if (!strcmp(name, "CIPSTART") && sets)
        return open_connection(p, m, &a);
    if (!strcmp(name, "CIPSEND"))
        return send_bytes(p, m, &a);
    if (!strcmp(name, "CIPCLOSE") && does != m->several)
        return close_connection(p, m, &a);
    if (!strcmp(name, "CIPSERVER") && sets)
        return serve(p, m, &a);
    if (!strcmp(name, "CIPSERVERMAXCONN") && sets)
        return most_callers(p, m, &a);
    if (!strcmp(name, "CIPRECVDATA") && sets)
        return read_bytes(p, m, &a);
    if (!strcmp(name, "CIPRECVTYPE") && sets)
        return receive_type(p, m, &a);
    if (!strcmp(name, "UART_CUR") && sets)
        return uart(p, m, &a);
    if (!strcmp(name, "SYSSTORE") && sets) {
        uint8_t v;
        bool fine = setting(p, m, &a, &v, 1);
        m->stores = fine ? v : m->stores;
        return fine;
    }
    if (!strcmp(name, "CWAUTOCONN") && sets) {
        uint8_t v;
        bool fine = setting(p, m, &a, &v, 1);
        m->saved.no_autoconn = fine ? !v : m->saved.no_autoconn;
        return fine;
    }
    if (!strcmp(name, "CIPMUX") && sets)
        return several(p, m, &a);
    if (!strcmp(name, "GMR") && does) {
        version(p, m);
        return true;
    }
    if (!strcmp(name, "CWQAP") && does) {
        if (m->wifi == JOINED)
            tell(p, m, NH_NET_LEAVE);
        good(p, m);
        network_gone(p, m, false);
        return true;
    }
    bool fine;
    if (sets && mqtt_command(p, m, name, &a, &fine))
        return fine;
    return unknown(p, copy);
}

static void line_came(nh_part *p, modem *m) {
    m->line[m->length] = 0;
    bool too_long = m->length == LINE - 1;
    m->length = 0;
    if (!m->line[0])
        return;
    if (m->doing != FREE)
        say(p, m, "busy p...\r\n");
    else if (too_long || !obey(p, m, m->line))
        bad(p, m);
}

/* Guide, AT+CIPSEND: SEND OK says that the stack has the bytes, not that the other side has them. */
static void data_complete(nh_part *p, modem *m) {
    if (m->mqtt.raw) {
        mqtt_collected(p, m);
        return;
    }
    m->doing = FREE;
    say(p, m, "\r\nRecv %d bytes\r\n", m->collected);
    for (uint16_t from = 0; from < m->collected; from += NH_NET_BYTES) {
        nh_packet packet = {.kind = NH_NET_DATA};
        packet.length = m->collected - from < NH_NET_BYTES ? m->collected - from : NH_NET_BYTES;
        memcpy(packet.data, m->data + from, packet.length);
        transmit(p, m, &packet);
    }
    say(p, m, "\r\nSEND OK\r\n");
}

static void byte_came(nh_part *p, modem *m, char c) {
    if (m->doing == COLLECTING) {
        m->data[m->collected++] = (uint8_t)c;
        if (m->collected == m->wanted)
            data_complete(p, m);
        return;
    }
    if (m->echo && m->doing == FREE)
        put(p, m, &c, 1);
    if (c == '\n' && m->length && m->line[m->length - 1] == '\r') {
        m->length--;
        line_came(p, m);
    } else if (m->length < LINE - 1) {
        m->line[m->length++] = c;
    }
}

/* ------------------------------------------------------------------ callbacks */

static void plan(nh_part *p, modem *m) {
    nh_time now = nh_now(p), t = mqtt_next(m);
    const nh_time all[] = {m->looks,
                           m->boots,
                           m->joins,
                           m->hears,
                           m->retries,
                           m->wifi == JOINED ? m->shows : NH_NEVER,
                           m->doing == OPENING ? m->gives_up : NH_NEVER,
                           m->sends_until > now ? m->sends_until : NH_NEVER,
                           m->listens_until > now ? m->listens_until : NH_NEVER};
    if (m->runs)
        for (size_t i = 0; i < sizeof all / sizeof *all; i++)
            t = all[i] < t ? all[i] : t;
    nh_wake_at(p, t);
    load(p, m);
}

/* EN has risen or fallen, or the firmware starts itself anew. */
static void reset(nh_part *p, modem *m, bool runs) {
    uint16_t under_way = m->under_way;
    memset((char *)m + sizeof m->saved, 0, sizeof *m - sizeof m->saved);
    m->under_way = under_way;
    m->looks = m->boots = m->joins = m->hears = m->retries = m->shows = NH_NEVER;
    m->mqtt.pings = m->mqtt.retries = m->mqtt.gives_up = NH_NEVER;
    m->runs = runs;
    m->bit_ps = 8680556; /* 115200 baud */
    listens(p, m);
    nh_drive(p, PIN_IO7, NH_Z);
    if (!runs)
        return;
    m->echo = m->stores = true;
    m->mode = m->saved.station;
    m->again_after = 1;
    memcpy(m->name, m->saved.name, sizeof m->name);
    memcpy(m->word, m->saved.word, sizeof m->word);
    m->looks = nh_now(p) + STRAPS;
}

static void look_at_straps(nh_part *p, modem *m) {
    m->looks = NH_NEVER;
    if (nh_level(p, PIN_IO9))
        m->boots = nh_now(p) + BOOT - STRAPS;
    else
        nh_note(p, "IO9 is low at the start: waits for new firmware and does not run the one it has");
}

static void power(nh_part *p, void *state, bool on) {
    modem *m = state;
    if (!on)
        return;
    if (station(p) < 1 || station(p) > 15)
        nh_fault(p, "station %g: the stations of a network are 1 to 15", nh_param(p, PARAM_STATION));
    nh_pull(p, PIN_IO9, NH_HIGH); /* datasheet, table 4-1 */
    nh_tune(p, ELEM_HELD_AMPS, 0);
    reset(p, m, nh_level(p, PIN_EN));
    plan(p, m);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    modem *m = state;
    if (pin != PIN_EN || high == m->runs)
        return;
    if (m->wifi == JOINED && !high)
        nh_note(p, "switched off by EN while it is in the network");
    reset(p, m, high);
    plan(p, m);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *c, bool fine) {
    (void)port, (void)c, (void)fine;
    modem *m = state;
    m->under_way--;
    push(p, m);
    if (!m->under_way && !m->waiting && m->next_bit_ps) {
        m->bit_ps = m->next_bit_ps;
        m->next_bit_ps = 0;
        listens(p, m);
    }
    if (m->ready)
        hand_over(p, m);
    else if (m->restarts && !m->under_way && !m->waiting)
        reset(p, m, true);
    plan(p, m);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *c) {
    (void)port;
    modem *m = state;
    if (!m->ready)
        return;
    byte_came(p, m, c->flags & NH_BAD ? '?' : (char)c->data[0]);
    plan(p, m);
}

static void starts(nh_part *p, modem *m) {
    m->boots = NH_NEVER;
    m->ready = true;
    nh_drive(p, PIN_IO7, NH_HIGH);
    listens(p, m);
    say(p, m, "\r\nready\r\n");
    if (m->mode && m->name[0] && !m->saved.no_autoconn)
        seek(p, m);
}

static void wake(nh_part *p, void *state) {
    modem *m = state;
    nh_time now = nh_now(p);
    if (m->looks <= now)
        look_at_straps(p, m);
    if (m->boots <= now)
        starts(p, m);
    if (m->joins <= now) {
        if (m->wifi == SHAKEN)
            joined(p, m);
        else
            joining_failed(p, m, 3);
    }
    if (m->hears <= now)
        network_gone(p, m, true);
    if (m->wifi == JOINED && m->shows <= now)
        tell(p, m, NH_NET_ALIVE);
    if (m->retries <= now)
        seek(p, m);
    if (m->doing == OPENING && m->gives_up <= now) {
        m->doing = FREE;
        bad(p, m);
    }
    mqtt_wake(p, m);
    plan(p, m);
}

static void opening_over(nh_part *p, modem *m, bool opened) {
    if (m->mqtt.line == REACHES) {
        if (opened)
            mqtt_opened(p, m);
        else
            mqtt_over(p, m, 0);
        return;
    }
    if (m->doing != OPENING)
        return;
    m->doing = FREE;
    if (!opened) {
        bad(p, m);
        return;
    }
    m->open = true;
    m->ended = m->reported = m->owes = m->called = false;
    m->got = 0;
    m->local_port = m->local_port ? m->local_port + 1 : 49152; /* first of those that nobody has given out */
    say(p, m, "CONNECT\r\n");
    good(p, m);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    modem *m = state;
    nh_packet n;
    if (!m->ready || !nh_net_read(&n, bytes, length))
        return;
    if (n.kind == NH_NET_HERE) {
        if (m->wifi == JOINED && n.network == m->network) {
            m->hears = nh_now(p) + MISSING;
            m->listens_until = nh_now(p) + LISTENS;
            plan(p, m);
        }
        return;
    }
    if (n.wired || n.station != station(p) || (m->wifi != SEEKS && n.network != m->network))
        return;
    if (m->wifi == SEEKS && n.kind == NH_NET_WELCOME) {
        m->wifi = SHAKEN;
        m->was_in = true;
        m->network = n.network;
        m->address = n.address;
        m->gateway = n.gateway;
        m->mask = n.mask;
        m->joins = nh_now(p) + DHCP;
        say(p, m, "WIFI CONNECTED\r\n");
    } else if (m->wifi == SEEKS && n.kind == NH_NET_WRONG_WORD) {
        joining_failed(p, m, 2);
    } else if (m->wifi != JOINED) {
        return;
    } else if (n.kind == NH_NET_LEAVE) {
        network_gone(p, m, true);
    } else if (n.kind == NH_NET_OPEN) {
        somebody_calls(p, m, &n);
    } else if (m->called && n.gateway && n.gateway != m->caller) {
        return; /* from one who has been refused */
    } else if (n.kind == NH_NET_OPENED) {
        opening_over(p, m, true);
    } else if (n.kind == NH_NET_REFUSED || n.kind == NH_NET_NO_HOST) {
        opening_over(p, m, false);
    } else if (n.kind == NH_NET_DATA && (m->open || m->mqtt.line != CUT) && n.length <= WINDOW - m->got) {
        memcpy(m->window + m->got, n.data, n.length);
        m->got += n.length;
        m->owes = true;
        if (m->mqtt.line != CUT)
            mqtt_read(p, m);
        make_room(p, m);
        if (m->open)
            hand_over(p, m);
    } else if (n.kind == NH_NET_CLOSE) {
        connection_over(p, m);
        mqtt_over(p, m, 0);
    }
    plan(p, m);
}

const nh_model esp_at = {
    .name = "esp-at",
    .state_size = sizeof(modem),
    .keeps = sizeof(((modem *)0)->saved),
    .power = power,
    .wake = wake,
    .edge = edge,
    .heard = heard,
    .sent = sent,
    .radio = radio,
};
