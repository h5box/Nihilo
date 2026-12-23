#ifndef HAL_MCU_H
#define HAL_MCU_H

typedef uint8_t hal_pin;
typedef struct {
    hal_pin sda, scl;
} hal_i2c;
typedef uint8_t hal_uart, hal_pwm, hal_adc;

enum { P0, P1, P2, P3 };
enum { I2C1 };
#define HAL_PIN(pin) (pin)
#define HAL_I2C(sda, scl, unit) ((hal_i2c){sda, scl})

#endif
