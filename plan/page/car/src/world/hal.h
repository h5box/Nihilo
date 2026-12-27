/* What the car's program and its drivers use of hal.h, with the same names and meanings as on the chip. */
#ifndef HAL_H
#define HAL_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef int hal_pin, hal_pwm, hal_adc, hal_spi, hal_uart;
typedef enum { HAL_IN, HAL_OUT, HAL_IN_PULLUP, HAL_IN_PULLDOWN, HAL_ANALOG } hal_mode;
enum { HAL_OK = 0, HAL_EIO = -1 };
int hal_pin_mode(hal_pin pin, hal_mode mode);
void hal_pin_write(hal_pin pin, bool on);
bool hal_pin_read(hal_pin pin);
uint32_t hal_millis(void);
uint32_t hal_micros(void);
void hal_idle(void);
void hal_sleep_ms(uint32_t ms);
uint16_t hal_adc_read(hal_adc in);
uint32_t hal_supply_mv(void);
void hal_watchdog_start(uint32_t ms);
void hal_watchdog_feed(void);
int hal_uart_init(hal_uart uart, uint32_t baud);
void hal_uart_puts(hal_uart uart, const char *text);
int hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t permille);
#endif
