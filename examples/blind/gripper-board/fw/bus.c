/* Questions and answers on the servos' wire: 1 Mbit/s, one question at a time, and nobody waits longer than 3 ms. */
#include "board.h"
#include "gripper.h"
#include "hal_half.h"
#include "sts_servo.h"

enum { ANSWER_US = 3000 }; /* a servo answers within 1 ms, its answer of 21 bytes takes 0.2 ms */

static servo_reader reader;

void bus_init(void) {
    hal_half_init(BOARD_SERVOS, 1000000, HAL_NO_PIN);
}

static bool answer(uint8_t number) {
    uint32_t since = hal_micros();
    while (hal_micros() - since < ANSWER_US) {
        int byte = hal_half_get(BOARD_SERVOS);
        if (byte < 0)
            hal_idle();
        else if (servo_feed(&reader, (uint8_t)byte) && servo_id(reader.bytes) == number)
            return true;
    }
    return false;
}

static void ask(const uint8_t *packet, size_t n) {
    /* What an earlier question still brought in is no answer to this one. */
    while (hal_half_get(BOARD_SERVOS) >= 0) {
    }
    reader.got = 0;
    hal_half_write(BOARD_SERVOS, packet, n);
}

bool bus_ping(uint8_t number) {
    uint8_t out[8];
    ask(out, servo_ping(out, number));
    return answer(number);
}

static int32_t size_of(int32_t value) {
    return value < 0 ? -value : value;
}

bool bus_ask(int which, servo_state *to) {
    enum { FIRST = SERVO_REG_POSITION, COUNT = SERVO_REG_CURRENT + 2 - SERVO_REG_POSITION };
    uint8_t out[8];
    ask(out, servo_read(out, SERVO_NUMBER(which), FIRST, COUNT));
    if (!answer(SERVO_NUMBER(which)) || servo_bytes(reader.bytes) != COUNT)
        return false;
    const uint8_t *in = servo_data(reader.bytes);
    to->position = servo_signed(servo_word(in));
    to->speed = servo_signed(servo_word(in + SERVO_REG_SPEED - FIRST));
    to->effort = servo_word(in + 60 - FIRST) & 0x3ff; /* register 60: bit 10 is the direction */
    to->celsius = in[SERVO_REG_TEMPERATURE - FIRST];
    to->faults = in[SERVO_REG_FAULTS - FIRST] | servo_code(reader.bytes);
    to->current = size_of(servo_signed(servo_word(in + SERVO_REG_CURRENT - FIRST)));
    return true;
}

bool bus_tell(uint8_t number, uint8_t at, const uint8_t *data, uint8_t n) {
    uint8_t out[24];
    if (n > 16)
        return false;
    ask(out, servo_write(out, number, at, data, n));
    return answer(number);
}

static struct {
    int32_t goal, speed, limit;
    bool unheard;
} orders[SERVOS];

void bus_move(int which, int32_t goal, int32_t speed, int32_t limit) {
    /* 1000 steps/s2 for the finger, so that it arrives softly; the wrist stops within 4 degrees with 3000. */
    const uint8_t acceleration = which == FINGER ? 10 : 30;
    if (goal < 0)
        goal = 0;
    if (goal > 4095)
        goal = 4095;
    /* From register 41 on: acceleration, goal, time (none), speed, limit. The limit goes with the
     * goal, in one packet: the servo never moves with an old one. */
    const uint8_t data[9] = {
        acceleration,          (uint8_t)goal,  (uint8_t)(goal >> 8),  0, 0, (uint8_t)speed,
        (uint8_t)(speed >> 8), (uint8_t)limit, (uint8_t)(limit >> 8),
    };
    orders[which].goal = goal;
    orders[which].speed = speed;
    orders[which].limit = limit;
    orders[which].unheard = !bus_tell(SERVO_NUMBER(which), SERVO_REG_ACCELERATION, data, sizeof data);
}

bool bus_unheard(int which) {
    return orders[which].unheard;
}

void bus_repeat(int which) {
    bus_move(which, orders[which].goal, orders[which].speed, orders[which].limit);
}

bool bus_limp(int which) {
    const uint8_t off = 0;
    return bus_tell(SERVO_NUMBER(which), SERVO_REG_TORQUE, &off, 1);
}
