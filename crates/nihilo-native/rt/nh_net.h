/* nh_net.h - what goes through the air between a station and an access point in the simulation.
 *
 * Not the frames of 802.11 and not TCP: what a firmware behind a finished network stack notices of them.
 * A network exists or not, takes a password or not, hands out an address, vanishes; a connection
 * comes about, is refused, gets no answer, brings its bytes in order and ends. No byte is
 * lost as long as the connection lasts, for that is what TCP promises. A model can send what it likes by
 * nh_radio(); this is what those that shall understand each other have agreed on. */
#ifndef NH_NET_H
#define NH_NET_H

#include "nh_model.h"

#include <stddef.h>
#include <string.h>

typedef enum {
    /* From the access point to all, every NH_NET_BEACON. */
    NH_NET_HERE,
    /* A station wants in: `name` and `word`. An access point of another name says nothing. */
    NH_NET_JOIN,
    /* `address` is the station's now, `gateway` and `mask` go with it; or the password was wrong. */
    NH_NET_WELCOME,
    NH_NET_WRONG_WORD,
    /* Either of them ends it. An access point says so, too, to one that it does not know. */
    NH_NET_LEAVE,
    /* A station that has nothing to say shows that it is still there. Who is on the wire itself asks so for a
     * connection, and the other side answers with the same, or with CLOSE if it knows of none. */
    NH_NET_ALIVE,
    /* A connection to `port` at `address`, or at the host `name` if that is not empty. */
    NH_NET_OPEN,
    NH_NET_OPENED,
    NH_NET_REFUSED,
    NH_NET_NO_HOST, /* nobody knows the name; for an address that nobody has there is no answer */
    /* `length` bytes of `data`, and that there is room for the next ones. Who is on the wire itself says so for
     * every packet and waits for it; a station of an access point sends without. */
    NH_NET_DATA,
    NH_NET_TAKEN,
    NH_NET_CLOSE,
} nh_net_kind;

#define NH_NET_BEACON (102400 * NH_US) /* what access points are usually set to, 100 units of 1024 us */
#define NH_NET_ON_WIRE 0x8000
#define NH_NET_BYTES 1460 /* of data in a packet: what TCP has in one of Ethernet */

typedef struct nh_packet {
    uint8_t kind;
    /* Between the access point and a computer behind it, which hears nothing else. The access point passes
     * on what goes to and fro, from OPEN on, for the stations that it knows. */
    bool wired;
    /* Instead of their hardware addresses. From NH_NET_ON_WIRE on it is a connection of somebody who is on the wire
     * without an access point: every one has a number of its own. */
    uint16_t network, station;
    uint16_t port, length;
    /* 192.168.3.1 is 0xc0a80301. Who has called says its own in `gateway`, or 0, and what goes to one of several callers
     * has it in `address`. */
    uint32_t address, gateway, mask;
    char name[65], word[65];         /* end with a 0 */
    uint8_t data[NH_NET_BYTES];
} nh_packet;

static inline size_t nh_net_length(const nh_packet *m) {
    return offsetof(nh_packet, data) + m->length;
}
static inline void nh_net_send(nh_part *p, const nh_packet *m) {
    nh_radio(p, m, nh_net_length(m));
}

/* False if it is none of these. */
static inline bool nh_net_read(nh_packet *m, const uint8_t *bytes, size_t length) {
    if (length < offsetof(nh_packet, data) || length > sizeof *m)
        return false;
    memcpy(m, bytes, length);
    return nh_net_length(m) == length;
}

#endif
