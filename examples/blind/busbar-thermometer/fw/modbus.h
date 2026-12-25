/* Modbus RTU, the side that answers: functions 3 and 4 (read registers) and 6 (write one). */
#ifndef MODBUS_H
#define MODBUS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum {
    MODBUS_REGISTERS = 6,
    MODBUS_ANSWER_BYTES = 5 + 2 * MODBUS_REGISTERS,
    MODBUS_DRILL_REGISTER = 240,
    MODBUS_DRILL_VALUE = 0xdead,
};

typedef enum { MODBUS_NOT_FOR_US, MODBUS_ANSWER, MODBUS_DRILL } modbus_deed;

/* Looks at everything that was heard before the line fell silent. If a sound request to `self` is in it, the answer
 * goes to `answer`, which has room for MODBUS_ANSWER_BYTES, and its length to `length`. */
modbus_deed modbus_hear(const uint8_t *heard, size_t n, uint8_t self, const uint16_t registers[MODBUS_REGISTERS],
                        uint8_t *answer, size_t *length);

#endif
