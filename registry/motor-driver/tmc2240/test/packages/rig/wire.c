/* A serial port on one wire that writes and reads registers. `go` counts the messages: whenever it
 * changes, one goes out. The bits are made here from the picture of the datagrams, tables 4 to 6 of
 * the TMC2240's datasheet, and the CRC by its formula, not by the code of the model. */
#include "nh_model.h"

#define BIT (NH_S / 115200)

typedef struct master {
    int sent, bits, at; /* messages; bits of this one, 10 each byte */
    bool line[80];
    int heard; /* bits of the answer */
    nh_time next, listens;
    uint64_t low, high; /* of the answer's bits */
} master;

static void put(master *m, int *n, uint8_t byte, bool crc[8]) {
    m->line[(*n)++] = false;
    for (int i = 0; i < 8; i++) {
        bool in = byte >> i & 1, out = crc[7] ^ in;
        for (int k = 7; k > 0; k--)
            crc[k] = crc[k - 1] ^ (k <= 2 && out);
        crc[0] = out;
        m->line[(*n)++] = in;
    }
    m->line[(*n)++] = true;
}

static void compose(nh_part *p, master *m) {
    bool crc[8] = {0}, none[8] = {0};
    int n = 0, reg = (int)nh_stimulus(p, STIM_REG);
    bool writes = nh_stimulus(p, STIM_WRITES) > 0.5;
    uint32_t value = (uint32_t)nh_stimulus(p, STIM_VALUE);
    put(m, &n, 0x05, crc);
    put(m, &n, (uint8_t)nh_stimulus(p, STIM_ADDRESS), crc);
    put(m, &n, (uint8_t)(reg | (writes ? 0x80 : 0)), crc);
    for (int i = 3; writes && i >= 0; i--)
        put(m, &n, (uint8_t)(value >> 8 * i), crc);
    uint8_t sum = nh_stimulus(p, STIM_SPOILS) > 0.5 ? 0xff : 0;
    for (int i = 0; i < 8; i++)
        sum ^= (uint8_t)(crc[i] << i);
    put(m, &n, sum, none);
    m->bits = n;
    m->at = 0;
    m->heard = writes ? 80 : 0;
    m->low = m->high = 0;
}

/* The next byte of the message, if it is time for characters and there is one. */
static void send_byte(nh_part *p, master *m) {
    if (m->at >= m->bits)
        return;
    uint8_t byte = 0;
    for (int i = 0; i < 8; i++)
        byte |= (uint8_t)(m->line[m->at + 1 + i] << i);
    m->at += 10;
    nh_msg out = nh_character(byte, BIT);
    nh_send(p, PORT_BUS, &out);
}

static void show(nh_part *p, const master *m) {
    uint32_t value = 0;
    for (int i = 3; i < 7; i++) {
        uint64_t half = i < 4 ? m->low : m->high;
        value = value << 8 | (uint32_t)(half >> (10 * (i % 4) + 1) & 0xff);
    }
    nh_tune(p, ELEM_SHOWS_VOLTS, (value >> (int)nh_stimulus(p, STIM_SHIFT) & 0xff) / 10.0);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *message, bool good) {
    (void)port, (void)message, (void)good;
    send_byte(p, state);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *message) {
    master *m = state;
    uint64_t byte = (uint64_t)(nh_value(message) & 0xff) << 1;
    (void)port;
    if (m->at < m->bits || m->heard >= 80)
        return;
    if (m->heard < 40)
        m->low |= byte << m->heard;
    else
        m->high |= byte << (m->heard - 40);
    m->heard += 10;
    if (m->heard == 80)
        show(p, m);
}

static void wake(nh_part *p, void *state) {
    master *m = state;
    nh_time now = nh_now(p);
    if (m->at < m->bits) {
        nh_drive(p, PIN_WIRE, m->line[m->at++] ? NH_HIGH : NH_LOW);
        if (m->at == m->bits)
            m->listens = now + BIT;
        nh_wake_at(p, now + BIT);
        return;
    }
    if (m->listens && now >= m->listens) {
        nh_drive(p, PIN_WIRE, NH_Z);
        m->listens = 0;
        nh_wake_at(p, NH_NEVER);
        return;
    }
    if (m->heard < 80) {
        uint64_t bit = nh_level(p, PIN_WIRE);
        if (m->heard < 40)
            m->low |= bit << m->heard;
        else
            m->high |= bit << (m->heard - 40);
        if (++m->heard < 80) {
            nh_wake_at(p, now + BIT);
            return;
        }
        show(p, m);
    }
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    master *m = state;
    (void)pin;
    if (!high && m->bits && m->at == m->bits && !m->listens && m->heard == 0)
        nh_wake_at(p, nh_now(p) + BIT / 2);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    master *m = state;
    if (index != STIM_GO || (int)value == m->sent)
        return;
    m->sent = (int)value;
    compose(p, m);
    if (nh_stimulus(p, STIM_WHOLE) > 0.5) {
        send_byte(p, m);
        return;
    }
    nh_wake_at(p, nh_now(p) + BIT);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state, (void)on, (void)p;
}

const nh_model master_model = {
    .name = "master",
    .state_size = sizeof(master),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .heard = heard,
    .sent = sent,
};
