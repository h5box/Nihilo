#include "modbus.h"

enum { READ_HOLDING = 3, READ_INPUT = 4, WRITE_ONE = 6, REQUEST_BYTES = 8 };
enum { ILLEGAL_FUNCTION = 1, ILLEGAL_ADDRESS = 2, ILLEGAL_VALUE = 3 };

static uint16_t crc16(const uint8_t *bytes, size_t n) {
    uint16_t crc = 0xffff;
    while (n--) {
        crc ^= *bytes++;
        for (int i = 0; i < 8; i++)
            crc = crc & 1 ? (uint16_t)(crc >> 1 ^ 0xa001) : (uint16_t)(crc >> 1);
    }
    return crc;
}

static uint16_t big(const uint8_t *at) {
    return (uint16_t)(at[0] << 8 | at[1]);
}

/* The checksum over a frame that ends with its own is zero. */
static bool sound(const uint8_t *frame, size_t n) {
    return n >= 4 && crc16(frame, n) == 0;
}

static size_t seal(uint8_t *answer, size_t n) {
    uint16_t crc = crc16(answer, n);
    answer[n] = (uint8_t)crc;
    answer[n + 1] = (uint8_t)(crc >> 8);
    return n + 2;
}

static size_t refuse(uint8_t *answer, uint8_t why) {
    answer[1] |= 0x80;
    answer[2] = why;
    return seal(answer, 3);
}

/* The last sound request to `self` in what was heard, or NULL. Others may have talked right before it, without the
 * pause of the book, and a line on which a broken module weighs gives a wrong character when the PLC lets go of it. */
static const uint8_t *request_in(const uint8_t *heard, size_t n, uint8_t self) {
    for (size_t end = n; end >= REQUEST_BYTES; end--) {
        const uint8_t *at = heard + end - REQUEST_BYTES;
        bool known = at[1] == READ_HOLDING || at[1] == READ_INPUT || at[1] == WRITE_ONE;
        if (at[0] == self && known && sound(at, REQUEST_BYTES))
            return at;
    }
    return NULL;
}

modbus_deed modbus_hear(const uint8_t *heard, size_t n, uint8_t self, const uint16_t registers[MODBUS_REGISTERS],
                        uint8_t *answer, size_t *length) {
    const uint8_t *request = request_in(heard, n, self);
    answer[0] = self;
    if (!request) {
        /* Something else for us: whole, or with one wrong character behind it. Never an answer, whose function has bit
         * 7 or which is one of the known ones. */
        bool other = n >= 5 && heard[0] == self && !(heard[1] & 0x80) && heard[1] != READ_HOLDING &&
                     heard[1] != READ_INPUT && heard[1] != WRITE_ONE && (sound(heard, n) || sound(heard, n - 1));
        if (!other)
            return MODBUS_NOT_FOR_US;
        answer[1] = heard[1];
        *length = refuse(answer, ILLEGAL_FUNCTION);
        return MODBUS_ANSWER;
    }
    answer[1] = request[1];
    uint16_t first = big(request + 2), value = big(request + 4);
    if (request[1] == WRITE_ONE) {
        if (first == MODBUS_DRILL_REGISTER && value == MODBUS_DRILL_VALUE)
            return MODBUS_DRILL;
        *length = refuse(answer, first == MODBUS_DRILL_REGISTER ? ILLEGAL_VALUE : ILLEGAL_ADDRESS);
        return MODBUS_ANSWER;
    }
    if (value == 0 || value > 125) {
        *length = refuse(answer, ILLEGAL_VALUE);
    } else if (first >= MODBUS_REGISTERS || value > MODBUS_REGISTERS - first) {
        *length = refuse(answer, ILLEGAL_ADDRESS);
    } else {
        answer[2] = (uint8_t)(2 * value);
        for (uint16_t i = 0; i < value; i++) {
            answer[3 + 2 * i] = (uint8_t)(registers[first + i] >> 8);
            answer[4 + 2 * i] = (uint8_t)registers[first + i];
        }
        *length = seal(answer, 3 + 2 * (size_t)value);
    }
    return MODBUS_ANSWER;
}
