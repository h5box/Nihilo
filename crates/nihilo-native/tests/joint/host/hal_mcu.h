/* hal_mcu.h - a "chip" on this machine: what examples/joint24/fw/main.c needs, played by
 * board24.c around the motor of bench.c. */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#define HAL_HAS_MOTOR 1
#define HAL_HAS_SPI 1
#define HAL_HAS_CAN 1
#define HAL_HAS_STORE 1
#define HAL_STORE_BYTES 1024
#define HAL_STORE_MS 50
#define HAL_CAN_BUFFER 16

typedef uint8_t hal_pin;
#define HAL_NO_PIN ((hal_pin)0xff)
typedef struct {
    hal_pin sda, scl;
} hal_i2c;
typedef struct {
    hal_pin tx, rx;
} hal_uart, hal_can;
typedef struct {
    hal_pin pin;
} hal_pwm, hal_adc;
typedef struct {
    hal_pin sck, mosi, miso;
} hal_spi;
typedef struct {
    hal_pin uh;
} hal_motor;

#endif
