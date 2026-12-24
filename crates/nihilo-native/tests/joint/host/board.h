/* board.h - as the compiler writes it for examples/joint24, for the chip of hal_mcu.h. */
#ifndef BOARD_H
#define BOARD_H

#include "hal.h"

enum {
    PIN_ENABLE,
    PIN_ZERO,
    PIN_PERMIT,
    PIN_FAULT,
    PIN_LED,
    PIN_CS,
    PIN_AMPS_U,
    PIN_AMPS_V,
    PIN_AMPS_W,
    PIN_SUPPLY,
    PIN_BOARD_NTC,
    PIN_MOTOR_NTC,
    PINS
};

#define BOARD_ENABLE ((hal_pin)PIN_ENABLE)
#define BOARD_ZERO ((hal_pin)PIN_ZERO)
#define BOARD_PERMIT ((hal_pin)PIN_PERMIT)
#define BOARD_FAULT ((hal_pin)PIN_FAULT)
#define BOARD_LED ((hal_pin)PIN_LED)
#define BOARD_ENC_CS ((hal_pin)PIN_CS)
#define BOARD_AMPS_U ((hal_adc){PIN_AMPS_U})
#define BOARD_AMPS_V ((hal_adc){PIN_AMPS_V})
#define BOARD_AMPS_W ((hal_adc){PIN_AMPS_W})
#define BOARD_SUPPLY ((hal_adc){PIN_SUPPLY})
#define BOARD_BOARD_NTC ((hal_adc){PIN_BOARD_NTC})
#define BOARD_MOTOR_NTC ((hal_adc){PIN_MOTOR_NTC})
#define BOARD_ENC ((hal_spi){0, 0, 0})
#define BOARD_NET ((hal_can){0, 0})
#define BOARD_DRIVE ((hal_motor){0})
#define BOARD_RTOP_OHMS 100000
#define BOARD_RBOTTOM_OHMS 6800

#endif
