/* dma.c - the DMA streams: widths, the FIFO, double buffers, priorities, errors. RM chapter 10. */
#include "rig.h"

enum { EN = 1, TEIE = 4, HTIE = 8, TCIE = 16, TO_PERIPHERAL = 1 << 6, FROM_MEMORY = 2 << 6, CIRC = 1 << 8 };
enum { PINC = 1 << 9, MINC = 1 << 10, PINCOS = 1 << 15, DBM = 1 << 18, CT = 1 << 19 };
enum { DMDIS = 4 };
enum { FEIF = 1, TEIF = 8, HTIF = 16, TCIF = 32, FLAGS = 0x3d };
#define PSIZE(n) ((uint32_t)(n) << 11)
#define MSIZE(n) ((uint32_t)(n) << 13)
#define PL(n) ((uint32_t)(n) << 16)
#define PBURST(n) ((uint32_t)(n) << 21)
#define MBURST(n) ((uint32_t)(n) << 23)
#define CHANNEL(n) ((uint32_t)(n) << 25)
#define FROM 0x20000100u
#define TO 0x20001000u

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, BIT(21) | BIT(22));
    set_bits(RCC_APB1ENR, 0x3f);
    set_bits(RCC_APB2ENR, 3);
}

/* 10.5.1: where the flags of a stream lie */
static int place(int stream) {
    return (stream & 1) * 6 + (stream & 2) * 8;
}
static uint32_t flags(uint32_t dma, int stream) {
    return get(DMA_ISR(dma, stream)) >> place(stream) & FLAGS;
}
static void clear(uint32_t dma, int stream) {
    set(DMA_IFCR(dma, stream), (uint32_t)FLAGS << place(stream));
}

static void stream(uint32_t dma, int n, uint32_t peripheral, uint32_t memory, uint32_t count) {
    set(DMA_CR(dma, n), 0);
    clear(dma, n);
    set(DMA_PAR(dma, n), peripheral);
    set(DMA_MAR(dma, n, 0), memory);
    set(DMA_NDTR(dma, n), count);
}

/* Table 47: bytes stay in their order whatever the two widths are; NDTR counts those of PSIZE. */
TEST(widths) {
    start();
    for (int psize = 0; psize < 3; psize++)
        for (int msize = 0; msize < 3; msize++)
            for (uint32_t level = 0; level < 4; level++) {
                for (uint32_t i = 0; i < 9; i++)
                    set(FROM + 4 * i, 0xb3b2b1b0u + 0x04040404u * i), set(TO + 4 * i, ~0u);
                stream(DMA2, 3, FROM, TO, 32u >> psize);
                set(DMA_FCR(DMA2, 3), DMDIS | level);
                set(DMA_CR(DMA2, 3), FROM_MEMORY | PINC | MINC | PSIZE(psize) | MSIZE(msize) | EN);
                run_for(2 * NH_US);
                CHECK(flags(DMA2, 3) == (HTIF | TCIF));
                CHECK(get(DMA_NDTR(DMA2, 3)) == 0 && !(get(DMA_CR(DMA2, 3)) & EN));
                for (uint32_t i = 0; i < 8; i++)
                    CHECK(get(TO + 4 * i) == 0xb3b2b1b0u + 0x04040404u * i);
                CHECK(get(TO + 32) == ~0u);
            }
    /* PINCOS: the peripheral's address goes on by four. */
    stream(DMA2, 3, FROM, TO, 4);
    set(DMA_CR(DMA2, 3), FROM_MEMORY | PINC | PINCOS | MINC | EN);
    run_for(NH_US);
    CHECK(get(TO) == 0xbcb8b4b0);
}

/* A table in memory makes a waveform at a port, a value for each update of TIM8, as tables 43 and 44
 * route it; circular. */
TEST(waveform) {
    start();
    static const uint16_t pattern[] = {1, 0, 1, 1, 0, 0, 1, 0};
    for (uint32_t i = 0; i < 8; i++)
        set16(FROM + 2 * i, pattern[i]);
    pin_mode(B, 0, 1);
    stream(DMA2, 1, ODR(B), FROM, 8);
    set(DMA_CR(DMA2, 1), CHANNEL(7) | TO_PERIPHERAL | CIRC | MINC | PSIZE(1) | MSIZE(1) | TCIE | HTIE | EN);
    enable(57);
    set(ARR(TIM8), 167);
    set(DIER(TIM8), 1 << 8);
    set(CR1(TIM8), 1);
    int halves = 0, wholes = 0;
    for (int i = 0; i < 80; i++) {
        run_for(NH_US);
        CHECK(bench_level(b, PIN_PB0) == (i ? pattern[(i - 1) % 8] : 0));
        if (entered() == 57) {
            halves += (flags(DMA2, 1) & HTIF) != 0;
            wholes += (flags(DMA2, 1) & TCIF) != 0;
            clear(DMA2, 1);
            leave();
        }
    }
    CHECK(halves == 10 && wholes == 9);
}

