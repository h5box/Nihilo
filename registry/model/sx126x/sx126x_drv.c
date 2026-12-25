#include "sx126x_drv.h"

enum {
    CLEAR_IRQ = 0x02,
    DIO_IRQ = 0x08,
    WRITE_REGISTER = 0x0d,
    WRITE_BUFFER = 0x0e,
    GET_IRQ = 0x12,
    RX_BUFFER = 0x13,
    PACKET_STATUS = 0x14,
    READ_REGISTER = 0x1d,
    READ_BUFFER = 0x1e,
    STANDBY = 0x80,
    SET_RX = 0x82,
    SET_TX = 0x83,
    SLEEP = 0x84,
    FREQUENCY = 0x86,
    PACKET_TYPE = 0x8a,
    MODULATION = 0x8b,
    PACKET = 0x8c,
    TX_PARAMS = 0x8e,
    PA_CONFIG = 0x95,
    REGULATOR = 0x96,
    CALIBRATE_IMAGE = 0x98,
    DIO2_SWITCHES = 0x9d,
};
enum { RX_DONE = 2, HEADER_ERROR = 0x20, CRC_ERROR = 0x40 };
enum { PREAMBLE = 8 };

/* The longest it is ever busy is 3.5 ms, as it starts and calibrates. */
static int ready(const sx126x *s) {
    uint32_t from = hal_millis();
    while (hal_pin_read(s->busy))
        if (hal_millis() - from > 10)
            return HAL_ETIMEOUT;
    return HAL_OK;
}
/* CS low wakes it up if it sleeps, and does nothing else. */
static int awake(const sx126x *s) {
    if (!hal_pin_read(s->busy))
        return HAL_OK;
    hal_pin_write(s->wires.cs, false);
    hal_delay_us(5);
    hal_pin_write(s->wires.cs, true);
    return ready(s);
}

/* Opcode and parameters; what comes back lies over them. */
static int exchange(const sx126x *s, uint8_t *b, size_t n) {
    int e = ready(s);
    if (e != HAL_OK)
        return e;
    spi_hand_exchange(&s->wires, b, b, n);
    /* BUSY goes high up to 0.6 us after CS has, and that is over when spi_hand_exchange() is. */
    return HAL_OK;
}
#define COMMAND(s, ...) exchange(s, (uint8_t[]){__VA_ARGS__}, sizeof(uint8_t[]){__VA_ARGS__})

/* One transfer with bytes that lie elsewhere. */
static int with_data(const sx126x *s, uint8_t *head, size_t n, const uint8_t *out, uint8_t *in, size_t m) {
    int e = ready(s);
    if (e != HAL_OK)
        return e;
    spi_hand_exchange_two(&s->wires, head, n, out, in, m);
    return HAL_OK;
}

static uint32_t symbol_us(const sx126x *s) {
    /* 2^SF / 62.5 kHz is 16 us * 2^SF. */
    return (16u << s->set.spreading) >> (s->set.bandwidth - SX126X_62K5);
}
/* Page 87 leaves it to the user; Semtech's own rule is 16 ms. */
static bool slow(const sx126x *s) {
    return symbol_us(s) > 16000;
}
uint32_t sx126x_airtime_us(const sx126x *s, uint8_t size) {
    int sf = s->set.spreading, bits = 8 * size + 16 - 4 * sf + 8 + 20, each = 4 * (slow(s) ? sf - 2 : sf);
    int blocks = (bits + each - 1) / each;
    uint32_t quarters = 4 * (PREAMBLE + 8 + (uint32_t)(blocks > 0 ? blocks : 0) * (s->set.coding + 4u)) + 17;
    return quarters * (symbol_us(s) / 4);
}

static int packet(const sx126x *s, uint8_t size) {
    return COMMAND(s, PACKET, 0, PREAMBLE, 0, size, 1, 0);
}
static int irq(const sx126x *s, uint16_t *flags) {
    uint8_t b[4] = {GET_IRQ};
    int e = exchange(s, b, sizeof b);
    *flags = (uint16_t)(b[2] << 8 | b[3]);
    return e;
}

