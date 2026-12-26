/* dma.c - the DMA controllers and the multiplexer in front of them. RM chapters 12 and 13. */
#include "rig.h"

#include <string.h>

enum { EN = 1, TCIE = 2, HTIE = 4, DIR = 16, CIRC = 32, PINC = 64, MINC = 128, MEM2MEM = 1 << 14 };
enum { GIF = 1, TCIF = 2, HTIF = 4, TEIF = 8 };
#define PSIZE(n) ((uint32_t)(n) << 8)
#define MSIZE(n) ((uint32_t)(n) << 10)
#define FROM 0x20000100u
#define TO 0x20001000u
enum { TIM6_UP = 8, TIM2_CH1 = 56, TIM2_UP = 60 };

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 7);
    set_bits(RCC_APB1ENR, 0x11);
}

static void channel(uint32_t dma, int n, uint32_t request, uint32_t peripheral, uint32_t memory, uint32_t count) {
    set(CCR_(dma, n), 0);
    set(DMAMUX((dma == DMA2 ? DMA2_MUX : 0) + n - 1), request);
    set(CPAR(dma, n), peripheral);
    set(CMAR(dma, n), memory);
    set(CNDTR(dma, n), count);
}

/* 12.4.5 and the cases of table 87, little endian */
TEST(widths) {
    start();
    for (int psize = 0; psize < 3; psize++)
        for (int msize = 0; msize < 3; msize++) {
            for (uint32_t i = 0; i < 4; i++)
                set(FROM + 4 * i, 0xb3b2b1b0u + 0x04040404u * i), set(TO + 4 * i, ~0u);
            channel(DMA1, 3, 0, FROM, TO, 4);
            set(CCR_(DMA1, 3), MEM2MEM | PINC | MINC | PSIZE(psize) | MSIZE(msize) | EN);
            run_for(NH_US);
            CHECK(get(DMA_ISR(DMA1)) == (GIF | TCIF | HTIF) << 8);
            CHECK(get(CNDTR(DMA1, 3)) == 0);
            for (uint32_t i = 0; i < 4; i++) {
                uint32_t want = 0;
                for (uint32_t k = 0; k < 1u << msize; k++)
                    want |= (k < 1u << psize ? 0xb0 + (i << psize) + k : 0) << 8 * k;
                uint32_t at = TO + (i << msize);
                CHECK((msize == 0 ? get8(at) : msize == 1 ? get16(at) : get(at)) == want);
            }
            set(DMA_IFCR(DMA1), GIF << 8);
            CHECK(get(DMA_ISR(DMA1)) == 0);
        }
}

/* A table in memory makes a waveform at a port, a value for each update of TIM6; circular. */
TEST(waveform) {
    start();
    static const uint16_t pattern[] = {1, 0, 1, 1, 0, 0, 1, 0};
    for (uint32_t i = 0; i < 8; i++)
        set16(FROM + 2 * i, pattern[i]);
    pin_mode(B, 0, 1);
    channel(DMA2, 6, TIM6_UP, ODR(B), FROM, 8);
    set(CCR_(DMA2, 6), DIR | CIRC | MINC | PSIZE(2) | MSIZE(1) | TCIE | HTIE | EN);
    enable(97); /* DMA2_CH6 lies apart, RM table 100. */
    set(ARR(TIM6), 169);
    set(DIER(TIM6), 1 << 8);
    set(CR1(TIM6), 1);
    int halves = 0, wholes = 0;
    for (int i = 0; i < 80; i++) {
        run_for(NH_US);
        CHECK(bench_level(b, PIN_PB0) == (i ? pattern[(i - 1) % 8] : 0));
        if (entered() == 97) {
            uint32_t flags = get(DMA_ISR(DMA2)) >> 20;
            halves += (flags & HTIF) != 0;
            wholes += (flags & TCIF) != 0;
            set(DMA_IFCR(DMA2), (flags & 15) << 20);
            leave();
        }
    }
    CHECK(halves == 10 && wholes == 9);
}

/* 12.4.4: priority, then the lower number. Each update asks both channels; here through two requests. */
TEST(order) {
    start();
    set_bits(RCC_APB1ENR, 1);
    for (int high = 0; high < 2; high++) {
        set(TO, 0);
        set(FROM, 1), set(FROM + 4, 2);
        channel(DMA1, 1, TIM2_CH1, TO, FROM, 1);
        channel(DMA1, 2, TIM2_UP, TO, FROM + 4, 1);
        set(CCR_(DMA1, 1), DIR | PSIZE(2) | MSIZE(2) | EN);
        set(CCR_(DMA1, 2), DIR | PSIZE(2) | MSIZE(2) | (uint32_t)high << 12 | EN);
        set(CCMR(TIM2, 1), 0);
        set(DIER(TIM2), 3 << 8);
        set(EGR(TIM2), 3);
        run_for(NH_US);
        CHECK(get(TO) == (high ? 1 : 2)); /* the last one stays */
    }
}

/* 12.4.7 */
TEST(errors) {
    start();
    channel(DMA1, 1, 0, 0x30000000, TO, 4);
    set(CCR_(DMA1, 1), MEM2MEM | MINC | PSIZE(2) | MSIZE(2) | EN);
    run_for(NH_US);
    CHECK(get(DMA_ISR(DMA1)) == (GIF | TEIF));
    CHECK(!(get(CCR_(DMA1, 1)) & EN) && get(CNDTR(DMA1, 1)) == 4);
    CHECK(entered() == NO_HANDLER);
    no_fault();
    set(CPAR(DMA1, 1), FROM);
    set(CCR_(DMA1, 1), PSIZE(2) | MSIZE(2) | EN);
    expect_fault("DMAMUX selects no request");
    set(CMAR(DMA1, 1), FROM);
    expect_fault("written while it is enabled");
    set(DMAMUX(2), 1 << 16);
    expect_fault("synchronizing DMA requests");
}

/* 13.4.4: the event after each request that EGE asks for goes to inputs that synchronize or generate, and nowhere if
 * nothing does. */
TEST(events_for_nobody) {
    start();
    set(DMAMUX(2), 1 << 9 | 24);
    CHECK(get(DMAMUX(2)) == (1 << 9 | 24));
    no_fault();
}

int main(void) {
    RUN(widths);
    RUN(waveform);
    RUN(order);
    RUN(errors);
    RUN(events_for_nobody);
    return verdict();
}
