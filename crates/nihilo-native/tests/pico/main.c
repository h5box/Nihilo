/* What an example for the SDK looks like: it knows nothing of Nihilo. */
#include "hardware/adc.h"
#include "hardware/clocks.h"
#include "hardware/pwm.h"
#include "hardware/watchdog.h"
#include "pico/stdlib.h"

#include <stdio.h>

#define LED 25
#define KEY 15
#define TONE 16
#define LEVEL 28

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
    for (;;) {
        int got = getchar_timeout_us(0);
        if (got == '?')
            printf("%d presses, %.3f V, %.6f s\n", presses, adc_read() * (3.3 / 4096), time_us_64() / 1e6);
        else if (got == '!')
            watchdog_reboot(0, 0, 10);
        sleep_ms(1);
    }
}
