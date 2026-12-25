/* The state machines of PIO by the driver of the SDK, with programs of its assembler. */
#include "hardware/pio.h"
#include "blocks.pio.h"
#include "hardware/clocks.h"
#include "hardware/dma.h"
#include "hardware/irq.h"
#include "hardware/sync.h"
#include "pico/stdlib.h"

#include <stdio.h>
#include <string.h>

#define SCK 4
#define SDI 5
#define SDO 6
#define CS 7
#define TONE 16
#define LAMP 17
#define WIRE 22

static float divider(float hertz) {
    return (float)clock_get_hz(clk_sys) / hertz;
}

/* A machine wherever one is free */
static uint claim(const pio_program_t *program, PIO *pio, uint *offset, uint pin, uint pins) {
    uint sm;
    if (!pio_claim_free_sm_and_add_program_for_gpio_range(program, pio, &sm, offset, pin, pins, true))
        panic("no machine is free");
    return sm;
}

static void lamp(uint32_t red, uint32_t green, uint32_t blue) {
    static uint8_t bytes[3];
    static int channel = -1;
    static PIO pio;
    static uint sm;
    if (channel < 0) {
        uint offset;
        sm = claim(&lamp_program, &pio, &offset, LAMP, 1);
        pio_sm_config c = lamp_program_get_default_config(offset);
        sm_config_set_sideset_pins(&c, LAMP);
        sm_config_set_out_shift(&c, false, true, 8);
        sm_config_set_fifo_join(&c, PIO_FIFO_JOIN_TX);
        sm_config_set_clkdiv(&c, divider(12 * 790e3f));
        pio_gpio_init(pio, LAMP);
        pio_sm_set_consecutive_pindirs(pio, sm, LAMP, 1, true);
        pio_sm_init(pio, sm, offset, &c);
        pio_sm_set_enabled(pio, sm, true);
        channel = dma_claim_unused_channel(true);
    }
    bytes[0] = (uint8_t)green, bytes[1] = (uint8_t)red, bytes[2] = (uint8_t)blue;
    dma_channel_config d = dma_channel_get_default_config((uint)channel);
    channel_config_set_transfer_data_size(&d, DMA_SIZE_8);
    channel_config_set_dreq(&d, pio_get_dreq(pio, sm, true));
    dma_channel_configure((uint)channel, &d, &pio->txf[sm], bytes, 3, true);
}

static PIO spi;
static uint spi_sm, spi_offset;
static void spi_begins(void) {
    uint sm = spi_sm = claim(&both_ways_program, &spi, &spi_offset, SCK, 3);
    pio_sm_config c = both_ways_program_get_default_config(spi_offset);
    sm_config_set_sideset_pins(&c, SCK);
    sm_config_set_out_pins(&c, SDI, 1);
    sm_config_set_in_pins(&c, SDO);
    sm_config_set_out_shift(&c, false, true, 8);
    sm_config_set_in_shift(&c, false, true, 8);
    sm_config_set_clkdiv(&c, divider(4 * 4e6f));
    pio_sm_set_pins_with_mask64(spi, sm, 0, 1ull << SCK | 1ull << SDI);
    pio_sm_set_pindirs_with_mask64(spi, sm, 1ull << SCK | 1ull << SDI, 1ull << SCK | 1ull << SDI | 1ull << SDO);
    pio_gpio_init(spi, SCK);
    pio_gpio_init(spi, SDI);
    pio_gpio_init(spi, SDO);
    gpio_init(CS);
    gpio_put(CS, true);
    gpio_set_dir(CS, GPIO_OUT);
    pio_sm_init(spi, sm, spi_offset, &c);
    pio_sm_set_enabled(spi, sm, true);
}
static void spi_moves(const uint8_t *out, uint8_t *in, uint n) {
    gpio_put(CS, false);
    sleep_us(1);
    for (uint i = 0; i < n; i++)
        *(io_rw_8 *)&spi->txf[spi_sm] = out[i];
    for (uint i = 0; i < n; i++)
        in[i] = (uint8_t)pio_sm_get_blocking(spi, spi_sm);
    sleep_us(1);
    gpio_put(CS, true);
    sleep_us(1);
}
/* A threshold of the converter for resistors: what is written comes back. */
static unsigned converter(void) {
    static const uint8_t writes[3] = {0x83, 0x5a, 0xa4}, reads[3] = {0x03};
    uint8_t in[3];
    spi_begins();
    spi_moves(writes, in, 3);
    spi_moves(reads, in, 3);
    pio_remove_program_and_unclaim_sm(&both_ways_program, spi, spi_sm, spi_offset);
    return (unsigned)in[1] << 8 | in[2];
}

