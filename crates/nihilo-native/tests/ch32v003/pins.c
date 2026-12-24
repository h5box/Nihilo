/* pins.c - GPIO, remapping and the detection of edges. RM chapters 7 and 6.4. */
#include "rig.h"

#include <stdio.h>

/* The pins of a port by bit, -1 where there is none. */
static const struct {
    char name;
    uint32_t port, clock, code; /* code: AFIO_EXTICR, RM 7.3.2.2 */
    int pins[8];
} ports[] = {
    {'A', PORT_A, ON_PORT_A, 0, {-1, PIN_PA1, PIN_PA2, -1, -1, -1, -1, -1}},
    {'C', PORT_C, ON_PORT_C, 2, {PIN_PC0, PIN_PC1, PIN_PC2, PIN_PC3, PIN_PC4, PIN_PC5, PIN_PC6, PIN_PC7}},
    {'D', PORT_D, ON_PORT_D, 3, {PIN_PD0, PIN_PD1, PIN_PD2, PIN_PD3, PIN_PD4, PIN_PD5, PIN_PD6, PIN_PD7}},
};

enum { SWCFG_OFF = 4 << 24 };

static void start(void) {
    rig_start(NULL);
    set(RCC_APB2PCENR, ON_APB2);
    set(AFIO_PCFR1, SWCFG_OFF); /* PD1 becomes an ordinary pin */
}

static void mode(int port, int bit, uint32_t value) {
    uint32_t reg = ports[port].port + CFGLR;
    set(reg, (get(reg) & ~(15u << 4 * bit)) | value << 4 * bit);
}

/* All pins but NRST, one after the other. */
static bool each(int *port, int *bit) {
    do {
        if (++*bit == 8) {
            *bit = 0;
            ++*port;
        }
    } while (*port < 3 && (ports[*port].pins[*bit] < 0 || ports[*port].pins[*bit] == PIN_PD7));
    return *port < 3;
}

/* RM table 7-5 and 7.3.1.1 */
TEST(modes) {
    start();
    for (int port = 0, bit = -1; each(&port, &bit);) {
        int pin = ports[port].pins[bit];
        uint32_t base = ports[port].port, one = BIT(bit);
        CHECK(bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == NH_Z);
        bench_wire(b, pin, NH_HIGH);
        CHECK(get(base + INDR) & one); /* floating input */
        mode(port, bit, 0);
        CHECK(!(get(base + INDR) & one)); /* RM 7.2.2: an analog input reads 0 */
        bench_wire(b, pin, NH_Z);
        mode(port, bit, 8);
        CHECK(bench_pulls(b, pin) == NH_LOW && !(get(base + INDR) & one));
        set(base + BSHR, one);
        CHECK(bench_pulls(b, pin) == NH_HIGH && (get(base + INDR) & one) && bench_drives(b, pin) == NH_Z);
        for (uint32_t speed = 1; speed < 4; speed++) {
            mode(port, bit, speed); /* push-pull */
            CHECK(bench_drives(b, pin) == NH_HIGH && bench_pulls(b, pin) == NH_Z && (get(base + INDR) & one));
            set(base + BCR, one);
            CHECK(bench_drives(b, pin) == NH_LOW && !(get(base + INDR) & one));
            mode(port, bit, 4 | speed); /* open drain */
            CHECK(bench_drives(b, pin) == NH_LOW);
            set(base + BSHR, one);
            CHECK(bench_drives(b, pin) == NH_Z);
            bench_wire(b, pin, NH_HIGH);
            CHECK(get(base + INDR) & one);
            bench_wire(b, pin, NH_LOW);
            CHECK(!(get(base + INDR) & one) && (get(base + OUTDR) & one));
            bench_wire(b, pin, NH_Z);
            mode(port, bit, 8 | speed); /* nobody drives a pin in alternate mode yet */
            if (pin != PIN_PD5)
                CHECK(bench_drives(b, pin) == NH_Z);
        }
        mode(port, bit, 4);
        set(base + BCR, one);
        CHECK(bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == NH_Z);
    }
}

