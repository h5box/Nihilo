/* The registers, the eight sockets and the PHY of a W5500, after WIZnet's datasheet 1.1.0. What goes over the
 * cable are the messages of nh_net.h, not frames. */
#define SPI_CS PIN_SCSN
#define SPI_SCK PIN_SCLK
/* Modes 0 and 3, "SPI Mode 0 & 3" in the datasheet: bits are taken at the rising edge, wherever the clock rests. */
#define SPI_CPOL nh_level(p, SPI_SCK)
#define SPI_CPHA (w->rests)
#include "model/spi/spi.h"
#include "nh_net.h"

enum { SOCKETS = 8, BUFFER = 16384 };
/* Common registers. */
enum { MR = 0x00, GAR = 0x01, SUBR = 0x05, SHAR = 0x09, SIPR = 0x0f, INTLEVEL = 0x13, IR = 0x15, IMR = 0x16 };
enum { SIR = 0x17, SIMR = 0x18, RTR = 0x19, RCR = 0x1b, PHYCFGR = 0x2e, VERSIONR = 0x39, COMMON = 0x3a };
/* Those of a socket. */
enum { S_MR = 0x00, S_CR = 0x01, S_IR = 0x02, S_SR = 0x03, S_PORT = 0x04, S_DIPR = 0x0c, S_DPORT = 0x10 };
enum { S_MSSR = 0x12, S_RXSIZE = 0x1e, S_TXSIZE = 0x1f, S_TX_FSR = 0x20, S_TX_RD = 0x22, S_TX_WR = 0x24 };
enum { S_RX_RSR = 0x26, S_RX_RD = 0x28, S_RX_WR = 0x2a, S_IMR = 0x2c, S_KEEP = 0x2f, OF_SOCKET = 0x30 };
enum { OPEN = 0x01, LISTEN = 0x02, CONNECT = 0x04, DISCON = 0x08, CLOSE = 0x10, SEND = 0x20, RECV = 0x40 };
enum { CLOSED = 0x00, INIT = 0x13, LISTENS = 0x14, SYNSENT = 0x15, ESTABLISHED = 0x17, FIN_WAIT = 0x18 };
enum { CLOSE_WAIT = 0x1c, LAST_ACK = 0x1d };
enum { CON = 1, DISCONNECTED = 2, RECEIVED = 4, TIMEOUT = 8, SENT = 16 };

#define RESET_LOW (500 * NH_US)
#define PLL_LOCK NH_MS
/* Until both ends have agreed on a speed. The datasheet says nothing: an estimate. */
#define NEGOTIATION (2 * NH_S)
/* As long as the switch is there it says so more often than this. */
#define SILENCE (3 * NH_NET_BEACON)
/* What a FIN needs to and fro. An estimate, for a network in one building. */
#define THERE_AND_BACK NH_MS

typedef struct socket {
    uint8_t reg[OF_SOCKET];
    uint16_t station;                   /* the name of the connection on the cable, also after its end */
    uint16_t tx_read, tx_write, tx_end; /* taken by the other side; written; to be sent */
    uint16_t rx_read, rx_write;         /* given back by RECV; arrived */
    uint16_t in_flight;
    uint16_t waiting, used; /* bytes in `packet` that have no room yet, from `used` on */
    bool taken, over;       /* came while the cable was out, or behind a packet that waits */
    bool ending;            /* DISCON was given */
    nh_time deadline;
    uint8_t packet[NH_NET_BYTES];
} socket;

typedef struct w5500_state {
    spi_wire wire;
    uint8_t common[COMMON];
    socket sockets[SOCKETS];
    uint8_t tx[BUFFER], rx[BUFFER];
    uint8_t mode;
    uint16_t address;
    uint8_t control;
    uint32_t bytes; /* of the frame that is going on */

    bool on, resets, link, interrupts;
    uint16_t network;
    nh_time low_since, ready, heard, link_at, quiet_until;
} w5500_state;

static uint16_t get16(const uint8_t *r) {
    return (uint16_t)(r[0] << 8 | r[1]);
}
static void put16(uint8_t *r, uint16_t v) {
    r[0] = (uint8_t)(v >> 8);
    r[1] = (uint8_t)v;
}
static uint32_t get32(const uint8_t *r) {
    return (uint32_t)get16(r) << 16 | get16(r + 2);
}

/* --- The two buffers of 16 KiB, which the sockets share. */

