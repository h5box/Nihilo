/* What an example for the SDK looks like: it knows nothing of Nihilo. */
#include "hardware/adc.h"
#include "hardware/clocks.h"
#include "hardware/i2c.h"
#include "hardware/pwm.h"
#include "hardware/spi.h"
#include "hardware/watchdog.h"
#include "pico/stdlib.h"

#include <stdio.h>

#define LED 25
#define KEY 15
#define TONE 16
#define LEVEL 28
#define SDA 20
#define SCL 21
#define MEMORY 9 /* its select line; 10 to 12 are SCK, TX and RX of SPI1 */

static volatile int presses;
static void pressed(uint gpio, uint32_t events) {
    if (gpio == KEY && (events & GPIO_IRQ_EDGE_RISE))
        presses++;
}

static bool blink(repeating_timer_t *timer) {
    (void)timer;
    gpio_xor_mask(1u << LED);
    return true;
}

/* The register of a TMP112, 1/16 degree in the upper twelve bits */
static double temperature(void) {
    uint8_t which = 0, raw[2] = {0};
    if (i2c_write_blocking(i2c0, 0x48, &which, 1, true) != 1 || i2c_read_blocking(i2c0, 0x48, raw, 2, false) != 2)
        return -1000;
    return (int16_t)(raw[0] << 8 | raw[1]) / 256.0;
}

/* The three bytes with which a flash memory says what it is */
static unsigned memory(void) {
    const uint8_t ask[4] = {0x9f};
    uint8_t got[4];
    gpio_put(MEMORY, false);
    spi_write_read_blocking(spi1, ask, got, 4);
    gpio_put(MEMORY, true);
    return (unsigned)got[1] << 16 | (unsigned)got[2] << 8 | got[3];
}

int main(void) {
    stdio_init_all();
    printf("%s start, clk_sys %u kHz\n", watchdog_caused_reboot() ? "watchdog" : "first",
           (unsigned)frequency_count_khz(CLOCKS_FC0_SRC_VALUE_CLK_SYS));
    gpio_init(LED);
    gpio_set_dir(LED, GPIO_OUT);
    gpio_init(KEY);
    gpio_set_irq_enabled_with_callback(KEY, GPIO_IRQ_EDGE_RISE, true, pressed);
    repeating_timer_t timer;
    add_repeating_timer_ms(-5, blink, NULL, &timer);
    gpio_set_function(TONE, GPIO_FUNC_PWM);
    uint slice = pwm_gpio_to_slice_num(TONE);
    pwm_set_clkdiv(slice, 150);
    pwm_set_wrap(slice, 999);
    pwm_set_gpio_level(TONE, 250);
    pwm_set_enabled(slice, true);
    adc_init();
    adc_gpio_init(LEVEL);
    adc_select_input(LEVEL - 26);
    i2c_init(i2c0, 400 * 1000);
    gpio_set_function(SDA, GPIO_FUNC_I2C);
    gpio_set_function(SCL, GPIO_FUNC_I2C);
    spi_init(spi1, 10 * 1000 * 1000);
    for (uint pin = 10; pin < 13; pin++)
        gpio_set_function(pin, GPIO_FUNC_SPI);
    gpio_init(MEMORY);
    gpio_put(MEMORY, true);
    gpio_set_dir(MEMORY, GPIO_OUT);
    uint8_t nothing;
    bool nobody = i2c_read_blocking(i2c0, 0x23, &nothing, 1, false) == PICO_ERROR_GENERIC;
    for (;;) {
        int got = getchar_timeout_us(0);
        if (got == '?')
            printf("%d presses, %.3f V, %.4f C, memory %06x, %s, %.6f s\n", presses, adc_read() * (3.3 / 4096),
                   temperature(), memory(), nobody ? "nobody" : "somebody", time_us_64() / 1e6);
        else if (got == '!')
            watchdog_reboot(0, 0, 10);
        sleep_ms(1);
    }
}
