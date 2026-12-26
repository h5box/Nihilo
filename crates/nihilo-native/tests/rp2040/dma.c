/* dma.c - how long the DMA takes from one memory to another. The numbers are those of a real chip:
 * dma_asleep_ in examples/truth/records/rp2040-exact-silicon-b2.txt, where the core slept meanwhile. */
#include "rig.h"

enum { DMA_ = 0x50000000, DONE = DMA_ + 0x400, TELLS = DMA_ + 0x404, R_DMA = 2 };
enum { BYTES = 0, HALVES = 1 << 2, WORDS = 2 << 2, READS_ON = 1 << 4, WRITES_ON = 1 << 5, BOTH = READS_ON | WRITES_ON };
enum { A = 0x20000100, B = 0x20001100, SRAM_4 = 0x20040000, APB = 0x4005800c, USB = 0x50100000, EN = 1 };
#define ALWAYS (0x3fu << 15)

static int cycles(uint32_t from, uint32_t to, uint32_t items, uint32_t ctrl) {
    set(DMA_ + 0, from);
    set(DMA_ + 4, to);
    set(DMA_ + 8, items);
    set(DMA_ + 0xc, ctrl | ALWAYS | EN);
    int n = 0;
    for (; !get(DONE) && n < 1000; n++)
        run_for(NH_S / RIG_HERTZ);
    set(DONE, 1);
    run_for(NH_US); /* here a register takes no time, and nothing may be under way */
    return n;
}

TEST(takes_what_a_real_one_takes) {
    static const struct {
        uint32_t from, to, items, ctrl;
        int cycles;
    } ways[] = {
        {A, B, 1, WORDS | BOTH, 16},        {A, B, 2, WORDS | BOTH, 17},
        {A, B, 16, WORDS | BOTH, 31},       {A, B, 64, WORDS | BOTH, 79},
        {A, B + 4, 64, WORDS | BOTH, 79},   {A, B + 8, 64, WORDS | BOTH, 110},
        {A, B + 12, 64, WORDS | BOTH, 79},  {A, B, 64, HALVES | BOTH, 79},
        {A, B, 64, BYTES | BOTH, 111},      {A, B + 4, 64, BYTES | BOTH, 109},
        {A, B + 8, 64, BYTES | BOTH, 79},   {SRAM_4, SRAM_4 + 0x800, 64, WORDS | BOTH, 141},
        {A, SRAM_4, 64, WORDS | BOTH, 79},  {SRAM_4, B, 64, WORDS | BOTH, 79},
        {A, APB, 1, WORDS | READS_ON, 16},  {A, APB, 2, WORDS | READS_ON, 20},
        {A, APB, 16, WORDS | READS_ON, 76}, {APB, B, 1, WORDS | WRITES_ON, 18},
        {APB, B, 2, WORDS | WRITES_ON, 21}, {APB, B, 16, WORDS | WRITES_ON, 63},
        {APB, APB, 16, WORDS, 122},         {A, USB, 16, WORDS | BOTH, 31},
        {USB, B, 16, WORDS | BOTH, 47},
    };
    rig_start();
    rig_fast();
    unreset(BIT(R_DMA) | BIT(24));
    set(TELLS, 1);
    /* What the core there does before and after is the same each time. */
    int beside = ways[0].cycles - cycles(A, B, 1, WORDS | BOTH);
    for (unsigned i = 0; i < sizeof ways / sizeof *ways; i++) {
        double took = cycles(ways[i].from, ways[i].to, ways[i].items, ways[i].ctrl) + beside;
        CHECK_NEAR(took, ways[i].cycles, 1.1);
    }
    /* Two channels at once: when the second is through */
    for (uint32_t n = 0; n < 2; n++) {
        set(DMA_ + 0x40 * n, A);
        set(DMA_ + 0x40 * n + 4, B);
        set(DMA_ + 0x40 * n + 8, 32);
        set(DMA_ + 0x40 * n + 0x10, WORDS | BOTH | ALWAYS | n << 11 | EN);
    }
    set(TELLS, 2);
    set(DMA_ + 0x430, 3);
    int n = 0;
    for (; !(get(DONE) & 2) && n < 1000; n++)
        run_for(NH_S / RIG_HERTZ);
    CHECK_NEAR(n + beside, 79, 1.1);
}

int main(void) {
    RUN(takes_what_a_real_one_takes);
    return verdict();
}