static uint32_t kib(uint8_t size) {
    return size == 1 || size == 2 || size == 4 || size == 8 || size == 16 ? size * 1024u : 0;
}
static uint8_t *cell(w5500_state *w, int n, bool tx, uint16_t at) {
    int which = tx ? S_TXSIZE : S_RXSIZE;
    uint32_t base = 0, size = kib(w->sockets[n].reg[which]);
    for (int i = 0; i < n; i++)
        base += kib(w->sockets[i].reg[which]);
    if (!size || base + size > BUFFER)
        return NULL;
    return (tx ? w->tx : w->rx) + base + (at & (size - 1));
}
static uint32_t room(const socket *s) {
    uint32_t size = kib(s->reg[S_RXSIZE]), full = (uint16_t)(s->rx_write - s->rx_read);
    return full < size ? size - full : 0;
}

/* --- Time and the interrupt. */

static nh_time retry(const w5500_state *w) {
    return get16(w->common + RTR) * (100 * NH_US);
}
/* Both formulas are on page 38. */
static nh_time arp_timeout(const w5500_state *w) {
    return retry(w) * (w->common[RCR] + 1u);
}
static nh_time tcp_timeout(const w5500_state *w) {
    uint32_t ticks = get16(w->common + RTR);
    nh_time sum = 0;
    for (int i = 0; i <= w->common[RCR]; i++) {
        sum += ticks;
        if (ticks * 2 <= 65535)
            ticks *= 2;
    }
    return sum * (100 * NH_US);
}

static uint8_t socket_interrupts(const w5500_state *w) {
    uint8_t v = 0;
    for (int i = 0; i < SOCKETS; i++)
        if (w->sockets[i].reg[S_IR] & w->sockets[i].reg[S_IMR])
            v |= (uint8_t)(1 << i);
    return v;
}

static bool works(nh_part *p, const w5500_state *w) {
    return w->on && !w->resets && nh_now(p) >= w->ready;
}

static bool powered_phy(const w5500_state *w) {
    uint8_t c = w->common[PHYCFGR];
    return c & 0x80 && (c >> 3 & 7) != 6;
}

static void draw(nh_part *p, const w5500_state *w) {
    /* Pages 59 and 60; there are no largest values. In reset nothing is said, so what it draws without a link. */
    double amps = !w->on ? 0 : !powered_phy(w) ? 13e-3 : !w->link ? 65e-3 : w->common[PHYCFGR] & 2 ? 132e-3 : 79e-3;
    nh_load(p, PIN_AVDD, amps);
}

static void settle(nh_part *p, w5500_state *w) {
    nh_time now = nh_now(p);
    bool wants = works(p, w) && ((w->common[IR] & w->common[IMR]) || (socket_interrupts(w) & w->common[SIMR]));
    if (w->interrupts && !wants) {
        uint16_t level = get16(w->common + INTLEVEL);
        w->quiet_until = level ? now + (level + 1u) * 4u * (NH_US / 150) : now;
    }
    if (!wants || now >= w->quiet_until)
        w->interrupts = wants;
    if (w->on)
        nh_drive(p, PIN_INTN, w->interrupts ? NH_LOW : NH_HIGH);
    nh_out lamp = w->link ? NH_LOW : NH_HIGH;
    nh_out speed = w->link && w->common[PHYCFGR] & 2 ? NH_LOW : NH_HIGH;
    nh_out duplex = w->link && w->common[PHYCFGR] & 4 ? NH_LOW : NH_HIGH;
    /* The other lamps go with the link; the one for traffic is dark: its blinking is left out. */
    nh_drive(p, PIN_LINKLED, w->on ? lamp : NH_Z);
    nh_drive(p, PIN_SPDLED, w->on ? speed : NH_Z);
    nh_drive(p, PIN_DUPLED, w->on ? duplex : NH_Z);
    nh_drive(p, PIN_ACTLED, w->on ? NH_HIGH : NH_Z);
    draw(p, w);

    nh_time t = NH_NEVER;
    if (w->on && !w->resets) {
        if (now < w->ready)
            t = w->ready;
        if (wants && !w->interrupts && w->quiet_until < t)
            t = w->quiet_until;
        if (w->link_at < t)
            t = w->link_at;
        if (w->heard != NH_NEVER && w->heard + SILENCE < t)
            t = w->heard + SILENCE;
        for (int i = 0; i < SOCKETS; i++)
            if (w->sockets[i].deadline < t)
                t = w->sockets[i].deadline;
    }
    nh_wake_at(p, t);
}

