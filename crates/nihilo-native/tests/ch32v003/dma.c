/* dma.c - the DMA controller: widths, priorities, flags, and every request of RM table 8-2.
 * RM chapter 8. */
#include "bus.h"

#include <stdio.h>
#include <string.h>

enum { EN = 1, TCIE = 2, HTIE = 4, TEIE = 8, FROM_MEMORY = 16, CIRC = 32, PINC = 64, MINC = 128, MEM2MEM = 1 << 14 };
enum { TCIF = 2, HTIF = 4, TEIF = 8 };
enum { SOURCE = 0x20000400, TARGET = 0x20000600 };
#define CYCLE (125 * NH_NS)       /* of HCLK after a reset */
#define PL(level) ((level) << 12) /* 0 to 3 */
#define PSIZE(code) ((uint32_t)(code) << 8)
#define MSIZE(code) ((uint32_t)(code) << 10)

static uint32_t flags_of(int channel) {
    return get(DMA_INTFR) >> (4 * (channel - 1)) & 15;
}

static void start(void) {
    rig_play(0);
    set(RCC_AHBPCENR, ON_SRAM | ON_DMA);
    set(RCC_APB2PCENR, ON_APB2);
    set(RCC_APB1PCENR, ON_APB1);
    for (uint32_t i = 0; i < 64; i++)
        set(SOURCE + 4 * i, 0x03020100 + 0x04040404 * i);
}

static void channel_on(int channel, uint32_t peripheral, uint32_t memory, uint32_t count, uint32_t cfgr) {
    set(DMA_PADDR(channel), peripheral);
    set(DMA_MADDR(channel), memory);
    set(DMA_CNTR(channel), count);
    set(DMA_CFGR(channel), cfgr | EN);
}

/* RM table 8-1, both ways, by a copy that the test makes itself */
TEST(widths) {
    for (uint32_t from = 0; from < 3; from++)
        for (uint32_t to = 0; to < 3; to++)
            for (int direction = 0; direction < 2; direction++) {
                start();
                uint8_t want[64];
                memset(want, 0xee, sizeof want);
                for (uint32_t i = 0; i < 16; i++)
                    set(TARGET + 4 * i, 0xeeeeeeee);
                for (uint32_t n = 0; n < 7; n++)
                    for (uint32_t byte = 0; byte < 1u << to; byte++)
                        want[(n << to) + byte] = byte < 1u << from ? (uint8_t)((n << from) + byte) : 0;
                if (direction)
                    channel_on(3, TARGET, SOURCE, 7, MEM2MEM | PINC | MINC | FROM_MEMORY | PSIZE(to) | MSIZE(from));
                else
                    channel_on(3, SOURCE, TARGET, 7, MEM2MEM | PINC | MINC | PSIZE(from) | MSIZE(to));
                run_for(100 * NH_US);
                for (uint32_t i = 0; i < 16; i++) {
                    uint32_t got = get(TARGET + 4 * i);
                    CHECK(!memcmp(&got, want + 4 * i, 4));
                }
                CHECK(get(DMA_CNTR(3)) == 0 && flags_of(3) == (1 | TCIF | HTIF));
                rig_end();
            }
}

/* RM 8.2.1, 3) and 4) */
TEST(flags_and_circles) {
    start();
    enable(V_DMA1 + 1);
    set16(TIM2 + ATRLR, 99);
    set16(TIM2 + DMAINTENR, 1 << 8); /* UDE: a request with every update */
    channel_on(2, SOURCE, TARGET, 4, CIRC | PINC | MINC | HTIE | TCIE);
    set16(TIM2 + CTLR1, 1);
    run_for(10 * CYCLE);
    for (int round = 0; round < 3; round++)
        for (uint32_t n = 1; n <= 4; n++) {
            uint32_t want = n == 2 ? 1 | HTIF : n == 4 ? 1 | TCIF : 0;
            run_for(100 * CYCLE);
            CHECK(flags_of(2) == want && (entered() == V_DMA1 + 1) == (want != 0));
            CHECK(get(DMA_CNTR(2)) == (n == 4 ? 4 : 4 - n));
            if (want) {
                set(DMA_INTFCR, want << 4);
                mret();
                CHECK(entered() < 0 && flags_of(2) == 0);
            }
        }
    /* Without CIRC it ends, and later requests change nothing. */
    set(DMA_CFGR(2), 0);
    channel_on(2, SOURCE, TARGET, 2, PINC | MINC);
    run_for(NH_MS);
    CHECK(flags_of(2) == (1 | HTIF | TCIF) && get(DMA_CNTR(2)) == 0);
    set(DMA_INTFCR, 1 << 4); /* RM 8.3.2: CGIF clears them all */
    CHECK(flags_of(2) == 0);
    run_for(NH_MS);
    CHECK(flags_of(2) == 0);
}