int sx126x_init(sx126x *s) {
    const sx126x_settings *q = &s->set;
    if (q->hertz < 863000000u || q->hertz > 928000000u || q->spreading < 7 || q->spreading > 12 ||
        q->bandwidth < SX126X_62K5 || q->bandwidth > SX126X_500K || q->coding < 1 || q->coding > 4 || q->dbm < -9 ||
        q->dbm > 22)
        return HAL_ERANGE;
    spi_hand_init(&s->wires);
    hal_pin_mode(s->busy, HAL_IN_PULLUP);
    hal_pin_mode(s->dio1, HAL_IN_PULLDOWN);
    hal_pin_write(s->reset, false);
    hal_pin_mode(s->reset, HAL_OUT);
    hal_delay_us(200);
    hal_pin_write(s->reset, true);
    hal_delay_us(100);
    int e = ready(s);
    if (e != HAL_OK)
        return e;
    /* The sync word is 0x1424 after a reset. */
    uint8_t b[6] = {READ_REGISTER, 0x07, 0x40};
    if ((e = exchange(s, b, sizeof b)) != HAL_OK)
        return e;
    if (b[4] != 0x14 || b[5] != 0x24)
        return HAL_ENACK;
    /* Steps of 32 MHz / 2^25, which is 15625 Hz / 2^14. */
    uint32_t whole = q->hertz / 15625, rest = q->hertz % 15625;
    uint32_t f = (whole << 14) + ((rest << 14) + 7812) / 15625;
    bool high = q->hertz >= 902000000u;
    uint8_t sync = q->public ? 0x34 : 0x14, word = q->public ? 0x44 : 0x24;
    if ((e = COMMAND(s, STANDBY, 0)) != HAL_OK || (e = COMMAND(s, REGULATOR, 1)) != HAL_OK ||
        (e = COMMAND(s, DIO2_SWITCHES, 1)) != HAL_OK ||
        (e = COMMAND(s, CALIBRATE_IMAGE, high ? 0xe1 : 0xd7, high ? 0xe9 : 0xdb)) != HAL_OK ||
        (e = COMMAND(s, PACKET_TYPE, 1)) != HAL_OK ||
        (e = COMMAND(s, FREQUENCY, (uint8_t)(f >> 24), (uint8_t)(f >> 16), (uint8_t)(f >> 8), (uint8_t)f)) != HAL_OK ||
        (e = COMMAND(s, PA_CONFIG, 4, 7, 0, 1)) != HAL_OK ||
        /* 200 us to come up. */
        (e = COMMAND(s, TX_PARAMS, (uint8_t)q->dbm, 4)) != HAL_OK ||
        (e = COMMAND(s, MODULATION, q->spreading, q->bandwidth, q->coding, slow(s))) != HAL_OK ||
        (e = COMMAND(s, WRITE_REGISTER, 0x07, 0x40, sync, word)) != HAL_OK ||
        (e = COMMAND(s, DIO_IRQ, 0x02, 0x63, 0x02, 0x63, 0, 0, 0, 0)) != HAL_OK)
        return e;
    return ready(s);
}

int sx126x_send(sx126x *s, const void *data, uint8_t size) {
    int e = awake(s);
    uint8_t head[] = {WRITE_BUFFER, 0};
    if (e != HAL_OK || (e = COMMAND(s, STANDBY, 0)) != HAL_OK || (e = COMMAND(s, CLEAR_IRQ, 0x03, 0xff)) != HAL_OK ||
        (e = packet(s, size)) != HAL_OK || (e = with_data(s, head, sizeof head, data, NULL, size)) != HAL_OK ||
        (e = COMMAND(s, SET_TX, 0, 0, 0)) != HAL_OK)
        return e;
    uint32_t from = hal_millis(), most = sx126x_airtime_us(s, size) / 1000 + 20;
    while (!hal_pin_read(s->dio1)) {
        if (hal_millis() - from > most)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    return COMMAND(s, CLEAR_IRQ, 0x03, 0xff);
}

int sx126x_listen(sx126x *s) {
    int e = awake(s);
    if (e != HAL_OK || (e = COMMAND(s, STANDBY, 0)) != HAL_OK || (e = COMMAND(s, CLEAR_IRQ, 0x03, 0xff)) != HAL_OK ||
        (e = packet(s, 255)) != HAL_OK)
        return e;
    return COMMAND(s, SET_RX, 0xff, 0xff, 0xff);
}

int sx126x_received(sx126x *s, void *data, uint8_t room) {
    uint16_t flags;
    if (!hal_pin_read(s->dio1))
        return 0;
    int e = irq(s, &flags);
    if (e != HAL_OK || (e = COMMAND(s, CLEAR_IRQ, (uint8_t)(flags >> 8), (uint8_t)flags)) != HAL_OK)
        return e;
    if (!(flags & RX_DONE) || flags & CRC_ERROR)
        return flags & (HEADER_ERROR | CRC_ERROR) ? HAL_EDATA : 0;
    uint8_t where[4] = {RX_BUFFER}, how[5] = {PACKET_STATUS};
    if ((e = exchange(s, where, sizeof where)) != HAL_OK || (e = exchange(s, how, sizeof how)) != HAL_OK)
        return e;
    uint8_t head[] = {READ_BUFFER, where[3], 0}, size = where[2];
    e = with_data(s, head, sizeof head, NULL, data, size < room ? size : room);
    s->rssi = (int16_t)(-(how[2] / 2));
    s->snr = (int8_t)((int8_t)how[3] / 4);
    return e != HAL_OK ? e : size;
}

int sx126x_sleep(sx126x *s) {
    int e = awake(s);
    if (e != HAL_OK || (e = COMMAND(s, STANDBY, 0)) != HAL_OK || (e = COMMAND(s, SLEEP, 4)) != HAL_OK)
        return e;
    /* So long it does not notice CS. */
    hal_delay_us(500);
    return HAL_OK;
}