/* --- What goes over the cable. */

static void say(nh_part *p, const w5500_state *w, uint16_t station, uint8_t kind) {
    nh_packet m = {.kind = kind, .wired = true, .network = w->network, .station = station};
    if (w->link)
        nh_net_send(p, &m);
}

static void call(nh_part *p, const w5500_state *w, const socket *s) {
    nh_packet m = {.kind = NH_NET_OPEN,
                   .wired = true,
                   .network = w->network,
                   .station = s->station,
                   .port = get16(s->reg + S_DPORT),
                   .address = get32(s->reg + S_DIPR),
                   .gateway = get32(w->common + SIPR)};
    uint32_t mask = get32(w->common + SUBR), other = (m.address ^ m.gateway) & mask;
    /* Beyond its own network somebody has to pass it on. */
    if (w->link && (!other || get32(w->common + GAR)))
        nh_net_send(p, &m);
}

static void close_it(socket *s, uint8_t why) {
    s->reg[S_SR] = CLOSED;
    s->reg[S_IR] |= why;
    s->deadline = NH_NEVER;
    s->in_flight = s->waiting = 0;
    s->tx_end = s->tx_read;
    s->taken = s->over = s->ending = false;
}

static void finish(nh_part *p, w5500_state *w, socket *s) {
    s->ending = false;
    s->reg[S_SR] = s->reg[S_SR] == CLOSE_WAIT ? LAST_ACK : FIN_WAIT;
    say(p, w, s->station, NH_NET_CLOSE);
    s->deadline = nh_now(p) + (w->link ? THERE_AND_BACK : tcp_timeout(w));
}

static void transmit(nh_part *p, w5500_state *w, int n, bool again) {
    socket *s = &w->sockets[n];
    if (s->reg[S_SR] != ESTABLISHED && s->reg[S_SR] != CLOSE_WAIT)
        return;
    uint16_t left = (uint16_t)(s->tx_end - s->tx_read);
    if (!left && s->ending)
        finish(p, w, s);
    if (!left || (s->in_flight && !again))
        return;
    uint16_t most = get16(s->reg + S_MSSR);
    if (!most || most > NH_NET_BYTES)
        most = NH_NET_BYTES;
    nh_packet m = {.kind = NH_NET_DATA, .wired = true, .network = w->network, .station = s->station};
    m.length = s->in_flight ? s->in_flight : left < most ? left : most;
    for (int i = 0; i < m.length; i++) {
        const uint8_t *from = cell(w, n, true, (uint16_t)(s->tx_read + i));
        m.data[i] = from ? *from : 0;
    }
    if (!s->in_flight)
        s->deadline = nh_now(p) + tcp_timeout(w);
    s->in_flight = m.length;
    if (w->link)
        nh_net_send(p, &m);
}

static void taken(nh_part *p, w5500_state *w, int n) {
    socket *s = &w->sockets[n];
    s->taken = false;
    if (!s->in_flight)
        return;
    s->tx_read = (uint16_t)(s->tx_read + s->in_flight);
    s->in_flight = 0;
    s->deadline = NH_NEVER;
    if (s->tx_read == s->tx_end)
        s->reg[S_IR] |= SENT;
    transmit(p, w, n, false);
}

static void other_side_ends(nh_part *p, w5500_state *w, socket *s) {
    s->over = false;
    if (s->reg[S_SR] == ESTABLISHED) {
        s->reg[S_SR] = CLOSE_WAIT;
        s->reg[S_IR] |= DISCONNECTED;
        if (s->ending && s->tx_read == s->tx_end)
            finish(p, w, s);
    } else if (s->reg[S_SR] == SYNSENT) {
        close_it(s, 0);
    } else {
        /* After its FIN that can only be a reset; to our own one it is the answer. */
        close_it(s, s->reg[S_SR] == CLOSE_WAIT ? 0 : DISCONNECTED);
    }
}