/* RM 8.2.1, 1): by PL, then the lower number first */
TEST(priorities) {
    static const struct {
        uint32_t level[3];
        int order[3];
    } list[] = {{{0, 0, 0}, {0, 1, 2}}, {{0, 1, 2}, {2, 1, 0}}, {{3, 0, 3}, {0, 2, 1}}, {{1, 2, 1}, {1, 0, 2}}};
    for (int i = 0; i < 4; i++) {
        start();
        /* A channel that keeps the others waiting until all are on */
        channel_on(7, SOURCE, TARGET + 0x100, 20, MEM2MEM | PL(3));
        for (int n = 0; n < 3; n++)
            channel_on(1 + n, SOURCE, TARGET, 5, MEM2MEM | PL(list[i].level[n]));
        int ended[3], next = 0;
        while (next < 3) {
            for (int n = 0; n < 3; n++) {
                bool known = false;
                for (int k = 0; k < next; k++)
                    known |= ended[k] == n;
                if (!known && (flags_of(1 + n) & TCIF))
                    ended[next++] = n;
            }
            run_for(CYCLE);
            CHECK(bench_now(b) < 20 * NH_MS);
        }
        for (int k = 0; k < 3; k++)
            CHECK(ended[k] == list[i].order[k]);
        rig_end();
    }
}

/* RM 8.2.1, 4): an access that nobody answers ends the channel. */
TEST(transfer_error) {
    start();
    enable(V_DMA1 + 4);
    channel_on(5, 0x30000000, TARGET, 3, MEM2MEM | TEIE);
    run_for(100 * NH_US);
    CHECK(flags_of(5) == (1 | TEIF) && entered() == V_DMA1 + 4);
    CHECK(!(get(DMA_CFGR(5)) & EN) && get(DMA_CNTR(5)) == 3);
    fault("");
}

TEST(rules) {
    start();
    channel_on(1, SOURCE, TARGET, 3, 0);
    set(DMA_CNTR(1), 5);
    fault("is written while it is enabled");
    CHECK(get(DMA_CNTR(1)) == 3);
    set(DMA_CFGR(1), EN | MINC);
    fault("is set up while it is enabled");
    set(DMA_CFGR(1), 0);
    channel_on(1, SOURCE + 1, TARGET, 3, PSIZE(1));
    fault("do not fit its widths");
    set(DMA_CFGR(1), 0);
    set(DMA_CFGR(1), PSIZE(3));
    fault("reserved width");
}

/* ----------------------------------------------------------- the requests */

/* RM table 8-2: the event of a timer that serves each channel, by software events */
TEST(requests_of_the_timers) {
    static const struct {
        int channel;
        uint32_t timer, event; /* as in SWEVGR and INTFR */
    } list[] = {{1, TIM2, 1 << 3}, {2, TIM1, 1 << 1}, {2, TIM2, 1},      {3, TIM1, 1 << 2},
                {4, TIM1, 1 << 4}, {4, TIM1, 1 << 6}, {4, TIM1, 1 << 5}, {5, TIM1, 1},
                {5, TIM2, 1 << 1}, {6, TIM1, 1 << 3}, {7, TIM2, 1 << 2}, {7, TIM2, 1 << 4}};
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        start();
        for (int channel = 1; channel <= 7; channel++)
            channel_on(channel, SOURCE + 4 * (uint32_t)channel, TARGET + 4 * (uint32_t)channel, 9, PSIZE(2) | MSIZE(2));
        set16(list[i].timer + SWEVGR, list[i].event);
        run_for(10 * NH_US);
        for (int channel = 1; channel <= 7; channel++)
            CHECK(get(DMA_CNTR(channel)) == 9); /* not enabled in DMAINTENR */
        set16(list[i].timer + INTFR, 0);
        set16(list[i].timer + DMAINTENR, list[i].event << 8);
        set16(list[i].timer + SWEVGR, list[i].event);
        run_for(10 * NH_US);
        for (int channel = 1; channel <= 7; channel++)
            CHECK(get(DMA_CNTR(channel)) == (channel == list[i].channel ? 8 : 9));
        CHECK(get(TARGET + 4 * (uint32_t)list[i].channel) == get(SOURCE + 4 * (uint32_t)list[i].channel));
        rig_end();
    }
}

