/* Handles of hal.h for drivers that run on the bench. */
#ifndef HAL_MCU_H
#define HAL_MCU_H

typedef int hal_pin, hal_i2c, hal_uart, hal_pwm, hal_adc;

/* hal_spi.h: its functions are those of the test. */
#define HAL_HAS_SPI
typedef int hal_spi;

#endif