static void take_in(nh_part *p, w5500_state *w, int n) {
    socket *s = &w->sockets[n];
    if (!w->link)
        return;
    uint32_t fits = room(s);
    bool some = false;
    while (s->waiting && fits) {
        uint8_t *to = cell(w, n, false, s->rx_write);
        if (!to)
            break;
        *to = s->packet[s->used++];
        s->rx_write++;
        s->waiting--;
        fits--;
        some = true;
    }
    if (some) {
        s->reg[S_IR] |= RECEIVED;
        if (!s->waiting)
            say(p, w, s->station, NH_NET_TAKEN);
    }
    if (!s->waiting && s->over)
        other_side_ends(p, w, s);
}

/* Both buffers are empty, as after OPEN and again when a connection begins. */
static void empty(socket *s) {
    close_it(s, 0);
    s->tx_read = s->tx_write = s->tx_end = s->rx_read = s->rx_write = 0;
    put16(s->reg + S_RX_RD, 0);
}
static void connected(socket *s) {
    empty(s);
    s->reg[S_SR] = ESTABLISHED;
    s->reg[S_IR] |= CON;
}

static void somebody_calls(nh_part *p, w5500_state *w, const nh_packet *m) {
    uint32_t mine = get32(w->common + SIPR);
    if (!mine || m->address != mine)
        return;
    for (int i = 0; i < SOCKETS; i++) {
        socket *s = &w->sockets[i];
        if (s->reg[S_SR] != LISTENS || get16(s->reg + S_PORT) != m->port)
            continue;
        s->station = m->station;
        for (int k = 0; k < 4; k++)
            s->reg[S_DIPR + k] = (uint8_t)(m->gateway >> (24 - 8 * k));
        /* Its port, which nh_net.h does not have: one of those that nobody has asked for. */
        put16(s->reg + S_DPORT, (uint16_t)(0xc000 | (m->station & 0x3fff)));
        connected(s);
        say(p, w, m->station, NH_NET_OPENED);
        return;
    }
    say(p, w, m->station, NH_NET_REFUSED);
}

static void set_link(nh_part *p, w5500_state *w, bool link) {
    w->link = link;
    w->link_at = NH_NEVER;
    w->common[PHYCFGR] &= 0xf8;
    if (!link)
        return;
    uint8_t how = w->common[PHYCFGR] >> 3 & 7;
    w->common[PHYCFGR] |= (uint8_t)(1 | (how >= 2 ? 2 : 0) | (how == 1 || how == 3 || how == 7 ? 4 : 0));
    /* What was lost on the way is sent again. */
    for (int i = 0; i < SOCKETS; i++) {
        socket *s = &w->sockets[i];
        if (s->reg[S_SR] == SYNSENT)
            call(p, w, s);
        if (s->reg[S_SR] == FIN_WAIT || s->reg[S_SR] == LAST_ACK) {
            say(p, w, s->station, NH_NET_CLOSE);
            s->deadline = nh_now(p) + THERE_AND_BACK;
        }
        if (s->taken)
            taken(p, w, i);
        else if (s->in_flight)
            transmit(p, w, i, true);
        take_in(p, w, i);
    }
}

static void on_cable(nh_part *p, w5500_state *w, const nh_packet *m) {
    nh_time now = nh_now(p);
    if (m->kind == NH_NET_HERE) {
        if (w->heard == NH_NEVER) {
            w->network = m->network;
            if (powered_phy(w))
                w->link_at = now + NEGOTIATION;
        }
        if (m->network == w->network)
            w->heard = now;
        return;
    }
    /* While the cable is out, what others send waits: they would send it again. */
    if (m->network != w->network)
        return;
    if (m->kind == NH_NET_LEAVE) {
        w->heard = NH_NEVER;
        set_link(p, w, false);
        return;
    }
    if (m->kind == NH_NET_OPEN) {
        if (w->link)
            somebody_calls(p, w, m);
        return;
    }
    socket *s = NULL;
    int n = 0;
    for (int i = 0; i < SOCKETS; i++)
        if (w->sockets[i].station == m->station && (!s || w->sockets[i].reg[S_SR] != CLOSED)) {
            s = &w->sockets[i];
            n = i;
        }
    if (!s || !m->station)
        return;
    uint8_t is = s->reg[S_SR];
    if (is == CLOSED || is == INIT || is == LISTENS) {
        /* A connection that it knows no more. */
        if (m->kind == NH_NET_DATA || m->kind == NH_NET_ALIVE)
            say(p, w, m->station, NH_NET_CLOSE);
        return;
    }
    if (m->kind == NH_NET_ALIVE) { /* it answers by itself, whatever firmware does */
        if (w->link && is != SYNSENT)
            say(p, w, m->station, NH_NET_ALIVE);
    } else if (m->kind == NH_NET_OPENED && is == SYNSENT && w->link) {
        connected(s);
    } else if (m->kind == NH_NET_REFUSED && is == SYNSENT && w->link) {
        close_it(s, 0);
    } else if (m->kind == NH_NET_TAKEN) {
        s->taken = true;
        if (w->link)
            taken(p, w, n);
    } else if (m->kind == NH_NET_CLOSE) {
        s->over = true;
        take_in(p, w, n);
    } else if (m->kind == NH_NET_DATA && is != SYNSENT) {
        if (s->waiting) {
            nh_fault(p, "socket %d: a packet came before the last one was taken; this model holds only one back", n);
            return;
        }
        memcpy(s->packet, m->data, m->length);
        s->used = 0;
        s->waiting = m->length;
        take_in(p, w, n);
    }
}

