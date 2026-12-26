/* pwm.c - the slices of PWM: periods and edges to a cycle. DS 12.5. */
#include "rig.h"

enum { EN = 1, PH_CORRECT = 2, A_INV = 4, B_INV = 8, LEVEL = 1 << 4, RISE = 2 << 4 };

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(R_PINS | R_PWM);
}
static void out(uint32_t pin) {
    set(PADS_GPIO(pin), 0x40);
    set(IO_CTRL(pin), 4);
}

/* Cycles of clk_sys between the last edges of a pin: a whole period, and how long it was high */
static void look(int pin, double *period, double *high) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges);
    nh_time rise = 0, fall = 0, before = 0;
    for (int i = n - 1; i >= 0; i--) {
        if (edges[i].pin != pin)
            continue;
        if (!edges[i].high && !rise && !fall)
            fall = edges[i].at;
        else if (edges[i].high && fall && !rise)
            rise = edges[i].at;
        else if (edges[i].high && rise) {
            before = edges[i].at;
            break;
        }
    }
    CHECK(rise && fall && before);
    *period = (double)(rise - before) * (RIG_HERTZ * 1e-12);
    *high = (double)(fall - rise) * (RIG_HERTZ * 1e-12);
}

/* DS 12.5.2.1: a period has TOP + 1 steps, of which the output is high for CC. */
TEST(edge_aligned) {
    ready();
    out(4);
    out(5);
    set(PWM_TOP(2), 999);
    set(PWM_CC(2), 750 << 16 | 250);
    set(PWM_DIV(2), 16);
    set(PWM_CSR(2), EN);
    run_for(30 * NH_US); /* the first pulse begins between two cycles, with the write */
    double period, high;
    look(PIN_GPIO4, &period, &high);
    CHECK_NEAR(period, 1000, 0.1);
    CHECK_NEAR(high, 250, 0.1);
    look(PIN_GPIO5, &period, &high);
    CHECK_NEAR(period, 1000, 0.1);
    CHECK_NEAR(high, 750, 0.1);
    set(PWM_CSR(2), EN | A_INV);
    run_for(20 * NH_US);
    look(PIN_GPIO4, &period, &high);
    CHECK_NEAR(high, 750, 0.1);
    /* DS 12.5.2.1: 0 % and 100 % without a glitch */
    set(PWM_CSR(2), EN);
    set(PWM_CC(2), 1000);
    run_for(20 * NH_US);
    const bench_edge *edges;
    int n = bench_edges(b, &edges);
    run_for(NH_MS);
    CHECK(bench_edges(b, &edges) == n);
    CHECK(bench_drives(b, PIN_GPIO4) == NH_HIGH && bench_drives(b, PIN_GPIO5) == NH_LOW);
}

/* What is written while a slice stands counts from its first period on: a real RP2040 needed 1022 cycles from the start
 * to the end of a period of 1000. While it runs, the period under way is finished first (DS 12.5.2.6). */
TEST(takes_at_once_what_it_gets_while_it_stands) {
    ready();
    out(4);
    set(PWM_TOP(2), 999);
    set(PWM_CC(2), 250);
    set(PWM_CSR(2), EN);
    run_for(4 * NH_US);
    CHECK(get(PWM_INTR) == 0 && bench_drives(b, PIN_GPIO4) == NH_LOW);
    set(PWM_TOP(2), 1999);
    run_for(5 * NH_US);
    CHECK(get(PWM_INTR) == BIT(2));
    set(PWM_INTR, BIT(2));
    run_for(8 * NH_US);
    CHECK(get(PWM_INTR) == 0);
    run_for(9 * NH_US);
    CHECK(get(PWM_INTR) == BIT(2));
}

/* The first step comes with the first cycle, whatever the divider. A real RP2040 says that a period is over 14 cycles
 * after the start of a slice and the numbers here (pwm_first_wrap_ in
 * examples/truth/records/rp2040-exact-silicon-b2.txt).
 */
TEST(begins_with_a_step) {
    static const struct {
        uint32_t csr, div, top, cycles;
    } ways[] = {
        {EN, 16, 0, 1}, {EN, 16, 99, 100}, {EN, 40, 99, 248}, {EN, 1600, 99, 9901}, {EN | PH_CORRECT, 16, 99, 200}};
    for (int i = 0; i < 10; i++) {
        const uint32_t cycles = ways[i / 2].cycles;
        ready();
        set(PWM_DIV(2), ways[i / 2].div);
        set(PWM_TOP(2), ways[i / 2].top);
        if (i % 2) {
            set(PWM_CSR(2), ways[i / 2].csr & ~EN);
            set(PWM_INTR - 4, BIT(2)); /* the bits EN of all slices */
        } else {
            set(PWM_CSR(2), ways[i / 2].csr);
        }
        if (cycles > 10) {
            run_for((nh_time)((cycles - 2) * 1e12 / RIG_HERTZ));
            CHECK(get(PWM_INTR) == 0);
            run_for((nh_time)(4e12 / RIG_HERTZ));
        } else {
            run_for((nh_time)(4e12 / RIG_HERTZ));
        }
        CHECK(get(PWM_INTR) == BIT(2));
    }
}

