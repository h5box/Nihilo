/* lptim.c - the low-power timer LPTIM1: when its flags come, and what its output starts. RM chapter 33. */
#include "rig.h"

#define LPTIM1 0x40007c00u
#define LP_ISR (LPTIM1 + 0x00)
#define LP_ICR (LPTIM1 + 0x04)
#define LP_IER (LPTIM1 + 0x08)
#define LP_CFGR (LPTIM1 + 0x0c)
#define LP_CR (LPTIM1 + 0x10)
#define LP_CMP (LPTIM1 + 0x14)
#define LP_ARR (LPTIM1 + 0x18)
#define LP_CNT (LPTIM1 + 0x1c)
#define DIVIDED(n) ((uint32_t)(n) << 9) /* by 2^n */
enum { CMPM = 1, ARRM = 2, CMPOK = 8, ARROK = 16, WAVPOL = 1 << 21, PRELOAD = 1 << 22 };
enum { ENABLE = 1, SNGSTRT = 2, CNTSTRT = 4 };
enum { ADRDY = 1, EOC = 4, ADEN = 1, ADSTART = 4, RISES = 1 << 10, FALLS = 2 << 10 };
#define LPTIM_OUT (29u << 5)
#define ADVREGEN BIT(28)
#define ADCAL BIT(31)
#define LPTIM1_IRQ 49
#define CLOCK (1e6 / 170) /* ps, of PCLK1 */

static void limits(uint32_t cmp, uint32_t arr) {
    set(LP_CMP, cmp);
    set(LP_ARR, arr);
    CHECK(wait_bits(LP_ISR, CMPOK | ARROK, CMPOK | ARROK, NH_US));
    set(LP_ICR, CMPOK | ARROK);
}

static void start(uint32_t cfgr, uint32_t ier) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB1ENR, BIT(31));
    set(LP_CFGR, cfgr);
    set(LP_IER, ier);
    set(LP_CR, ENABLE);
}

/* The flag comes so many picoseconds after `from`, give or take `near`. */
static void comes(uint32_t addr, uint32_t flag, nh_time from, double after, double near) {
    run_to(from + (nh_time)(after - near));
    CHECK(!(get(addr) & flag));
    run_to(from + (nh_time)(after + near));
    CHECK(get(addr) & flag);
}

TEST(resets) {
    start(0, 0);
    CHECK(get(LP_ISR) == 0 && get(LP_IER) == 0 && get(LP_CFGR) == 0 && get(LP_CR) == ENABLE);
    CHECK(get(LP_CMP) == 0 && get(LP_ARR) == 1 && get(LP_CNT) == 0);
}

/* RM 33.4.6: a start takes 3 clocks before PRESC. Then the flags come with the counter's values, and one-shot ends. */
TEST(one_shot) {
    start(DIVIDED(3), 0);
    limits(100, 300);
    nh_time from = bench_now(b);
    set(LP_CR, ENABLE | SNGSTRT);
    CHECK(get(LP_CR) == ENABLE); /* cleared by hardware */
    comes(LP_ISR, CMPM, from, (3 + 8 * 100) * CLOCK, 2 * CLOCK);
    CHECK(get(LP_CNT) == 100 && !(get(LP_ISR) & ARRM));
    comes(LP_ISR, ARRM, from, (3 + 8 * 300) * CLOCK, 2 * CLOCK);
    set(LP_ICR, CMPM | ARRM);
    run_for(100 * NH_US);
    CHECK(get(LP_ISR) == 0 && get(LP_CNT) == 0);
    set(LP_CR, ENABLE | SNGSTRT);
    CHECK(wait_bits(LP_ISR, ARRM, ARRM, 20 * NH_US));
}

/* It goes from 0 to ARR, so ARR + 1 clocks, until SNGSTRT lets it end. */
TEST(goes_on) {
    start(0, ARRM);
    limits(10, 1699);
    enable(LPTIM1_IRQ);
    nh_time from = bench_now(b);
    set(LP_CR, ENABLE | CNTSTRT);
    for (int i = 0; i < 5; i++) {
        run_to(from + (nh_time)((3 + 1700 * i + 1699) * CLOCK) - 20 * NH_NS);
        CHECK(entered() == NO_HANDLER);
        run_for(40 * NH_NS);
        CHECK(entered() == LPTIM1_IRQ);
        set(LP_ICR, ARRM);
        leave();
    }
    set(LP_CR, ENABLE | SNGSTRT);
    run_for(11 * NH_US);
    CHECK(entered() == LPTIM1_IRQ);
    set(LP_ICR, ARRM);
    leave();
    run_for(50 * NH_US);
    CHECK(entered() == NO_HANDLER && get(LP_CNT) == 0);
}

/* RM 33.4.10: a new limit counts at once, or with PRELOAD from the next period on. */
TEST(new_limits) {
    for (int preload = 0; preload < 2; preload++) {
        start(preload ? PRELOAD : 0, 0);
        limits(10, 1699);
        set(LP_CR, ENABLE | CNTSTRT);
        run_for(NH_US);
        limits(10, 849);
        set(LP_ICR, ARRM);
        run_for(5 * NH_US);
        CHECK(!!(get(LP_ISR) & ARRM) == !preload);
        run_for(4500 * NH_NS);
        CHECK(get(LP_ISR) & ARRM);
        set(LP_ICR, ARRM);
        run_for(5100 * NH_NS);
        CHECK(get(LP_ISR) & ARRM);
    }
}

