#include "w5500_drv.h"

enum { GAR = 0x01, SUBR = 0x05, SHAR = 0x09, SIPR = 0x0f, PHYCFGR = 0x2e, VERSIONR = 0x39 };
enum { S_MR = 0x00, S_CR = 0x01, S_IR = 0x02, S_SR = 0x03, S_PORT = 0x04, S_DIPR = 0x0c, S_TX_FSR = 0x20 };
enum { S_TX_WR = 0x24, S_RX_RSR = 0x26, S_RX_RD = 0x28 };
enum { OPEN = 0x01, LISTEN = 0x02, CONNECT = 0x04, DISCON = 0x08, CLOSE = 0x10, SEND = 0x20, RECV = 0x40 };
enum { CLOSED = 0x00, INIT = 0x13, ESTABLISHED = 0x17, CLOSE_WAIT = 0x1c };
/* The blocks: 0 for all, and three for each socket. */
enum { OF_ALL = 0, REGISTERS = 1, OUT = 2, IN = 3, WRITE = 4 };
enum { BUFFER = 2048 };

static void move(w5500_chip *d, int block, uint16_t at, const uint8_t *out, uint8_t *in, size_t n) {
    uint8_t head[3] = {(uint8_t)(at >> 8), (uint8_t)at, (uint8_t)(block << 3 | (out ? WRITE : 0))};
    spi_hand_exchange_two(&d->wires, head, 3, out, in, n);
}
static uint8_t get(w5500_chip *d, int block, uint16_t at) {
    uint8_t v;
    move(d, block, at, NULL, &v, 1);
    return v;
}
static void put(w5500_chip *d, int block, uint16_t at, uint8_t v) {
    move(d, block, at, &v, NULL, 1);
}
static void put16(w5500_chip *d, int block, uint16_t at, uint16_t v) {
    uint8_t two[2] = {(uint8_t)(v >> 8), (uint8_t)v};
    move(d, block, at, two, NULL, 2);
}
/* These change while they are read, page 52: until it is twice the same. */
static uint16_t get16(w5500_chip *d, int block, uint16_t at) {
    uint16_t last, now = 0;
    int tries = 0;
    do {
        uint8_t two[2];
        last = now;
        move(d, block, at, NULL, two, 2);
        now = (uint16_t)(two[0] << 8 | two[1]);
    } while ((tries++ == 0 || now != last) && tries < 20);
    return now;
}
static void command(w5500_chip *d, int socket, uint8_t c) {
    put(d, 4 * socket + REGISTERS, S_CR, c);
    for (int i = 0; i < 100 && get(d, 4 * socket + REGISTERS, S_CR); i++) {
    }
}

int w5500_start(w5500_chip *d) {
    spi_hand_init(&d->wires);
    hal_pin_write(d->reset, false);
    hal_pin_mode(d->reset, HAL_OUT);
    hal_sleep_ms(1);
    hal_pin_write(d->reset, true);
    hal_sleep_ms(2);
    if (get(d, OF_ALL, VERSIONR) != 4)
        return HAL_ENACK;
    move(d, OF_ALL, GAR, d->gateway, NULL, 4);
    move(d, OF_ALL, SUBR, d->mask, NULL, 4);
    move(d, OF_ALL, SHAR, d->mac, NULL, 6);
    move(d, OF_ALL, SIPR, d->ip, NULL, 4);
    return HAL_OK;
}

bool w5500_link(w5500_chip *d) {
    return get(d, OF_ALL, PHYCFGR) & 1;
}

static bool holds(w5500_chip *d, uint16_t at, const uint8_t *want, size_t n) {
    uint8_t is[6];
    move(d, OF_ALL, at, NULL, is, n);
    while (n && is[n - 1] == want[n - 1])
        n--;
    return n == 0;
}

static int open(w5500_chip *d, int socket, uint16_t port) {
    int mine = 4 * socket + REGISTERS;
    if (socket < 0 || socket > 7)
        return HAL_ERANGE;
    /* A dip of its supply makes the chip forget who it is, and it would call without an address of its own. */
    if (!holds(d, SHAR, d->mac, 6) || !holds(d, SIPR, d->ip, 4)) {
        int e = w5500_start(d);
        if (e != HAL_OK)
            return e;
    }
    command(d, socket, CLOSE);
    put(d, mine, S_IR, 0xff);
    put(d, mine, S_MR, 1);
    put16(d, mine, S_PORT, port);
    command(d, socket, OPEN);
    return get(d, mine, S_SR) == INIT ? HAL_OK : HAL_EDATA;
}

int w5500_listen(w5500_chip *d, int socket, uint16_t port) {
    int e = open(d, socket, port);
    if (e == HAL_OK)
        command(d, socket, LISTEN);
    return e;
}

int w5500_connect(w5500_chip *d, int socket, const uint8_t ip[4], uint16_t port) {
    /* A port of its own that was not in use a moment ago, or the other side takes it for the old connection. */
    int e = open(d, socket, (uint16_t)(0xc000 | (hal_millis() << 3 & 0x3fff) | (socket & 7)));
    if (e != HAL_OK)
        return e;
    uint8_t whom[6] = {ip[0], ip[1], ip[2], ip[3], (uint8_t)(port >> 8), (uint8_t)port};
    move(d, 4 * socket + REGISTERS, S_DIPR, whom, NULL, 6);
    command(d, socket, CONNECT);
    return HAL_OK;
}

w5500_at w5500_state(w5500_chip *d, int socket) {
    switch (get(d, 4 * socket + REGISTERS, S_SR)) {
    case CLOSED:
        return W5500_CLOSED;
    case ESTABLISHED:
        return W5500_OPEN;
    case CLOSE_WAIT:
        return W5500_ENDED;
    default:
        return W5500_WAITING;
    }
}

int w5500_send(w5500_chip *d, int socket, const void *bytes, size_t n) {
    int mine = 4 * socket + REGISTERS;
    uint8_t is = get(d, mine, S_SR);
    if (is != ESTABLISHED && is != CLOSE_WAIT)
        return HAL_ENACK;
    /* Everything of the last SEND has arrived when the buffer is empty again. */
    if (!n || get16(d, mine, S_TX_FSR) != BUFFER)
        return 0;
    if (n > BUFFER)
        n = BUFFER;
    uint16_t at = get16(d, mine, S_TX_WR);
    move(d, 4 * socket + OUT, at, bytes, NULL, n);
    put16(d, mine, S_TX_WR, (uint16_t)(at + n));
    command(d, socket, SEND);
    return (int)n;
}

int w5500_receive(w5500_chip *d, int socket, void *bytes, size_t n) {
    int mine = 4 * socket + REGISTERS;
    uint16_t there = get16(d, mine, S_RX_RSR);
    if (n > there)
        n = there;
    if (!n)
        return 0;
    uint16_t at = get16(d, mine, S_RX_RD);
    move(d, 4 * socket + IN, at, NULL, bytes, n);
    put16(d, mine, S_RX_RD, (uint16_t)(at + n));
    command(d, socket, RECV);
    return (int)n;
}

void w5500_close(w5500_chip *d, int socket) {
    command(d, socket, DISCON);
}