/* RM 7.3.1.3 to 7.3.1.5 */
TEST(output_registers) {
    start();
    set(PORT_C + OUTDR, 0xffffff5a);
    CHECK(get(PORT_C + OUTDR) == 0x5a);
    set(PORT_C + BSHR, 0x00f0000f);
    CHECK(get(PORT_C + OUTDR) == 0x0f);
    set(PORT_C + BSHR, 0x00ff0081); /* setting wins */
    CHECK(get(PORT_C + OUTDR) == 0x81);
    set(PORT_C + BCR, 0x01);
    CHECK(get(PORT_C + OUTDR) == 0x80 && get(PORT_C + BSHR) == 0 && get(PORT_C + BCR) == 0);
}

/* What a pad does by RM tables 7-4 and 7-5 if no peripheral drives it, and what is seen of it. */
static void check_pad(int port, int bit, uint32_t mode, uint32_t out, uint32_t seen) {
    int pin = ports[port].pins[bit];
    nh_out level = out >> bit & 1 ? NH_HIGH : NH_LOW;
    bool puts_out = (mode & 3) && !(mode & 8), drains = mode & 4;
    CHECK(bench_drives(b, pin) == (!puts_out || (drains && level == NH_HIGH) ? NH_Z : level));
    CHECK(bench_pulls(b, pin) == (mode == 8 ? level : NH_Z));
    CHECK((seen >> bit & 1) == (mode && bench_level(b, pin)));
}

/* Modes, levels put out and levels from outside in any order. */
TEST(any_order) {
    static const uint8_t modes[] = {0, 4, 8, 1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15}; /* 12 is reserved */
    static const nh_out wires[] = {NH_Z, NH_LOW, NH_HIGH};
    uint32_t seed = 1, fields[3] = {0x44444444, 0x44444444, 0x44444444}, out[3] = {0};
    start();
    for (int i = 0; i < 4000; i++) {
        int port = (int)random_below(&seed, 3), bit = (int)random_below(&seed, 8), pin = ports[port].pins[bit];
        uint32_t base = ports[port].port, some = random_below(&seed, 256), others = random_below(&seed, 256);
        switch (random_below(&seed, 8)) {
        case 0:
            set(AFIO_PCFR1, SWCFG_OFF); /* has the chip look at all pads again */
            break;
        case 1:
            set(base + OUTDR, out[port] = some);
            break;
        case 2:
        case 3:
            set(base + BSHR, others << 16 | some);
            out[port] = (out[port] & ~others) | some;
            break;
        case 4:
        case 5:
            set(base + BCR, some);
            out[port] &= ~some;
            break;
        case 6:
            if (pin >= 0 && pin != PIN_PD7)
                bench_wire(b, pin, wires[some % 3]);
            break;
        default:
            if (pin == PIN_PD7)
                break;
            fields[port] = (fields[port] & ~(15u << 4 * bit)) | (uint32_t)modes[some % 15] << 4 * bit;
            set(base + CFGLR, fields[port]);
        }
        uint32_t seen[3] = {get(PORT_A + INDR), get(PORT_C + INDR), get(PORT_D + INDR)};
        for (port = 0, bit = -1; each(&port, &bit);)
            check_pad(port, bit, fields[port] >> 4 * bit & 15, out[port], seen[port]);
    }
}

/* RM 7.3.1.6 */
TEST(lock) {
    enum { LCKK = 1 << 16 };
    start();
    mode(1, 3, 3);
    mode(1, 4, 3);
    set(PORT_C + LCKR, LCKK | 8);
    set(PORT_C + LCKR, 8);
    set(PORT_C + LCKR, LCKK | 8);
    CHECK(get(PORT_C + LCKR) == 8);
    CHECK(get(PORT_C + LCKR) == (LCKK | 8));
    uint32_t before = get(PORT_C + CFGLR);
    set(PORT_C + CFGLR, 0x44444444);
    fault("PC3 is locked");
    CHECK(get(PORT_C + CFGLR) == ((before & 0xf000) | 0x44440444));
    /* Out of step it does not lock. */
    set(PORT_D + LCKR, LCKK | 8);
    set(PORT_D + LCKR, 4);
    set(PORT_D + LCKR, LCKK | 8);
    get(PORT_D + LCKR);
    CHECK(!(get(PORT_D + LCKR) & LCKK));
    set(PORT_D + LCKR, 0x100 | 8); /* GPIO_LCKK of WCH's header */
    fault("the key of the lock is bit 16");
    mode(2, 3, 3);
}

