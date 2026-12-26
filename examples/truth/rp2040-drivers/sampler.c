/* sampler.c - a logic analyser of one pin inside the chip. DS 2.5 and 3. */
#include "hal.h"
#include "try.h"

#define PIO0 0x50200000u
#define DMA(offset) REG(0x50000000u + 0x40 * CHANNEL + (offset))
/* Machine 2, and the first word of its program's memory that no driver has */
enum { MACHINE = 2, CODE = 17, CHANNEL = 3, DREQ = 4 + MACHINE, DMA_RESET = 2, BUSY = 1 << 24 };

static uint32_t samples[SAMPLES / 32];

void sampler_starts(uint32_t every) {
    if (REG(RESETS_RESET) & BIT(RESET_PIO0))
        block_on(RESET_PIO0);
    SET(RESETS_RESET) = BIT(DMA_RESET);
    block_on(DMA_RESET);
    CLEAR(PIO0) = BIT(MACHINE);
    REG(PIO0 + 0x48 + 4 * CODE) = 0x4001; /* in pins, 1 */
    REG(PIO0 + 0xc8 + 0x18 * MACHINE) = every << 16;
    REG(PIO0 + 0xcc + 0x18 * MACHINE) = CODE << 12 | CODE << 7;
    REG(PIO0 + 0xd0 + 0x18 * MACHINE) = 0;
    REG(PIO0 + 0xd0 + 0x18 * MACHINE) = BIT(31) | BIT(18) | BIT(16); /* eight words, the first sample lowest */
    REG(PIO0 + 0xdc + 0x18 * MACHINE) = BOARD_LIGHT << 15;
    REG(PIO0 + 0xd8 + 0x18 * MACHINE) = CODE; /* jmp */
    DMA(0) = PIO0 + 0x20 + 4 * MACHINE;
    DMA(4) = (uint32_t)samples;
    DMA(8) = COUNT(samples);
    DMA(12) = DREQ << 15 | CHANNEL << 11 | BIT(5) | 2 << 2 | 1;
    SET(PIO0) = BIT(MACHINE) | BIT(4 + MACHINE) | BIT(8 + MACHINE);
}

typedef struct {
    uint32_t count, least, most;
} range;
static void add(range *r, uint32_t value) {
    r->least = r->count && r->least < value ? r->least : value;
    r->most = r->most > value ? r->most : value;
    r->count++;
}
static void tell(const char *name, const char *count, const char *least, const char *most, range r) {
    say2(name, count, r.count);
    if (r.count) {
        say2(name, least, r.least);
        say2(name, most, r.most);
    }
}

void sampler_says(const char *name, uint32_t gap) {
    for (uint32_t began = hal_millis(); DMA(12) & BUSY;)
        if (hal_millis() - began > 1000) {
            say2(name, "_stuck", 1);
            break;
        }
    CLEAR(PIO0) = BIT(MACHINE);
    range high = {0}, low = {0}, gaps = {0};
    uint32_t level = samples[0] & 1, since = 0, edges = 0;
    for (uint32_t i = 1; i < SAMPLES; i++) {
        if (!(i % 32) && samples[i / 32] == (level ? ~0u : 0)) {
            i += 31;
            continue;
        }
        if ((samples[i / 32] >> i % 32 & 1) == level)
            continue;
        if (edges++) /* the first has begun before the samples */
            add(level ? &high : i - since >= gap ? &gaps : &low, i - since);
        level = !level;
        since = i;
    }
    tell(name, "_highs", "_high_least", "_high_most", high);
    tell(name, "_lows", "_low_least", "_low_most", low);
    if (gaps.count)
        tell(name, "_gaps", "_gap_least", "_gap_most", gaps);
}
