/* i2s.c - hal_i2s.h for the ESP32-C3 (TRM chapter 29) with GDMA channel 0 (chapter 2).
 *
 * In each direction a ring of blocks goes round without end. Blocks are counted from the start; the DMA marks one
 * that it is done with by clearing its owner bit. The sender gives the clocks and the receiver hears them inside
 * the chip, so both are in step. */
#include "hal_i2s.h"
#include "irq.h"

enum {
    FRAMES = HAL_I2S_LATE / 2, /* in a block */
    BLOCKS = 8,
    BLOCK_BYTES = 8 * FRAMES,
    SOURCE_HERTZ = 160000000,
    BITS = 64,           /* in a frame */
    BCK_DIVIDER = 4,     /* clock of the sender to BCK */
    HEARING_DIVIDER = 2, /* the receiver needs 8 periods of its clock for one of BCK (TRM 29.6) */
    FASTEST = SOURCE_HERTZ / HEARING_DIVIDER / 8 / BITS,
};
_Static_assert((BLOCKS - 1) * FRAMES == HAL_I2S_WAIT + FRAMES, "one block is in use, another one is not full");

/* TRM 2.4.2 */
typedef struct descriptor {
    volatile uint32_t state;
    int32_t *buffer;
    struct descriptor *next;
} descriptor;

typedef struct {
    int32_t samples[BLOCKS][2 * FRAMES];
    descriptor chain[BLOCKS];
    volatile uint32_t done; /* blocks */
} ring;

static ring playing, recorded;
static uint32_t written, taken, lost; /* frames */

static void ring_begin(ring *r, uint32_t state) {
    r->done = 0;
    for (int i = 0; i < BLOCKS; i++) {
        for (int k = 0; k < 2 * FRAMES; k++)
            r->samples[i][k] = 0;
        r->chain[i] = (descriptor){state, r->samples[i], &r->chain[(i + 1) % BLOCKS]};
    }
}

static const uint32_t FULL = DMA_OWNER | DMA_EOF | BLOCK_BYTES << 12 | BLOCK_BYTES, EMPTY = DMA_OWNER | BLOCK_BYTES;

static void on_dma(void) {
    DMA_INT_CLR = DMA_INT_ST;
    for (descriptor *d; !((d = &playing.chain[playing.done % BLOCKS])->state & DMA_OWNER); playing.done++) {
        for (int k = 0; k < 2 * FRAMES; k++)
            d->buffer[k] = 0; /* silence, unless somebody writes something here before its turn comes again */
        d->state = FULL;
    }
    for (descriptor *d; !((d = &recorded.chain[recorded.done % BLOCKS])->state & DMA_OWNER); recorded.done++)
        d->state = EMPTY;
}

static uint32_t common(uint32_t a, uint32_t b) {
    while (b) {
        uint32_t rest = a % b;
        a = b;
        b = rest;
    }
    return a;
}

/* TRM 29.6: SOURCE_HERTZ / (n + b / a), where a has to fit into 9 bits. 0 if it does not. */
static uint32_t divider(uint32_t hertz, uint32_t *fraction) {
    enum { FOR_ONE = SOURCE_HERTZ / BITS / BCK_DIVIDER };
    uint32_t n = FOR_ONE / hertz, b = FOR_ONE % hertz, part = common(hertz, b), a = hertz / part;
    b /= part;
    if (n < 2 || n > 255 || a > 511)
        return 0;
    if (!b)
        *fraction = 1 << DIV_Y_SHIFT;
    else if (b <= a / 2)
        *fraction = (a / b - 1) << DIV_X_SHIFT | a % b << DIV_Y_SHIFT | b;
    else
        *fraction = DIV_YN1 | (a / (a - b) - 1) << DIV_X_SHIFT | a % (a - b) << DIV_Y_SHIFT | (a - b);
    return n;
}

