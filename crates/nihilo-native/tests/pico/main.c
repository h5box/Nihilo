/* What an example for the SDK looks like: it knows nothing of Nihilo. */
#include "hardware/adc.h"
#include "hardware/clocks.h"
#include "hardware/dma.h"
#include "hardware/flash.h"
#include "hardware/i2c.h"
#include "hardware/pwm.h"
#include "hardware/spi.h"
#include "hardware/sync.h"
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

static volatile bool answered;
static void received(void) {
    dma_hw->ints0 = dma_hw->ints0;
    answered = true;
}

/* The three bytes with which a flash memory says what it is; one channel asks, the other one takes the answer. */
static unsigned memory(void) {
    static const uint8_t ask[4] = {0x9f};
    static uint8_t got[4];
    static int in = -1, out;
    if (in < 0) {
        in = dma_claim_unused_channel(true);
        out = dma_claim_unused_channel(true);
        dma_channel_set_irq0_enabled(in, true);
        irq_set_exclusive_handler(DMA_IRQ_0, received);
        irq_set_enabled(DMA_IRQ_0, true);
    }
    dma_channel_config to = dma_channel_get_default_config(out), from = dma_channel_get_default_config(in);
    channel_config_set_transfer_data_size(&to, DMA_SIZE_8);
    channel_config_set_transfer_data_size(&from, DMA_SIZE_8);
    channel_config_set_dreq(&to, spi_get_dreq(spi1, true));
    channel_config_set_dreq(&from, spi_get_dreq(spi1, false));
    channel_config_set_read_increment(&from, false);
    channel_config_set_write_increment(&from, true);
    dma_channel_configure(out, &to, &spi_get_hw(spi1)->dr, ask, 4, false);
    dma_channel_configure(in, &from, got, &spi_get_hw(spi1)->dr, 4, false);
    answered = false;
    gpio_put(MEMORY, false);
    dma_start_channel_mask(1u << in | 1u << out);
    while (!answered)
        tight_loop_contents();
    gpio_put(MEMORY, true);
    return (unsigned)got[1] << 16 | (unsigned)got[2] << 8 | got[3];
}

/* The CRC-32 of Ethernet, by the hardware */
static unsigned checksum(const char *text, uint length) {
    static char copy[16];
    int channel = dma_claim_unused_channel(true);
    dma_channel_config how = dma_channel_get_default_config(channel);
    channel_config_set_transfer_data_size(&how, DMA_SIZE_8);
    channel_config_set_write_increment(&how, true);
    channel_config_set_sniff_enable(&how, true);
    dma_sniffer_enable(channel, DMA_SNIFF_CTRL_CALC_VALUE_CRC32R, true);
    dma_sniffer_set_output_reverse_enabled(true);
    dma_sniffer_set_output_invert_enabled(true);
    dma_sniffer_set_data_accumulator(~0u);
    dma_channel_configure(channel, &how, copy, text, length, true);
    dma_channel_wait_for_finish_blocking(channel);
    dma_channel_unclaim(channel);
    return dma_sniffer_get_data_accumulator();
}

/* A number that outlasts a reset, in the last sector */
#define KEPT_AT (PICO_FLASH_SIZE_BYTES - FLASH_SECTOR_SIZE)
static int kept(void) {
    return *(const volatile int *)(XIP_NOCACHE_NOALLOC_BASE + KEPT_AT);
}
static void keep(int number) {
    static uint8_t page[FLASH_PAGE_SIZE];
    *(int *)page = number;
    uint32_t before = save_and_disable_interrupts();
    flash_range_erase(KEPT_AT, FLASH_SECTOR_SIZE);
    flash_range_program(KEPT_AT, page, sizeof page);
    restore_interrupts(before);
}

int main(void) {
    stdio_init_all();
    printf("%s start, clk_sys %u kHz\n", watchdog_caused_reboot() ? "watchdog" : "first",
           (unsigned)frequency_count_khz(CLOCKS_FC0_SRC_VALUE_CLK_SYS));
    printf("kept %d\n", kept());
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
            printf("%d presses, %.3f V, %.4f C, memory %06x, crc %08x, %s, %.6f s\n", presses,
                   adc_read() * (3.3 / 4096), temperature(), memory(), checksum("123456789", 9),
                   nobody ? "nobody" : "somebody", time_us_64() / 1e6);
        else if (got == '#') {
            uint32_t from = time_us_32();
            keep(1234);
            printf("written in %u ms, kept %d\n", (unsigned)(time_us_32() - from + 500) / 1000, kept());
        } else if (got == '!')
            watchdog_reboot(0, 0, 10);
        sleep_ms(1);
    }
}