TEST(pins_with_a_task) {
    rig_start(NULL);
    set(RCC_APB2PCENR, ON_APB2);
    CHECK(bench_pulls(b, PIN_PD7) == NH_HIGH);
    mode(2, 7, 3);
    fault("PD7 is the reset pin");
    CHECK(bench_drives(b, PIN_PD7) == NH_Z);
    mode(2, 1, 3);
    fault("PD1 is the debug pin");
    CHECK(bench_drives(b, PIN_PD1) == NH_Z);
    set(AFIO_PCFR1, SWCFG_OFF);
    CHECK(bench_drives(b, PIN_PD1) == NH_LOW);
    mode(1, 0, 12);
    fault("PC0 is set to the reserved input mode");
}

/* ------------------------------------------------------------------- EXTI */

TEST(edges_raise_interrupts) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_APB2);
    set(AFIO_PCFR1, SWCFG_OFF);
    enable(V_EXTI);
    for (int port = 0, bit = -1; each(&port, &bit);) {
        int pin = ports[port].pins[bit];
        uint32_t one = BIT(bit);
        set(AFIO_EXTICR, ports[port].code << 2 * bit);
        CHECK(get(AFIO_EXTICR) == ports[port].code << 2 * bit);
        set(EXTI_INTENR, one);
        for (int edges = 0; edges < 4; edges++) {
            set(EXTI_RTENR, edges & 1 ? one : 0);
            set(EXTI_FTENR, edges & 2 ? one : 0);
            for (int high = 1; high >= 0; high--) {
                bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
                run_for(0);
                bool wanted = edges & (high ? 1 : 2);
                CHECK((entered() == V_EXTI) == wanted && get(EXTI_INTFR) == (wanted ? one : 0));
                if (!wanted)
                    continue;
                set(EXTI_INTFR, one);
                CHECK(get(EXTI_INTFR) == 0);
                mret();
                CHECK(entered() < 0);
            }
        }
        /* Another port with the same number does not count. */
        set(AFIO_EXTICR, ports[port == 1 ? 2 : 1].code << 2 * bit);
        set(EXTI_RTENR, one);
        bench_wire(b, pin, NH_HIGH);
        run_for(0);
        CHECK(get(EXTI_INTFR) == 0);
        bench_wire(b, pin, NH_Z);
        set(EXTI_RTENR, 0);
        set(EXTI_INTENR, 0);
    }
}

TEST(events_and_software) {
    enum { WFITOWFE = 1 << 3 };
    rig_play(0);
    set(RCC_APB2PCENR, ON_APB2);
    set(AFIO_EXTICR, 2 << 2 * 3); /* PC3 */
    set(EXTI_EVENR, BIT(3));
    set(EXTI_FTENR, BIT(3));
    bench_wire(b, PIN_PC3, NH_HIGH);
    set(PFIC_SCTLR, WFITOWFE);
    wfi();
    run_for(NH_MS);
    CHECK(cpu()->asleep);
    bench_wire(b, PIN_PC3, NH_LOW);
    run_for(0);
    CHECK(!cpu()->asleep && entered() < 0 && get(EXTI_INTFR) == 0);
    /* RM 6.5.1.5 */
    set(EXTI_SWIEVR, BIT(5));
    CHECK(get(EXTI_INTFR) == BIT(5));
    enable(V_EXTI);
    CHECK(entered() < 0);
    set(EXTI_INTENR, BIT(5));
    CHECK(entered() == V_EXTI);
}

/* ------------------------------------------------------------- remapping */