/* From beyond TOP the counter goes on to 65535, and begins again. */
TEST(counts_on_beyond_top) {
    ready();
    set(PWM_TOP(2), 99);
    set(PWM_CTR(2), 65535 - RIG_HERTZ / 100000);
    set(PWM_CSR(2), EN);
    run_for(9 * NH_US);
    CHECK(get(PWM_INTR) == 0 && get(PWM_CTR(2)) > 65000);
    run_for(2 * NH_US);
    CHECK(get(PWM_INTR) == BIT(2) && get(PWM_CTR(2)) < 100);
    set(PWM_INTR, BIT(2));
    run_for(NH_US);
    CHECK(get(PWM_INTR) == BIT(2));
}

/* DS 12.5.2.3: twice as long, and centred */
TEST(phase_correct) {
    ready();
    out(6);
    out(7);
    set(PWM_TOP(3), 99);
    set(PWM_CC(3), 60 << 16 | 20);
    set(PWM_CTR(3), 0);
    set(PWM_CSR(3), EN | PH_CORRECT);
    run_for(1200 * NH_US);
    double period, high, other;
    look(PIN_GPIO6, &period, &high);
    CHECK_NEAR(period, 200, 0.1);
    CHECK_NEAR(high, 40, 0.1);
    look(PIN_GPIO7, &period, &other);
    CHECK_NEAR(other, 120, 0.1);
}

/* DS 12.5.2.6: 8 bits and 4 behind the point */
TEST(divides) {
    ready();
    out(0);
    set(PWM_TOP(0), 99);
    set(PWM_CC(0), 50);
    set(PWM_DIV(0), 2 << 4 | 8);
    set(PWM_CSR(0), EN);
    run_for(2 * NH_MS);
    double period, high;
    look(PIN_GPIO0, &period, &high);
    CHECK_NEAR(period, 250, 0.1);
    CHECK_NEAR(high, 125, 0.1);
}

/* DS 12.5.2.4 */
TEST(counts_edges_at_b) {
    ready();
    bench_wire(b, PIN_GPIO3, NH_LOW);
    out(3);
    set(PWM_CSR(1), EN | RISE);
    for (int i = 0; i < 7; i++) {
        bench_wire(b, PIN_GPIO3, NH_HIGH);
        run_for(NH_US);
        bench_wire(b, PIN_GPIO3, NH_LOW);
        run_for(NH_US);
    }
    CHECK(get(PWM_CTR(1)) == 7);
    set(PWM_CTR(1), 0);
    set(PWM_CSR(1), EN | LEVEL);
    bench_wire(b, PIN_GPIO3, NH_HIGH);
    run_for(10 * NH_US);
    bench_wire(b, PIN_GPIO3, NH_LOW);
    run_for(10 * NH_US);
    CHECK_NEAR(get(PWM_CTR(1)), RIG_HERTZ / 100000, 1);
}

TEST(interrupts) {
    ready();
    enable(IRQ_PWM);
    set(PWM_TOP(5), RIG_HERTZ / 10000 - 1);
    set(PWM_CSR(5), EN);
    run_for(600 * NH_US);
    set(PWM_INTR, BIT(5));
    set(PWM_IRQ0_INTE, BIT(5));
    set(PWM_CTR(5), 0);
    run_for(99 * NH_US);
    CHECK(entered() == NO_HANDLER);
    run_for(2 * NH_US);
    CHECK(entered() == IRQ_PWM);
    set(PWM_INTR, BIT(5));
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* DS 2.13.5 and 7.4: a watchdog resets the blocks together with the core, which must not find what they asked before.
 */
TEST(a_reset_takes_the_interrupt_back) {
    ready();
    set(PWM_IRQ0_INTE + 4, BIT(5)); /* INTF: the line is high until somebody ends it */
    CHECK(get(NVIC_PENDING(IRQ_PWM)) >> IRQ_PWM % 32 & 1);
    set(PSM_WDSEL, PSM_BUT_OSCILLATORS);
    on(WATCHDOG_CTRL, BIT(31));
    run_for(100 * NH_US);
    CHECK(!rig_runs());
    run_for(20 * NH_MS);
    CHECK(rig_runs());
    CHECK(get(WATCHDOG_REASON) == 2);
    CHECK(get(NVIC_PENDING(IRQ_PWM)) == 0);
}

int main(void) {
    RUN(edge_aligned);
    RUN(takes_at_once_what_it_gets_while_it_stands);
    RUN(begins_with_a_step);
    RUN(counts_on_beyond_top);
    RUN(phase_correct);
    RUN(divides);
    RUN(counts_edges_at_b);
    RUN(interrupts);
    RUN(a_reset_takes_the_interrupt_back);
    return verdict();
}