/* A sequence of duties from memory: each update takes the next one. */
TEST(waveform_from_memory) {
    start();
    static const uint16_t duties[] = {10, 50, 90, 30};
    for (uint32_t i = 0; i < 4; i++)
        set16(TARGET + 2 * i, duties[i]);
    set(PORT_D + CFGLR, 0x444b4444); /* PD4, TIM2_CH1 */
    set16(TIM2 + ATRLR, 99);
    set16(TIM2 + CHCTLR1, 6 << 4 | 8);
    set16(TIM2 + CCER, 1);
    set16(TIM2 + SWEVGR, 1);
    set16(TIM2 + DMAINTENR, 1 << 8);
    channel_on(2, TIM2 + CH1CVR, TARGET, 4, CIRC | MINC | FROM_MEMORY | PSIZE(1) | MSIZE(1));
    set16(TIM2 + CTLR1, 1);
    nh_time begin = bench_now(b);
    run_for(1100 * CYCLE);
    /* Written after one update, a duty counts from the next one on. */
    for (int i = 0; i < 8; i++) {
        nh_time up = edge_of(PIN_PD4, true, begin + 150 * CYCLE, i), down = edge_of(PIN_PD4, false, up, 0);
        CHECK_TIME(up, begin + (nh_time)(200 + 100 * i) * CYCLE, 1);
        CHECK_TIME(down - up, duties[i % 4] * CYCLE, 1);
    }
}

TEST(converter) {
    enum { ON = 1 | 1 << 20 | 7 << 17, SWSTART = 1 << 22, DMA = 1 << 8, SCAN = 1 << 8 };
    start();
    static const int pins[] = {PIN_PA2, PIN_PA1, PIN_PC4, PIN_PD2};
    set(PORT_A + CFGLR, 0x44444004);
    set(PORT_C + CFGLR, 0x44404444);
    set(PORT_D + CFGLR, 0x44444044);
    for (int i = 0; i < 4; i++)
        bench_volts(b, pins[i], 3.3 * (i + 1) / 8);
    set(ADC_CTLR2, 1);
    run_for(10 * NH_US);
    set(ADC_CTLR2, 5);
    run_for(NH_MS);
    set(ADC_CTLR1, SCAN | 1 << 25);
    set(ADC_RSQR1, 3 << 20);
    set(ADC_RSQR3, 0 | 1 << 5 | 2 << 10 | 3 << 15);
    set(ADC_CTLR2, ON | DMA);
    channel_on(1, ADC_RDATAR, TARGET, 4, MINC | PSIZE(1) | MSIZE(1));
    set(ADC_CTLR2, ON | DMA | SWSTART);
    run_for(4 * 28 * CYCLE + 5 * CYCLE);
    CHECK(flags_of(1) & TCIF);
    for (uint32_t i = 0; i < 4; i++)
        CHECK(get16(TARGET + 2 * i) == 128 * (i + 1));
}