/* --- Registers. */

static void phy_pins(nh_part *p, w5500_state *w) {
    if (w->common[PHYCFGR] & 0x40)
        return;
    uint8_t how = (uint8_t)(nh_level(p, PIN_PMODE2) << 2 | nh_level(p, PIN_PMODE1) << 1 | nh_level(p, PIN_PMODE0));
    if (how == 5 || how == 6)
        nh_fault(p, "PMODE is %d, which is not used", how);
    w->common[PHYCFGR] = (uint8_t)((w->common[PHYCFGR] & 0xc7) | how << 3);
}

static void defaults(nh_part *p, w5500_state *w) {
    memset(w->common, 0, sizeof w->common);
    memset(w->sockets, 0, sizeof w->sockets);
    put16(w->common + RTR, 2000);
    w->common[RCR] = 8;
    w->common[0x1c] = 0x28;
    w->common[0x26] = w->common[0x27] = 0xff;
    w->common[PHYCFGR] = 0xb8;
    w->common[VERSIONR] = 4;
    for (int i = 0; i < SOCKETS; i++) {
        socket *s = &w->sockets[i];
        memset(s->reg + 0x06, 0xff, 6);
        s->reg[0x16] = 0x80;
        s->reg[S_RXSIZE] = s->reg[S_TXSIZE] = 2;
        s->reg[S_IMR] = 0xff;
        s->reg[0x2d] = 0x40;
        s->deadline = NH_NEVER;
    }
    w->link = w->interrupts = false;
    w->link_at = NH_NEVER;
    w->quiet_until = 0;
    phy_pins(p, w);
}

static void command(nh_part *p, w5500_state *w, int n, uint8_t c) {
    socket *s = &w->sockets[n];
    uint8_t is = s->reg[S_SR], kind = s->reg[S_MR] & 15;
    bool lives = is == ESTABLISHED || is == CLOSE_WAIT;
    if (c == OPEN) {
        if (kind == 0)
            return;
        if (kind != 1) {
            nh_fault(p, "socket %d opens as kind %d; this model knows TCP only, which is 1", n, kind);
            return;
        }
        if (!cell(w, n, true, 0) || !cell(w, n, false, 0)) {
            nh_fault(p, "socket %d has no buffer: they are 1, 2, 4, 8 or 16 KiB, and 16 for all together", n);
            return;
        }
        empty(s);
        s->reg[S_SR] = INIT;
    } else if (c == CLOSE) {
        close_it(s, 0);
    } else if (c == LISTEN && is == INIT) {
        s->reg[S_SR] = LISTENS;
    } else if (c == CONNECT && is == INIT) {
        if (!get32(w->common + SIPR) || (!get32(w->common + SHAR) && !get16(w->common + SHAR + 4))) {
            nh_fault(p, "connects without an address of its own: SIPR and SHAR are not both set");
            return;
        }
        s->station = (uint16_t)(NH_NET_ON_WIRE | w->common[SIPR + 3] << 3 | n);
        s->reg[S_SR] = SYNSENT;
        s->deadline = nh_now(p) + arp_timeout(w);
        call(p, w, s);
    } else if (c == DISCON && lives) {
        if (s->tx_read == s->tx_end)
            finish(p, w, s);
        else
            s->ending = true;
    } else if (c == DISCON && (is == INIT || is == LISTENS || is == SYNSENT)) {
        close_it(s, 0);
    } else if (c == SEND && lives) {
        if ((uint16_t)(s->tx_write - s->tx_read) > kib(s->reg[S_TXSIZE]))
            nh_fault(p, "socket %d: more bytes written than its buffer has room for", n);
        s->tx_end = s->tx_write;
        transmit(p, w, n, false);
    } else if (c == RECV && lives) {
        s->rx_read = get16(s->reg + S_RX_RD);
        if ((uint16_t)(s->rx_write - s->rx_read) > kib(s->reg[S_RXSIZE])) {
            nh_fault(p, "socket %d: Sn_RX_RD is beyond what has arrived", n);
            s->rx_read = s->rx_write;
        }
        take_in(p, w, n);
    } else if (c == 0x21 || c == 0x22 || (c & (c - 1))) {
        nh_fault(p, "socket %d: command 0x%02x, which this model does not know", n, c);
    } else {
        /* The datasheet does not say what happens then. A program that does so has lost count of its sockets. */
        nh_note(p, "socket %d: command 0x%02x in state 0x%02x does nothing", n, c, is);
    }
}