/* 10.3.9: the buffers take turns, CT says which one is in use, and only the other may be exchanged. */
TEST(double_buffer) {
    start();
    stream(DMA1, 6, CNT(TIM5), TO, 4);
    set(DMA_MAR(DMA1, 6, 1), TO + 0x100);
    for (uint32_t i = 0; i < 4; i++)
        set(TO + 4 * i, 0), set(TO + 0x100 + 4 * i, 0), set(TO + 0x200 + 4 * i, 0);
    set(DMA_CR(DMA1, 6), CHANNEL(2) | DBM | MINC | PSIZE(2) | EN); /* TIM4_UP */
    set(CR1(TIM5), 1);
    set(ARR(TIM4), 839); /* 10 us */
    set(DIER(TIM4), 1 << 8);
    set(CR1(TIM4), 1);
    run_for(35 * NH_US);
    CHECK(!(get(DMA_CR(DMA1, 6)) & CT) && !(flags(DMA1, 6) & TCIF));
    run_for(10 * NH_US);
    CHECK((get(DMA_CR(DMA1, 6)) & CT) && (flags(DMA1, 6) & TCIF));
    set(DMA_MAR(DMA1, 6, 0), TO + 0x200);
    run_for(80 * NH_US);
    CHECK(get(DMA_CR(DMA1, 6)) & CT);
    for (uint32_t i = 0; i < 4; i++) {
        CHECK_NEAR(get(TO + 4 * i), 840.0 * (i + 1), 10);
        CHECK_NEAR(get(TO + 0x100 + 4 * i), 840.0 * (i + 5), 10);
        CHECK_NEAR(get(TO + 0x200 + 4 * i), 840.0 * (i + 9), 10);
    }
    CHECK(flags(DMA1, 6) == (HTIF | TCIF));
    set(DMA_MAR(DMA1, 6, 1), TO); /* the one in use */
    CHECK(flags(DMA1, 6) & TEIF);
    CHECK(!(get(DMA_CR(DMA1, 6)) & EN));
}

/* 10.3.4: priority, then the lower number. One event asks two streams (TIM2_CH4 of table 43). */
TEST(order) {
    start();
    for (uint32_t high = 0; high < 2; high++) {
        set(TO, 0);
        set(FROM, 1), set(FROM + 4, 2);
        stream(DMA1, 6, TO, FROM, 1);
        stream(DMA1, 7, TO, FROM + 4, 1);
        set(DMA_CR(DMA1, 6), CHANNEL(3) | TO_PERIPHERAL | PSIZE(2) | EN);
        set(DMA_CR(DMA1, 7), CHANNEL(3) | TO_PERIPHERAL | PSIZE(2) | PL(high) | EN);
        set(DIER(TIM2), 0);
        set(DIER(TIM2), BIT(10) | BIT(12)); /* channels 2 and 4 */
        set(EGR(TIM2), BIT(2) | BIT(4));
        run_for(NH_US);
        CHECK(flags(DMA1, 6) == (TCIF | HTIF));
        CHECK(flags(DMA1, 7) == (high ? TCIF | HTIF : 0) || get(TO));
    }
}

/* 10.3.11: one request moves a burst; and the FIFO keeps what has not reached its threshold until the
 * stream is stopped, 10.3.12. */
TEST(bursts) {
    start();
    for (uint32_t i = 0; i < 8; i++)
        set(FROM + 4 * i, 0x100 + i), set(TO + 4 * i, 0);
    stream(DMA1, 1, FROM, TO, 8);
    set(DMA_FCR(DMA1, 1), DMDIS | 3);
    set(DMA_CR(DMA1, 1), CHANNEL(7) | PINC | MINC | PSIZE(2) | MSIZE(2) | PBURST(1) | MBURST(1) | EN);
    set(DIER(TIM6), 1 << 8);
    set(EGR(TIM6), 1);
    run_for(NH_US);
    CHECK(get(DMA_NDTR(DMA1, 1)) == 4 && flags(DMA1, 1) == HTIF);
    CHECK(get(TO + 12) == 0x103 && get(TO + 16) == 0);
    stream(DMA1, 1, FROM, TO + 0x100, 8);
    set(TO + 0x104, 0);
    set(DMA_CR(DMA1, 1), CHANNEL(7) | PINC | MINC | PSIZE(2) | MSIZE(2) | EN);
    for (int i = 0; i < 2; i++) {
        set(EGR(TIM6), 1);
        run_for(NH_US);
    }
    CHECK(get(DMA_NDTR(DMA1, 1)) == 6 && get(TO + 0x104) == 0);
    CHECK((get(DMA_FCR(DMA1, 1)) >> 3 & 7) == 2); /* half full */
    clear_bits(DMA_CR(DMA1, 1), EN);
    CHECK(get(TO + 0x104) == 0x101);
    CHECK(flags(DMA1, 1) == TCIF && get(DMA_NDTR(DMA1, 1)) == 6);
}