/* The sample uses PC1 and PC2 for I2C1, so the other mappings are only seen here. RM tables
 * 7-9 to 7-12, what an idle peripheral does to the pins: USART1 drives TX high. */
TEST(remapped_usart) {
    static const struct {
        uint32_t pcfr1;
        int port, bit;
    } list[] = {{0, 2, 5}, {1 << 2, 2, 0}, {1 << 21, 2, 6}, {1 << 21 | 1 << 2, 1, 0}};
    start();
    set(USART_BRR, 0x1a1);
    set(USART_CTLR1, 1 << 13 | 1 << 3); /* UE, TE */
    for (unsigned i = 0; i < 4; i++) {
        int pin = ports[list[i].port].pins[list[i].bit];
        mode(list[i].port, list[i].bit, 11);
        for (unsigned k = 0; k < 4; k++) {
            set(AFIO_PCFR1, SWCFG_OFF | list[k].pcfr1);
            CHECK(bench_drives(b, pin) == (k == i ? NH_HIGH : NH_Z));
        }
        mode(list[i].port, list[i].bit, 4);
    }
}

/* Every output of the timers in every mapping, RM tables 7-7 and 7-8. The timer forces one
 * output at a time active. */
TEST(remapped_timers) {
    static const char tim1[4][7][4] = {/* CH1 to CH4, CH1N to CH3N */
                                       {"D2", "A1", "C3", "C4", "D0", "A2", "D1"},
                                       {"C6", "C7", "C0", "D3", "C3", "C4", "D1"},
                                       {"D2", "A1", "C3", "C4", "D0", "A2", "D1"},
                                       {"C4", "C7", "C5", "D4", "C3", "D2", "C6"}};
    static const char tim2[4][4][4] = {
        {"D4", "D3", "C0", "D7"}, {"C5", "C2", "D2", "C1"}, {"C1", "D3", "C0", "D7"}, {"C1", "C7", "D6", "D5"}};
    start();
    set(RCC_APB1PCENR, ON_TIM2);
    set(PORT_A + CFGLR, 0xbbbbbbbb);
    set(PORT_C + CFGLR, 0xbbbbbbbb);
    set(PORT_D + CFGLR, 0x4bbbbbbb);
    for (uint32_t n = 0; n < 2; n++) {
        uint32_t base = n ? TIM2 : TIM1;
        set16(base + CHCTLR1, 0x5050); /* forced active */
        set16(base + CHCTLR2, 0x5050);
        set16(TIM1 + BDTR, n ? 0 : 0x8000);
        for (uint32_t map = 0; map < 4; map++) {
            set(AFIO_PCFR1, SWCFG_OFF | map << (n ? 8 : 6));
            for (int out = 0; out < (n ? 4 : 7); out++) {
                const char *want = n ? tim2[map][out] : tim1[map][out];
                set16(base + CCER, BIT(out < 4 ? 4 * out : 4 * (out - 4) + 2));
                for (int port = 0, bit = -1; each(&port, &bit);) {
                    bool here = want[0] == ports[port].name && want[1] == '0' + bit;
                    CHECK(bench_drives(b, ports[port].pins[bit]) == (here ? NH_HIGH : NH_Z));
                }
            }
        }
        set16(base + CCER, 0);
    }
}

TEST(two_for_one_pin) {
    start();
    /* TIM1_CH1 and TIM2_CH3 of the mapping 01 both go to PD2. */
    set(RCC_APB1PCENR, ON_TIM2);
    set(AFIO_PCFR1, SWCFG_OFF | 1 << 8);
    mode(2, 2, 11);
    set16(TIM1 + CCER, 1);
    set16(TIM1 + BDTR, 0x8000);
    set16(TIM2 + CCER, 1 << 8);
    fault("two peripherals drive PD2 at the same time");
}

int main(void) {
    RUN(modes);
    RUN(output_registers);
    RUN(any_order);
    RUN(lock);
    RUN(pins_with_a_task);
    RUN(edges_raise_interrupts);
    RUN(events_and_software);
    RUN(remapped_usart);
    RUN(remapped_timers);
    RUN(two_for_one_pin);
    puts("ok");
}
