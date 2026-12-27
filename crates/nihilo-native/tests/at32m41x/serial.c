/* serial.c - USART1 and USART2 with what they send looped back outside, by hand and by DMA. RM chapters 12 and 9. */
#include "rig.h"

#define USART1 0x40011000u
#define USART2 0x40004400u
enum { STS = 0, DT = 4, BAUDR = 8, UCTRL1 = 0xc, UCTRL2 = 0x10, UCTRL3 = 0x14 };
enum { PERR = 1, IDLEF = 16, RDBF = 32, TDC = 64, TDBE = 128 };
enum { REN = 4, TEN = 8, RDBFIEN = 32, PEN = 1 << 10, DBN0 = 1 << 12, UEN = 1 << 13, DBN1 = 1 << 28 };
enum { DMAREN = 64, DMATEN = 128 };
enum { IRQ_USART1 = 37, IRQ_USART2 = 38, IRQ_DMA1_CHANNEL3 = 13 };

static int out, in;
static nh_time falls[64];
static int count;

static void echo(int pin, bool high) {
    if (pin != out)
        return;
    bench_wire(b, in, high ? NH_HIGH : NH_LOW);
    if (!high && count < 64)
        falls[count++] = bench_now(b);
}

static void open(uint32_t port, uint32_t ctrl1, uint32_t ctrl3, uint32_t div) {
    rig_start();
    rig_fast();
    count = 0;
    bool first = port == USART1;
    out = first ? PIN_PA9 : PIN_PA2, in = first ? PIN_PA10 : PIN_PA3;
    bench_wire(b, in, NH_HIGH);
    watch(echo);
    if (first)
        set_bits(CRM_APB2EN, BIT(4));
    else
        set_bits(CRM_APB1EN, BIT(17));
    pin_function(A, first ? 9 : 2, 7);
    pin_function(A, first ? 10 : 3, 7);
    CHECK(get(port + STS) == (TDBE | TDC)); /* RM table 12-6 */
    set(port + BAUDR, div);
    set(port + UCTRL3, ctrl3);
    set(port + UCTRL1, ctrl1 | UEN | TEN | REN);
}

static uint32_t passes(uint32_t port, uint32_t word) {
    set(port + DT, word);
    CHECK(wait_bits(port + STS, RDBF, RDBF, 100 * NH_US));
    return get(port + DT);
}

/* RM 12.12.4: 7, 8 or 9 bits of which the last may be the parity. The start bit of the second character comes as many
 * bits after the first as the frame has; BAUDR counts clocks of the bus (RM 12.7). */
TEST(frames) {
    static const struct {
        uint32_t ctrl1, mask;
        int bits;
    } kinds[] = {{DBN1, 0x7f, 7},       {0, 0xff, 8},   {DBN0, 0x1ff, 9},
                 {DBN1 | PEN, 0x3f, 7}, {PEN, 0x7f, 8}, {DBN0 | PEN, 0xff, 9}};
    for (int k = 0; k < 6; k++)
        for (int p = 0; p < 2; p++) {
            uint32_t port = p ? USART2 : USART1;
            open(port, kinds[k].ctrl1, 0, 180);
            uint32_t top = kinds[k].ctrl1 & PEN ? BIT(kinds[k].bits - 1) : 0;
            CHECK((passes(port, 0x155) & ~top) == (0x155 & kinds[k].mask));
            CHECK((passes(port, 0x1ff) & ~top) == kinds[k].mask);
            count = 0;
            run_for(20 * NH_US);
            set(port + DT, 0x1ff & kinds[k].mask); /* only its start bit falls, and a parity bit that is 0 */
            set(port + DT, 0x1ff & kinds[k].mask);
            run_for(40 * NH_US);
            bool parity_falls = (kinds[k].ctrl1 & PEN) && __builtin_popcount(kinds[k].mask) % 2 == 0;
            CHECK(count == (parity_falls ? 4 : 2));
            CHECK_NEAR((double)(falls[parity_falls ? 2 : 1] - falls[0]), (kinds[k].bits + 2) * 1e6, 200);
            CHECK(!(get(port + STS) & PERR));
            rig_end();
        }
}

TEST(interrupts) {
    open(USART2, RDBFIEN, 0, 180);
    enable(IRQ_USART2);
    set(USART2 + DT, 0x5a);
    run_for(30 * NH_US);
    CHECK(entered() == IRQ_USART2);
    CHECK(get(USART2 + DT) == 0x5a);
    leave();
    open(USART1, RDBFIEN, 0, 180);
    enable(IRQ_USART1);
    set(USART1 + DT, 0xa5);
    run_for(30 * NH_US);
    CHECK(entered() == IRQ_USART1);
    get(USART1 + DT);
    leave();
}

/* Requests 24 to 27 of RM table 9-3 */
TEST(by_dma) {
    enum { MINCM = 128, DTD = 16, FDTIEN = 2 };
    for (uint32_t p = 0; p < 2; p++) {
        uint32_t port = p ? USART2 : USART1, from = 0x20000100, to = 0x20000200;
        open(port, 0, DMAREN | DMATEN, 180);
        for (uint32_t i = 0; i < 16; i++)
            set8(from + i, 0x30 + 5 * i);
        enable(IRQ_DMA1_CHANNEL3);
        channel(3, 24 + 2 * p, port + DT, to, 16, MINCM | FDTIEN);
        channel(5, 25 + 2 * p, port + DT, from, 16, MINCM | DTD);
        run_for(200 * NH_US);
        CHECK(entered() == IRQ_DMA1_CHANNEL3);
        CHECK((get(DMA_STS) >> 8 & 15) == 7 && (get(DMA_STS) >> 16 & 2));
        for (uint32_t i = 0; i < 16; i++)
            CHECK(get8(to + i) == 0x30 + 5 * i);
        set(DMA_CLR, 1 << 8);
        CHECK(!(get(DMA_STS) >> 8 & 15));
        leave();
        rig_end();
    }
}

/* RM 9.5.7: the multiplexer needs TBL_SEL. */
TEST(refusals) {
    open(USART1, 0, 0, 180);
    channel(1, 24, USART1 + DT, 0x20000100, 1, 0);
    set(DMA_CTRL(1), 0);
    set(DMA_MUXSEL, 0);
    set(DMA_CTRL(1), 1);
    expect_fault("DMAMUX selects no request");
    set(USART1 + UCTRL2, BIT(15));
    expect_fault("swapped pins");
    set(USART1 + UCTRL2, 0);
    set(USART1 + UCTRL3, BIT(14));
    expect_fault("RS485");
}

int main(void) {
    RUN(frames);
    RUN(interrupts);
    RUN(by_dma);
    RUN(refusals);
    return verdict();
}
