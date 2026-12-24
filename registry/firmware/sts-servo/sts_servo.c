/* sts_servo.c - see sts_servo.h */
#include "sts_servo.h"

static uint8_t sum(const uint8_t *packet) {
    uint8_t total = 0;
    for (int i = 2; i < packet[3] + 3; i++)
        total = (uint8_t)(total + packet[i]);
    return (uint8_t)~total;
}

/* The parameters are in place already. */
static size_t finish(uint8_t *out, uint8_t id, uint8_t instruction, size_t n) {
    out[0] = out[1] = 0xff;
    out[2] = id;
    out[3] = (uint8_t)(n + 2);
    out[4] = instruction;
    out[5 + n] = sum(out);
    return n + 6;
}

static void copy(uint8_t *to, const uint8_t *from, size_t n) {
    while (n--)
        *to++ = *from++;
}

size_t servo_packet(uint8_t *out, uint8_t id, uint8_t instruction, const uint8_t *data, uint8_t n) {
    copy(out + 5, data, n);
    return finish(out, id, instruction, n);
}

size_t servo_ping(uint8_t *out, uint8_t id) {
    return finish(out, id, SERVO_PING, 0);
}

size_t servo_read(uint8_t *out, uint8_t id, uint8_t at, uint8_t n) {
    out[5] = at;
    out[6] = n;
    return finish(out, id, SERVO_READ, 2);
}

size_t servo_write(uint8_t *out, uint8_t id, uint8_t at, const uint8_t *data, uint8_t n) {
    out[5] = at;
    copy(out + 6, data, n);
    return finish(out, id, SERVO_WRITE, n + 1u);
}

size_t servo_sync_read(uint8_t *out, const uint8_t *ids, uint8_t count, uint8_t at, uint8_t n) {
    if (count > 251)
        return 0;
    out[5] = at;
    out[6] = n;
    copy(out + 7, ids, count);
    return finish(out, SERVO_EVERYBODY, SERVO_SYNC_READ, count + 2u);
}

size_t servo_sync_write(uint8_t *out, const uint8_t *ids, uint8_t count, uint8_t at, const uint8_t *data, uint8_t n) {
    size_t all = count * (n + 1u) + 2;
    if (all > 253)
        return 0;
    out[5] = at;
    out[6] = n;
    uint8_t *to = out + 7;
    for (uint8_t i = 0; i < count; i++, to += n + 1, data += n) {
        *to = ids[i];
        copy(to + 1, data, n);
    }
    return finish(out, SERVO_EVERYBODY, SERVO_SYNC_WRITE, all);
}

bool servo_feed(servo_reader *r, uint8_t byte) {
    if (r->got > 3 && r->got == r->bytes[3] + 4)
        r->got = 0; /* the last one was complete */
    /* No servo has the number ff: a third ff belongs to the head, the first was a stray byte. */
    if (r->got < 2 ? byte != 0xff : r->got == 2 && byte == 0xff) {
        r->got = r->got < 2 ? 0 : 2;
        return false;
    }
    r->bytes[r->got++] = byte;
    if (r->got == 4 && byte < 2) {
        r->got = 0;
        r->broken++;
    }
    if (r->got < 6 || r->got != r->bytes[3] + 4)
        return false;
    if (byte == sum(r->bytes))
        return true;
    r->got = 0;
    r->broken++;
    return false;
}