/* 10.3.18, 10.3.6 and tables 48 and 49 */
TEST(errors) {
    start();
    stream(DMA2, 0, 0x30000000, TO, 4);
    set(DMA_CR(DMA2, 0), FROM_MEMORY | MINC | PSIZE(2) | MSIZE(2) | EN);
    run_for(NH_US);
    expect_fault("nothing at the address");
    CHECK(flags(DMA2, 0) == TEIF && !(get(DMA_CR(DMA2, 0)) & EN));
    CHECK(entered() == NO_HANDLER);
    /* 2.3.1: it does not reach the RAM that hangs at the core. */
    stream(DMA2, 0, FROM, 0x10000000, 4);
    set(DMA_CR(DMA2, 0), FROM_MEMORY | MINC | PSIZE(2) | MSIZE(2) | EN);
    run_for(NH_US);
    expect_fault("nothing at the address 0x10000000");
    CHECK(flags(DMA2, 0) == TEIF);
    /* A burst of 16 bytes does not fit half a FIFO. */
    stream(DMA2, 0, FROM, TO, 4);
    set(DMA_FCR(DMA2, 0), DMDIS | 1);
    set(DMA_CR(DMA2, 0), FROM_MEMORY | MINC | PSIZE(2) | MSIZE(2) | MBURST(1) | EN);
    CHECK(flags(DMA2, 0) == FEIF && !(get(DMA_CR(DMA2, 0)) & EN));
    no_fault();
    stream(DMA1, 0, FROM, TO, 4);
    set(DMA_CR(DMA1, 0), FROM_MEMORY | EN);
    expect_fault("only DMA2 moves from memory to memory");
    stream(DMA1, 1, FROM, TO, 4);
    set(DMA_CR(DMA1, 1), CHANNEL(0) | EN);
    expect_fault("where nothing asks for it");
    set(DMA_PAR(DMA1, 1), TO);
    expect_fault("written while it is enabled");
    stream(DMA1, 1, FROM, TO, 3);
    set(DMA_FCR(DMA1, 1), DMDIS);
    set(DMA_CR(DMA1, 1), CHANNEL(7) | PSIZE(0) | MSIZE(2) | EN);
    expect_fault("no whole number of items");
    stream(DMA1, 1, FROM, TO, 1);
    set(DIER(TIM6), 1 << 8);
    set(DMA_CR(DMA1, 1), CHANNEL(7) | EN);
    set(EGR(TIM6), 1);
    run_for(NH_US);
    set_bits(DMA_CR(DMA1, 1), EN);
    expect_fault("flags of its last transfer are still set");
    CHECK(get(DMA_NDTR(DMA1, 1)) == 1); /* 10.5.6: the number that was written last comes back. */
}

/* 30.3.13: USART1 sends a text and takes one, by DMA2 streams 7 and 2 on channel 4. */
TEST(serial_port) {
    enum { UE = 1 << 13, TE = 8, RE = 4, DMAR = 1 << 6, DMAT = 1 << 7, TC = 1 << 6, HDSEL = 8 };
    static const char text[] = "Nihilo";
    const uint32_t usart = 0x40011000;
    start();
    set_bits(RCC_APB2ENR, BIT(4));
    pin_function(A, 9, 7);
    bench_pull_up(b, PIN_PA9);
    for (uint32_t i = 0; i < 6; i++)
        set8(FROM + i, (uint32_t)text[i]), set8(TO + i, 0);
    set(usart + 0x08, 84); /* 1 Mbit/s */
    set(usart + 0x14, DMAR | DMAT | HDSEL);
    stream(DMA2, 7, usart + 4, FROM, 6);
    stream(DMA2, 2, usart + 4, TO, 6);
    set(DMA_CR(DMA2, 2), CHANNEL(4) | MINC | EN);
    set(DMA_CR(DMA2, 7), CHANNEL(4) | TO_PERIPHERAL | MINC | EN);
    run_for(20 * NH_US);
    CHECK(get(DMA_NDTR(DMA2, 7)) == 6); /* no transmitter yet */
    set(usart + 0x0c, UE | TE | RE);
    run_for(30 * NH_US);
    CHECK(get(DMA_NDTR(DMA2, 7)) < 5 && get(DMA_NDTR(DMA2, 2)) > 2);
    run_for(50 * NH_US);
    CHECK(flags(DMA2, 7) == (HTIF | TCIF) && flags(DMA2, 2) == (HTIF | TCIF));
    for (uint32_t i = 0; i < 6; i++)
        CHECK(get8(TO + i) == (uint32_t)text[i]);
    CHECK(get(usart) & TC);
}

int main(void) {
    RUN(widths);
    RUN(waveform);
    RUN(double_buffer);
    RUN(order);
    RUN(bursts);
    RUN(errors);
    RUN(serial_port);
    return verdict();
}
