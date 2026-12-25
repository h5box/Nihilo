#include "sx1278_drv.h"

enum {
    FIFO = 0x00,
    OP_MODE = 0x01,
    FREQUENCY = 0x06,
    PA_CONFIG = 0x09,
    FIFO_AT = 0x0d,
    TX_BASE = 0x0e,
    RX_CURRENT = 0x10,
    IRQ = 0x12,
    RX_BYTES = 0x13,
    SNR = 0x19,
    PACKET_RSSI = 0x1a,
    HOP_CHANNEL = 0x1c,
    MODEM_1 = 0x1d,
    MODEM_2 = 0x1e,
    LENGTH = 0x22,
    MODEM_3 = 0x26,
    SYNC = 0x39,
    MAPPING = 0x40,
    VERSION = 0x42,
};
/* LoRa, and the registers of the lower bands. */
enum { SLEEP = 0x88, STANDBY = 0x89, TX = 0x8b, RX = 0x8d };
enum { TX_DONE = 0x08, CRC_ERROR = 0x20, RX_DONE = 0x40 };
enum { PREAMBLE = 8 };

static void put(const sx1278 *s, uint8_t at, uint8_t value) {
    uint8_t b[] = {(uint8_t)(at | 0x80), value};
    spi_hand_exchange(&s->wires, b, NULL, sizeof b);
}
static uint8_t get(const sx1278 *s, uint8_t at) {
    uint8_t b[] = {at, 0};
    spi_hand_exchange(&s->wires, b, b, sizeof b);
    return b[1];
}

static uint32_t symbol_us(const sx1278 *s) {
    /* 2^SF / 62.5 kHz is 16 us * 2^SF. */
    return (16u << s->set.spreading) >> (s->set.bandwidth - SX1278_62K5);
}
/* Page 114: for symbols of more than 16 ms. */
static bool slow(const sx1278 *s) {
    return symbol_us(s) > 16000;
}
uint32_t sx1278_airtime_us(const sx1278 *s, uint8_t size) {
    int sf = s->set.spreading, bits = 8 * size - 4 * sf + 28 + 16, each = 4 * (slow(s) ? sf - 2 : sf);
    int blocks = (bits + each - 1) / each;
    uint32_t quarters = 4 * (PREAMBLE + 8 + (uint32_t)(blocks > 0 ? blocks : 0) * (s->set.coding + 4u)) + 17;
    return quarters * (symbol_us(s) / 4);
}

/* Its crystal needs 250 us if it slept. */
static void standby(const sx1278 *s) {
    put(s, OP_MODE, STANDBY);
    hal_delay_us(300);
}

int sx1278_init(sx1278 *s) {
    const sx1278_settings *q = &s->set;
    if (q->hertz < 410000000u || q->hertz > 525000000u || q->spreading < 7 || q->spreading > 12 ||
        q->bandwidth < SX1278_62K5 || q->bandwidth > SX1278_250K || q->coding < 1 || q->coding > 4 || q->dbm < 2 ||
        q->dbm > 17)
        return HAL_ERANGE;
    spi_hand_init(&s->wires);
    hal_pin_mode(s->dio0, HAL_IN_PULLDOWN);
    /* Nobody may hold this line high, page 115: the chip does so itself. */
    hal_pin_write(s->reset, false);
    hal_pin_mode(s->reset, HAL_OUT_OPEN_DRAIN);
    hal_delay_us(200);
    hal_pin_write(s->reset, true);
    hal_sleep_ms(6);
    if (get(s, VERSION) != 0x12)
        return HAL_ENACK;
    /* The step from FSK to LoRa is possible in sleep only. */
    put(s, OP_MODE, 0x08);
    put(s, OP_MODE, SLEEP);
    /* Steps of 32 MHz / 2^19, which is 15625 Hz / 2^8. */
    uint32_t whole = q->hertz / 15625, rest = q->hertz % 15625;
    uint32_t f = (whole << 8) + ((rest << 8) + 7812) / 15625;
    put(s, FREQUENCY, (uint8_t)(f >> 16));
    put(s, FREQUENCY + 1, (uint8_t)(f >> 8));
    put(s, FREQUENCY + 2, (uint8_t)f);
    put(s, PA_CONFIG, (uint8_t)(0x80 | (q->dbm - 2)));
    /* All 256 bytes for what is sent, and all for what is heard: never both at once. */
    put(s, TX_BASE, 0);
    put(s, MODEM_1, (uint8_t)(q->bandwidth << 4 | q->coding << 1));
    put(s, MODEM_2, (uint8_t)(q->spreading << 4 | 4));
    /* The gain is its own business. */
    put(s, MODEM_3, slow(s) ? 0x0c : 0x04);
    put(s, SYNC, q->public ? 0x34 : 0x12);
    standby(s);
    /* What was written is there, or the wires are not. */
    return get(s, OP_MODE) == STANDBY && get(s, FREQUENCY + 1) == (uint8_t)(f >> 8) ? HAL_OK : HAL_EDATA;
}

int sx1278_send(sx1278 *s, const void *data, uint8_t size) {
    if (!size)
        return HAL_ERANGE;
    standby(s);
    put(s, IRQ, 0xff);
    put(s, LENGTH, size);
    put(s, FIFO_AT, 0);
    uint8_t head = FIFO | 0x80;
    spi_hand_exchange_two(&s->wires, &head, 1, data, NULL, size);
    put(s, MAPPING, 1 << 6); /* DIO0 is TxDone */
    put(s, OP_MODE, TX);
    uint32_t from = hal_millis(), most = sx1278_airtime_us(s, size) / 1000 + 20;
    while (!hal_pin_read(s->dio0)) {
        if (hal_millis() - from > most) {
            standby(s);
            return HAL_ETIMEOUT;
        }
        hal_sleep_ms(1);
    }
    put(s, IRQ, 0xff);
    return HAL_OK;
}

int sx1278_listen(sx1278 *s) {
    standby(s);
    put(s, IRQ, 0xff);
    put(s, MAPPING, 0); /* DIO0 is RxDone */
    put(s, OP_MODE, RX);
    /* If it cannot settle on this frequency it says so. */
    hal_delay_us(200);
    return get(s, OP_MODE) == RX && !(get(s, HOP_CHANNEL) & 0x80) ? HAL_OK : HAL_ETIMEOUT;
}

int sx1278_received(sx1278 *s, void *data, uint8_t room) {
    if (!hal_pin_read(s->dio0))
        return 0;
    uint8_t flags = get(s, IRQ);
    put(s, IRQ, flags);
    if (!(flags & RX_DONE))
        return 0;
    if (flags & CRC_ERROR || !(get(s, HOP_CHANNEL) & 0x40))
        return HAL_EDATA;
    uint8_t size = get(s, RX_BYTES), head = FIFO;
    int8_t snr = (int8_t)get(s, SNR);
    /* Section 5.5.5: above the noise 15 steps are 16 dB, and below it the noise is what it has measured. */
    int raw = get(s, PACKET_RSSI);
    s->rssi = (int16_t)(snr < 0 ? raw - 164 + snr / 4 : (raw * 16 + 7) / 15 - 164);
    s->snr = (int8_t)(snr / 4);
    put(s, FIFO_AT, get(s, RX_CURRENT));
    spi_hand_exchange_two(&s->wires, &head, 1, NULL, data, size < room ? size : room);
    return size;
}

int sx1278_sleep(sx1278 *s) {
    put(s, OP_MODE, SLEEP);
    return get(s, OP_MODE) == SLEEP ? HAL_OK : HAL_EDATA;
}