int hal_i2s_init(hal_i2s bus, uint32_t hertz) {
    uint32_t fraction = 0, n = hertz && hertz <= FASTEST ? divider(hertz, &fraction) : 0;
    if (!n)
        return HAL_ERANGE;
    uint32_t before = hal_irq_off();
    hal_unit_on(PERIP_I2S);
    SYSTEM_PERIP_CLK_EN1 |= PERIP1_DMA;
    SYSTEM_PERIP_RST_EN1 |= PERIP1_DMA;
    SYSTEM_PERIP_RST_EN1 &= ~PERIP1_DMA;
    ring_begin(&playing, FULL);
    ring_begin(&recorded, EMPTY);
    written = taken = lost = 0;

    /* TRM 29.9 and 29.10. HALF_SAMPLE_BITS is one less than the bits, as everything else here: after a reset it is 15,
     * which only then is a slot of 16. */
    const uint32_t format = I2S_MSB_SHIFT | 31 << 24 | 31 << 18 | 31 << 13 | (BCK_DIVIDER - 1) << 7 | 31;
    I2S_TX_CLKM_DIV_CONF = fraction;
    I2S_TX_CLKM_CONF = I2S_CLK_EN | I2S_CLK_160M | I2S_CLK_ACTIVE | n;
    I2S_RX_CLKM_CONF = I2S_CLK_160M | I2S_CLK_ACTIVE | HEARING_DIVIDER;
    I2S_TX_CONF1 = I2S_TX_BCK_NO_DLY | format;
    I2S_RX_CONF1 = format;
    I2S_TX_TDM_CTRL = I2S_RX_TDM_CTRL = I2S_TWO_CHANNELS;
    I2S_RXEOF_NUM = 0xfff; /* longer than a block; it ends one only where a block ends anyhow */
    const uint32_t both = I2S_LEFT_ALIGN | I2S_PCM_BYPASS | I2S_TDM_EN;
    I2S_TX_CONF = both | I2S_SIG_LOOPBACK;
    I2S_RX_CONF = both | I2S_SLAVE_MOD;
    I2S_TX_CONF |= I2S_UPDATE | I2S_RESET | I2S_FIFO_RESET;
    I2S_RX_CONF |= I2S_UPDATE | I2S_RESET | I2S_FIFO_RESET;
    while ((I2S_TX_CONF | I2S_RX_CONF) & I2S_UPDATE) {
    }

    hal_pin_output(bus.bck, SIGNAL_I2SO_BCK);
    hal_pin_output(bus.ws, SIGNAL_I2SO_WS);
    if (bus.play != HAL_NO_PIN)
        hal_pin_output(bus.play, SIGNAL_I2S_SD);
    if (bus.record != HAL_NO_PIN)
        hal_pin_input(bus.record, SIGNAL_I2S_SD);

    DMA_OUT_CONF0 = DMA_OUT_AUTO_WRBACK | DMA_OUT_EOF_MODE;
    DMA_OUT_PERI_SEL = DMA_IN_PERI_SEL = DMA_PERI_I2S;
    DMA_INT_ENA = DMA_IN_DONE | DMA_OUT_DONE;
    hal_irq(IRQ_SOUND, SOURCE_DMA0, on_dma);
    __asm__ volatile("fence" : : : "memory");
    DMA_IN_LINK = (DMA_IN_LINK & ~DMA_LINK_ADDR) | DMA_IN_LINK_START | ((uint32_t)recorded.chain & DMA_LINK_ADDR);
    DMA_OUT_LINK = (DMA_OUT_LINK & ~DMA_LINK_ADDR) | DMA_OUT_LINK_START | ((uint32_t)playing.chain & DMA_LINK_ADDR);
    I2S_RX_CONF |= I2S_START;
    I2S_TX_CONF |= I2S_START;
    hal_irq_on(before);
    return HAL_OK;
}

static void copy(int32_t *to, const int32_t *from, size_t frames) {
    for (size_t i = 0; i < 2 * frames; i++)
        to[i] = from[i];
}

size_t hal_i2s_play(hal_i2s bus, const int32_t *frames, size_t n) {
    (void)bus;
    /* The block after `done` is with the DMA. */
    uint32_t done = playing.done, first = (done + 1) * FRAMES, room, end = (done + BLOCKS) * FRAMES;
    if ((int32_t)(written - first) < 0)
        written = first;
    room = end - written;
    n = n < room ? n : room;
    for (size_t left = n, part; left; left -= part, written += part, frames += 2 * part) {
        uint32_t at = written % (BLOCKS * FRAMES);
        part = BLOCKS * FRAMES - at;
        part = part < left ? part : left;
        copy(&playing.samples[0][0] + 2 * at, frames, part);
    }
    return n;
}

size_t hal_i2s_record(hal_i2s bus, int32_t *frames, size_t n) {
    (void)bus;
    uint32_t end = recorded.done * FRAMES;
    if (end - taken > (BLOCKS - 1) * FRAMES) {
        uint32_t oldest = end - (BLOCKS - 1) * FRAMES;
        lost += oldest - taken;
        taken = oldest;
    }
    uint32_t there = end - taken;
    n = n < there ? n : there;
    for (size_t left = n, part; left; left -= part, taken += part, frames += 2 * part) {
        uint32_t at = taken % (BLOCKS * FRAMES);
        part = BLOCKS * FRAMES - at;
        part = part < left ? part : left;
        copy(frames, &recorded.samples[0][0] + 2 * at, part);
    }
    return n;
}

uint32_t hal_i2s_lost(hal_i2s bus) {
    (void)bus;
    return lost;
}