static uint8_t read_socket(const socket *s, int at) {
    uint8_t two[2];
    switch (at & ~1) {
    case S_TX_FSR:
        put16(two, (uint16_t)(kib(s->reg[S_TXSIZE]) - (uint16_t)(s->tx_write - s->tx_read)));
        break;
    case S_TX_RD:
        put16(two, (uint16_t)(s->tx_read + s->in_flight));
        break;
    case S_TX_WR:
        put16(two, s->tx_write);
        break;
    case S_RX_RSR:
        put16(two, (uint16_t)(s->rx_write - s->rx_read));
        break;
    case S_RX_WR:
        put16(two, s->rx_write);
        break;
    default:
        return at < OF_SOCKET && at != S_CR ? s->reg[at] : 0;
    }
    return two[at & 1];
}

static void write_socket(nh_part *p, w5500_state *w, int n, int at, uint8_t v) {
    socket *s = &w->sockets[n];
    if (at >= OF_SOCKET || at == S_SR || (at >= S_TX_FSR && at < S_TX_WR) || at == S_RX_RSR || at == S_RX_RSR + 1 ||
        at == S_RX_WR || at == S_RX_WR + 1)
        return;
    if (at == S_CR) {
        if (v)
            command(p, w, n, v);
    } else if (at == S_IR) {
        s->reg[S_IR] &= (uint8_t)~v;
    } else if (at == S_TX_WR) {
        s->tx_write = (uint16_t)(v << 8 | (s->tx_write & 0xff));
    } else if (at == S_TX_WR + 1) {
        s->tx_write = (uint16_t)((s->tx_write & 0xff00) | v);
    } else {
        if (at == S_KEEP && v)
            nh_note(p, "socket %d: this model sends no keep-alive packets", n);
        s->reg[at] = v;
    }
}

static void write_common(nh_part *p, w5500_state *w, int at, uint8_t v) {
    if (at >= COMMON || at == VERSIONR || (at >= 0x28 && at < PHYCFGR))
        return;
    if (at == MR && v & 0x80) {
        nh_time heard = w->heard;
        defaults(p, w);
        w->heard = heard;
        if (heard != NH_NEVER)
            w->link_at = nh_now(p) + NEGOTIATION;
    } else if (at == MR && v & 0x2a) {
        nh_fault(p, "MR 0x%02x: wake on LAN, PPPoE and forced ARP are not in this model", v);
    } else if (at == IR) {
        w->common[IR] &= (uint8_t)~v;
    } else if (at == PHYCFGR) {
        bool was = powered_phy(w), runs = w->common[PHYCFGR] & 0x80;
        /* What is chosen counts from the next reset of the PHY on. */
        uint8_t link = w->common[PHYCFGR] & 7;
        w->common[PHYCFGR] = (uint8_t)((v & 0xf8) | link);
        phy_pins(p, w);
        if (!powered_phy(w)) {
            set_link(p, w, false);
        } else if ((!was || !runs) && w->heard != NH_NEVER) {
            w->link_at = nh_now(p) + NEGOTIATION;
        }
    } else {
        w->common[at] = v;
    }
}

/* Sockets have three blocks of four: registers, what goes out, what has come. */
static uint8_t read_at(w5500_state *w, int block, uint16_t at) {
    if (block == 0)
        return at == SIR ? socket_interrupts(w) : at < COMMON ? w->common[at] : 0;
    if (block % 4 == 1)
        return read_socket(&w->sockets[block / 4], at);
    if (block % 4 == 0)
        return 0;
    const uint8_t *c = cell(w, block / 4, block % 4 == 2, at);
    return c ? *c : 0;
}