/* RM 7.4.26: LSI has 32 kHz, HSI16 16 MHz; and the count goes on where it was when HCLK changes. */
TEST(clocks) {
    static const double hertz[] = {170e6, 32e3, 16e6};
    for (uint32_t source = 0; source < 3; source++) {
        rig_start();
        rig_fast();
        set_bits(RCC_APB1ENR, BIT(31));
        set_bits(RCC_CSR, 1);
        set_bits(RCC_CR, BIT(8));
        CHECK(wait_bits(RCC_CSR, 2, 2, NH_MS));
        CHECK(wait_bits(RCC_CR, BIT(10), BIT(10), NH_MS));
        set(RCC_CCIPR, source << 18);
        set(LP_CR, ENABLE);
        set(LP_CMP, 0);
        set(LP_ARR, 31);
        CHECK(wait_bits(LP_ISR, CMPOK | ARROK, CMPOK | ARROK, NH_MS));
        nh_time from = bench_now(b);
        set(LP_CR, ENABLE | SNGSTRT);
        comes(LP_ISR, ARRM, from, 34e12 / hertz[source], 1e12 / hertz[source]);
    }
    start(DIVIDED(7), 0);
    limits(0, 0xffff);
    set(LP_CR, ENABLE | SNGSTRT);
    run_for(753 * NH_US);
    CHECK_NEAR(get(LP_CNT), 1000, 1);
    set(RCC_CFGR, (get(RCC_CFGR) & ~(7u << 8)) | 4u << 8); /* PCLK1 is HCLK / 2 */
    CHECK_NEAR(get(LP_CNT), 1000, 1);
    run_for(753 * NH_US);
    CHECK_NEAR(get(LP_CNT), 1500, 1);
}

static void adc_on(uint32_t adc) {
    set(ADC_CR(adc), 0);
    set(ADC_CR(adc), ADVREGEN);
    run_for(21 * NH_US);
    set_bits(ADC_CR(adc), ADCAL);
    CHECK(wait_bits(ADC_CR(adc), ADCAL, 0, 10 * NH_US));
    run_for(NH_US);
    set_bits(ADC_CR(adc), ADEN);
    CHECK(wait_bits(ADC_ISR(adc), ADRDY, ADRDY, 10 * NH_US));
}

/* Tables 166 and 168, input 29. RM 33.4.9: the output rises when the counter is above CMP; it falls behind ARR.
 * WAVPOL turns it round. A conversion takes 15 clocks of the converter behind a latency, DS table 60. */
TEST(starts_converters) {
    static const struct {
        uint32_t cfgr, edge, count;
    } ways[] = {{0, RISES, 201}, {0, FALLS, 1000}, {WAVPOL, RISES, 1000}, {WAVPOL, FALLS, 201}};
    for (int i = 0; i < 4; i++) {
        start(ways[i].cfgr, 0);
        set_bits(RCC_AHB2ENR, BIT(13) | 7);
        set(ADC12_CCR, 3 << 16);
        adc_on(ADC1);
        bench_volts(b, PIN_PA1, 1.65);
        set(ADC_SQR(ADC1, 1), 2 << 6);
        set(ADC_CFGR(ADC1), BIT(31) | LPTIM_OUT | ways[i].edge);
        set_bits(ADC_CR(ADC1), ADSTART);
        limits(200, 999);
        run_for(20 * NH_US);
        CHECK(!(get(ADC_ISR(ADC1)) & EOC));
        nh_time from = bench_now(b);
        set(LP_CR, ENABLE | SNGSTRT);
        comes(ADC_ISR(ADC1), EOC, from, (3 + ways[i].count + 4 * 17) * CLOCK, 6 * CLOCK);
        CHECK_NEAR(get(ADC_DR(ADC1)), 2048, 1);
        run_for(20 * NH_US);
        CHECK(!(get(ADC_ISR(ADC1)) & EOC)); /* once */
    }
}

TEST(misuse) {
    rig_start();
    rig_fast();
    get(LP_ISR);
    expect_fault("clock is off");
    set_bits(RCC_APB1ENR, BIT(31));
    set(LP_ARR, 5);
    expect_fault("LPTIM_ARR is written while LPTIM1 is off");
    CHECK(get(LP_ARR) == 1);
    set(LP_CR, ENABLE | SNGSTRT);
    expect_fault("which it does not hear");
    run_for(10 * NH_US);
    CHECK(!(get(LP_ISR) & ARRM));
    set(LP_IER, 1);
    expect_fault("LPTIM_IER is written while LPTIM1 is on");
    CHECK(get(LP_IER) == 0);
    limits(5, 9);
    set(LP_ARR, 8);
    set(LP_ARR, 7);
    expect_fault("before ARROK");
    run_for(NH_US);
    set(LP_CMP, 7);
    run_for(NH_US);
    set(LP_CR, ENABLE | CNTSTRT);
    expect_fault("ARR has to be greater");
    set(LP_CR, ENABLE | 8);
    expect_fault("is not modelled");
    set(LP_CR, 0);
    set(LP_CFGR, 1 << 17);
    expect_fault("LPTIM1 with a trigger");
    get16(LP_ISR);
    expect_fault("only words");
    get(LPTIM1 + 0x24);
    expect_fault("no such register");
}

int main(void) {
    RUN(resets);
    RUN(one_shot);
    RUN(goes_on);
    RUN(new_limits);
    RUN(clocks);
    RUN(starts_converters);
    RUN(misuse);
    return verdict();
}
