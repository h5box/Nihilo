/* sts_servo.h - packets for bus servos of the series STS and SMS, for whoever leads the bus.
 *
 * Builds questions and takes answers apart, nothing else: it knows no serial port, waits for
 * nothing and keeps nothing but the packet that is coming in. So it runs beside anything that
 * brings bytes. `out` needs SERVO_PACKET bytes unless something shorter is said.
 *
 * A packet is ff ff, number of the servo, length, instruction (in an answer: faults), parameters,
 * and the inverted sum of all that follows ff ff. Words come with the low byte first.
 */
#ifndef STS_SERVO_H
#define STS_SERVO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum {
    SERVO_EVERYBODY = 254, /* reaches all; nobody answers, except to a ping */
    SERVO_PACKET = 4 + 255,
};

enum {
    SERVO_PING = 1,
    SERVO_READ = 2,
    SERVO_WRITE = 3,
    SERVO_WRITE_LATER = 4,
    SERVO_ACTION = 5,
    SERVO_SYNC_READ = 0x82,
    SERVO_SYNC_WRITE = 0x83,
};

/* Registers that firmware is likely to need; those of two bytes are marked. */
enum {
    SERVO_REG_ID = 5,
    SERVO_REG_BAUD = 6,        /* 0: 1 Mbit/s */
    SERVO_REG_MOST_VOLTS = 14, /* 0.1 V */
    SERVO_REG_MODE = 33,
    SERVO_REG_TORQUE = 40, /* 0 off, 1 on */
    SERVO_REG_ACCELERATION = 41,
    SERVO_REG_GOAL = 42,         /* 2; a write switches the torque on */
    SERVO_REG_GOAL_SPEED = 46,   /* 2 */
    SERVO_REG_TORQUE_LIMIT = 48, /* 2; 0.1 % */
    SERVO_REG_LOCK = 55,
    SERVO_REG_POSITION = 56,    /* 2; 4096 steps in a turn, sign in bit 15 */
    SERVO_REG_SPEED = 58,       /* 2; steps/s, sign in bit 15 */
    SERVO_REG_VOLTS = 62,       /* 0.1 V */
    SERVO_REG_TEMPERATURE = 63, /* degrees C */
    SERVO_REG_FAULTS = 65,      /* the bits of servo_fault */
    SERVO_REG_MOVING = 66,
    SERVO_REG_CURRENT = 69,           /* 2; 6.5 mA, sign in bit 15 */
    SERVO_REG_MOST_ACCELERATION = 85, /* 50 from the factory, 254 for one that is led along a way */
};

enum { SERVO_MODE_POSITION, SERVO_MODE_SPEED, SERVO_MODE_VOLTAGE, SERVO_MODE_STEPS };

typedef enum {
    SERVO_FAULT_VOLTS = 1,
    SERVO_FAULT_SENSOR = 2,
    SERVO_FAULT_HOT = 4,
    SERVO_FAULT_CURRENT = 8,
    SERVO_FAULT_OVERLOAD = 32,
} servo_fault;

/* All return the length of what they wrote. */
size_t servo_packet(uint8_t *out, uint8_t id, uint8_t instruction, const uint8_t *data, uint8_t n); /* n up to 253 */
size_t servo_ping(uint8_t *out, uint8_t id);                                                        /* 6 bytes */
size_t servo_read(uint8_t *out, uint8_t id, uint8_t at, uint8_t n);                                 /* 8 bytes */
size_t servo_write(uint8_t *out, uint8_t id, uint8_t at, const uint8_t *data, uint8_t n);           /* n up to 252 */
/* Asks several at once: they answer one after the other in the order of `ids`. */
size_t servo_sync_read(uint8_t *out, const uint8_t *ids, uint8_t count, uint8_t at, uint8_t n);
/* Tells several at once: `data` has n bytes for each. 0 if it does not fit in a packet. */
size_t servo_sync_write(uint8_t *out, const uint8_t *ids, uint8_t count, uint8_t at, const uint8_t *data, uint8_t n);

/* Takes a stream of bytes apart; all zero at the start. What is no packet is passed over, and a
 * packet whose sum is wrong is counted and dropped. */
typedef struct {
    uint8_t bytes[SERVO_PACKET];
    uint16_t got;
    uint16_t broken;
} servo_reader;

/* True when `byte` completes a good packet: it is in `bytes` until the next byte comes. */
bool servo_feed(servo_reader *r, uint8_t byte);

static inline uint8_t servo_id(const uint8_t *packet) {
    return packet[2];
}
/* The instruction of a question, the faults in an answer. */
static inline uint8_t servo_code(const uint8_t *packet) {
    return packet[4];
}
static inline const uint8_t *servo_data(const uint8_t *packet) {
    return packet + 5;
}
static inline uint8_t servo_bytes(const uint8_t *packet) {
    return (uint8_t)(packet[3] - 2);
}
static inline uint16_t servo_word(const uint8_t *at) {
    return (uint16_t)(at[0] | at[1] << 8);
}
/* Their negative numbers: the size, and the sign in bit 15. */
static inline int32_t servo_signed(uint16_t word) {
    int32_t size = word & 0x7fff;
    return word & 0x8000 ? -size : size;
}

#endif