/* One machine speaks and another one listens, on the same pad. */
static PIO ears;
static uint ear;
static char heard[64];
static volatile uint count, broken;
static void listens(void) {
    while (!pio_sm_is_rx_fifo_empty(ears, ear))
        heard[count++ % sizeof heard] = (char)(pio_sm_get(ears, ear) >> 24);
    if (pio_interrupt_get(ears, ear)) {
        pio_interrupt_clear(ears, ear);
        broken++;
    }
}
static void conversation(void) {
    static const char text[] = "Two machines talk to each other at 3 Mbaud.";
    PIO mouth;
    uint offset, sm = claim(&speaker_program, &mouth, &offset, WIRE, 1);
    pio_sm_config c = speaker_program_get_default_config(offset);
    sm_config_set_out_shift(&c, true, false, 32);
    sm_config_set_out_pins(&c, WIRE, 1);
    sm_config_set_sideset_pins(&c, WIRE);
    sm_config_set_fifo_join(&c, PIO_FIFO_JOIN_TX);
    sm_config_set_clkdiv(&c, divider(8 * 3e6f));
    pio_sm_set_pins_with_mask64(mouth, sm, 1ull << WIRE, 1ull << WIRE);
    pio_sm_set_pindirs_with_mask64(mouth, sm, 1ull << WIRE, 1ull << WIRE);
    pio_gpio_init(mouth, WIRE);
    pio_sm_init(mouth, sm, offset, &c);
    pio_sm_set_enabled(mouth, sm, true);

    ear = claim(&listener_program, &ears, &offset, WIRE, 1);
    c = listener_program_get_default_config(offset);
    sm_config_set_in_pins(&c, WIRE);
    sm_config_set_jmp_pin(&c, WIRE);
    sm_config_set_in_shift(&c, true, false, 32);
    sm_config_set_fifo_join(&c, PIO_FIFO_JOIN_RX);
    sm_config_set_clkdiv(&c, divider(8 * 3e6f));
    pio_sm_init(ears, ear, offset, &c);
    pio_set_irqn_source_enabled(ears, 0, pio_get_rx_fifo_not_empty_interrupt_source(ear), true);
    pio_set_irqn_source_enabled(ears, 0, (enum pio_interrupt_source)(pis_interrupt0 + ear), true);
    irq_set_exclusive_handler((uint)pio_get_irq_num(ears, 0), listens);
    irq_set_enabled((uint)pio_get_irq_num(ears, 0), true);
    pio_sm_set_enabled(ears, ear, true);

    for (const char *t = text; *t; t++)
        pio_sm_put_blocking(mouth, sm, (uint32_t)*t);
    while (count < strlen(text) && !broken)
        tight_loop_contents();
    /* A line that stays low is no character. */
    gpio_set_outover(WIRE, GPIO_OVERRIDE_LOW);
    sleep_us(20);
    gpio_set_outover(WIRE, GPIO_OVERRIDE_NORMAL);
    sleep_us(20);
    printf("heard %u \"%.*s\", broken %u\n", count, (int)count, heard, broken);
}

/* 1 MHz: two more cycles for each half, besides the count in the register */
static void tone(void) {
    PIO pio;
    uint offset, sm = claim(&tone_program, &pio, &offset, TONE, 1);
    pio_sm_config c = tone_program_get_default_config(offset);
    sm_config_set_sideset_pins(&c, TONE);
    pio_gpio_init(pio, TONE);
    pio_sm_set_consecutive_pindirs(pio, sm, TONE, 1, true);
    pio_sm_init(pio, sm, offset, &c);
    pio->rxf_putget[sm][1] = clock_get_hz(clk_sys) / 2000000 - 3;
    pio_sm_set_enabled(pio, sm, true);
}

int main(void) {
    stdio_init_all();
    lamp(200, 10, 3);
    tone();
    printf("converter %x\n", converter());
    conversation();
    sleep_ms(5);
    lamp(1, 2, 3);
    printf("done\n");
    for (;;)
        __wfi();
}