static void write_at(nh_part *p, w5500_state *w, int block, uint16_t at, uint8_t v) {
    if (block == 0) {
        write_common(p, w, at, v);
    } else if (block % 4 == 1) {
        write_socket(p, w, block / 4, at, v);
    } else if (block % 4 == 0) {
        nh_fault(p, "writes to block %d, which is reserved", block);
    } else {
        uint8_t *c = cell(w, block / 4, block % 4 == 2, at);
        if (c)
            *c = v;
    }
}

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    w5500_state *w = state;
    if (!works(p, w))
        return SPI_SILENT;
    if (bits == 0) {
        w->bytes = 0;
        return 0;
    }
    uint32_t n = w->bytes++;
    if (n < 2) {
        w->address = (uint16_t)(w->address << 8 | in);
        return 0;
    }
    if (n == 2) {
        w->control = (uint8_t)in;
    } else {
        if (w->control & 4)
            write_at(p, w, w->control >> 3, w->address, (uint8_t)in);
        w->address++;
        /* With a fixed length a new frame begins without CS. */
        static const uint8_t lengths[] = {0, 1, 2, 4};
        uint8_t fixed = lengths[w->control & 3];
        if (fixed && w->bytes == 3u + fixed) {
            w->bytes = 0;
            settle(p, w);
            return 0;
        }
        settle(p, w);
    }
    return w->control & 4 ? 0 : read_at(w, w->control >> 3, w->address);
}

static void spi_over(nh_part *p, void *state, bool whole) {
    w5500_state *w = state;
    if (!whole && works(p, w))
        nh_note(p, "SCSn went high within a byte");
}

/* --- Everything else. */

static void begin(nh_part *p, w5500_state *w) {
    defaults(p, w);
    w->resets = false;
    w->ready = nh_now(p) + PLL_LOCK;
    if (w->heard != NH_NEVER)
        w->link_at = w->ready + NEGOTIATION;
}

static void power(nh_part *p, void *state, bool on) {
    w5500_state *w = state;
    w->on = on;
    w->heard = NH_NEVER;
    if (on) {
        begin(p, w);
        w->low_since = nh_now(p);
        w->resets = !nh_level(p, PIN_RSTN);
    } else {
        w->link = false;
    }
    settle(p, w);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    w5500_state *w = state;
    if (!w->on)
        return;
    if (pin == PIN_RSTN && !high && !w->resets) {
        w->low_since = nh_now(p);
        w->resets = true;
        defaults(p, w);
        settle(p, w);
    } else if (pin == PIN_RSTN && high && w->resets) {
        nh_time low = nh_now(p) - w->low_since;
        if (low < RESET_LOW)
            nh_fault(p, "RSTn was low for %.3g us, and a reset needs 500 us", (double)low / (double)NH_US);
        begin(p, w);
        settle(p, w);
    } else {
        spi_edge(p, w, &w->wire, pin, high);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    w5500_state *w = state;
    return spi_asked(p, w, &w->wire, port, in, bits);
}

static void wake(nh_part *p, void *state) {
    w5500_state *w = state;
    nh_time now = nh_now(p);
    if (w->heard != NH_NEVER && w->heard + SILENCE <= now) {
        w->heard = NH_NEVER;
        set_link(p, w, false);
    }
    if (w->link_at <= now)
        set_link(p, w, true);
    for (int i = 0; i < SOCKETS; i++) {
        socket *s = &w->sockets[i];
        if (s->deadline > now)
            continue;
        bool ended = (s->reg[S_SR] == FIN_WAIT || s->reg[S_SR] == LAST_ACK) && w->link;
        close_it(s, ended ? DISCONNECTED : TIMEOUT);
    }
    settle(p, w);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    w5500_state *w = state;
    nh_packet m;
    if (!w->on || w->resets || !nh_net_read(&m, bytes, length) || !m.wired)
        return;
    on_cable(p, w, &m);
    settle(p, w);
}

const nh_model w5500 = {
    .name = "w5500",
    .state_size = sizeof(w5500_state),
    .power = power,
    .edge = edge,
    .spi = spi,
    .wake = wake,
    .radio = radio,
};