TEST(serial_port) {
    enum { DMAR = 1 << 6, DMAT = 1 << 7, TC = 1 << 6 };
    start();
    enable(V_DMA1 + 3);
    set(PORT_D + CFGLR, 0x44b44444);
    bench_wire(b, PIN_PD6, NH_HIGH);
    set(USART_BRR, 100);
    set(USART_CTLR3, DMAR | DMAT);
    channel_on(5, USART_DATAR, TARGET, 6, MINC);
    set(USART_CTLR1, 1 << 13 | 1 << 3 | 1 << 2);
    channel_on(4, USART_DATAR, SOURCE, 6, MINC | FROM_MEMORY | TCIE);
    /* What it sends comes back in on the other pin. */
    nh_time begin = bench_now(b);
    for (int i = 0; i < 7 * 100; i++) {
        bench_wire(b, PIN_PD6, bench_level(b, PIN_PD5) ? NH_HIGH : NH_LOW);
        run_for(NH_US + 250 * NH_NS);
    }
    CHECK(entered() == V_DMA1 + 3 && bench_now(b) - begin < NH_MS);
    CHECK((flags_of(5) & TCIF) && (get(USART_STATR) & TC));
    for (uint32_t i = 0; i < 6; i++)
        CHECK((get(TARGET + (i & ~3u)) >> 8 * (i & 3) & 0xff) == i);
}

/* RM 13.9 and 13.11.2, LAST */
TEST(i2c) {
    enum { DMAEN = 1 << 11, LAST = 1 << 12, PE = 1, START = 1 << 8, STOP = 1 << 9, ACK = 1 << 10, SWRST = 1 << 15 };
    start();
    bus_connect(PIN_PC2, PIN_PC1, 0);
    bus_target_at(0x44);
    for (int i = 0; i < 8; i++)
        target.gives[i] = (uint8_t)(0xf0 - 3 * i);
    set(PORT_C + CFGLR, 0x44444ff4);
    set16(I2C_CTLR1, SWRST); /* the wires were low when its clock came */
    set16(I2C_CTLR1, 0);
    set16(I2C_CTLR2, 8 | DMAEN);
    set16(I2C_CKCFGR, 40);
    set16(I2C_CTLR1, PE);
    nh_time from = bench_now(b);
    channel_on(6, I2C_DATAR, SOURCE, 5, MINC | FROM_MEMORY);
    set16(I2C_CTLR1, PE | START);
    run_for(20 * NH_US);
    CHECK(get16(I2C_STAR1) & 1);
    set16(I2C_DATAR, 0x88);
    run_for(100 * NH_US);
    CHECK(get16(I2C_STAR1) & 2);
    get16(I2C_STAR2);
    run_for(NH_MS);
    CHECK((flags_of(6) & TCIF) && (get16(I2C_STAR1) & 4));
    set16(I2C_CTLR1, PE | STOP);
    run_for(100 * NH_US);
    bus_saw(from, "S 88+ 00+ 01+ 02+ 03+ 04+ P");
    from = bench_now(b);
    set16(I2C_CTLR2, 8 | DMAEN | LAST);
    channel_on(7, I2C_DATAR, TARGET, 5, MINC);
    set16(I2C_CTLR1, PE | START | ACK);
    run_for(20 * NH_US);
    CHECK(get16(I2C_STAR1) & 1);
    set16(I2C_DATAR, 0x89);
    run_for(100 * NH_US);
    CHECK(get16(I2C_STAR1) & 2);
    get16(I2C_STAR2);
    for (int i = 0; !(flags_of(7) & TCIF); i++, run_for(NH_US))
        CHECK(i < 1000);
    set16(I2C_CTLR1, PE | STOP);
    run_for(100 * NH_US);
    bus_saw(from, "S 89+ f0+ ed+ ea+ e7+ e4- P");
    CHECK(get(TARGET) == 0xe7eaedf0);
}

/* A transfer costs one wake-up, and nothing to do costs none. */
TEST(wake_ups) {
    start();
    int before = rig_wakes();
    channel_on(1, SOURCE, TARGET, 10, 0);
    run_for(NH_S);
    CHECK(rig_wakes() == before);
    channel_on(2, SOURCE, TARGET, 10, MEM2MEM);
    run_for(NH_S);
    CHECK(rig_wakes() - before == 10);
}

int main(void) {
    RUN(widths);
    RUN(flags_and_circles);
    RUN(priorities);
    RUN(transfer_error);
    RUN(rules);
    RUN(requests_of_the_timers);
    RUN(waveform_from_memory);
    RUN(converter);
    RUN(serial_port);
    RUN(i2c);
    RUN(wake_ups);
    puts("ok");
}
