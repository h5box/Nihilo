/* The pins of the car by the names that board.h gives them, as plain numbers: the program runs on this computer. */
#pragma once
#define HAL_HAS_STORE 1
#define HAL_HAS_SPI 1
#define HAL_HAS_SLEEP 1
typedef int hal_pin, hal_i2c, hal_uart, hal_pwm, hal_adc, hal_spi;
enum { BOARD_HOLD = 1, BOARD_GO, BOARD_CHARGER, BOARD_MOTORS, BOARD_FORKLIGHT, BOARD_GYRO_CS, BOARD_EYELIGHT };
enum { BOARD_K_UP = 10, BOARD_K_DOWN, BOARD_K_LEFT, BOARD_K_RIGHT, BOARD_K_CLEAR };
enum { BOARD_L_UP = 20, BOARD_L_DOWN, BOARD_L_LEFT, BOARD_L_RIGHT, BOARD_L_BAD, PINS };
enum { BOARD_LEFT_FWD, BOARD_LEFT_REV, BOARD_RIGHT_FWD, BOARD_RIGHT_REV, BOARD_TONE };
enum {
    BOARD_LEFT_A,
    BOARD_LEFT_B,
    BOARD_RIGHT_A,
    BOARD_RIGHT_B,
    BOARD_EYE_FL,
    BOARD_EYE_FR,
    BOARD_EYE_RL,
    BOARD_EYE_RR
};
enum { BOARD_CELL = 8 };
enum { BOARD_GYRO, BOARD_SAY };
