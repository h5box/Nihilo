/* adc.c - the converter. DS 12.4. */
#include "rig.h"

enum { EN = 1, TS_EN = 2, ONCE = 4, MANY = 8, READY = 1 << 8, IRQ_ADC = 35 };

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(1);
    set(ADC_CS, EN);
    CHECK(wait_bits(ADC_CS, READY, READY, 10 * NH_US));
}

/* DS 12.4.3.2: 96 cycles of 48 MHz */
TEST(converts) {
    ready();
    static const double volts[] = {0, 1, 1.65, 3.2, 3.3};
    for (int i = 0; i < 5; i++) {
        bench_volts(b, PIN_GPIO28, volts[i]);
        nh_time from = bench_now(b);
        set(ADC_CS, EN | ONCE | 2 << 12);
        CHECK(!(get(ADC_CS) & READY));
        while (!(get(ADC_CS) & READY))
            run_for(10 * NH_NS);
        CHECK_NEAR((double)(bench_now(b) - from), 2.0 * NH_US, 20.0 * NH_NS);
        CHECK_NEAR(get(ADC_RESULT), volts[i] / 3.3 * 4096, 1.01);
    }
}

/* DS 12.4.6: 27 - (V - 0.706) / 0.001721 */
TEST(feels_the_temperature) {
    ready();
    bench_ambient(b, 60);
    set(ADC_CS, EN | TS_EN | ONCE | 4 << 12);
    CHECK(wait_bits(ADC_CS, READY, READY, 3 * NH_US));
    CHECK_NEAR(27 - (get(ADC_RESULT) * 3.3 / 4096 - 0.706) / 0.001721, 60, 0.5);
}

/* DS 12.4.3.3 and 12.4.3.4: a sample every 1 + DIV cycles, the channels one after the other */
TEST(goes_on_by_itself) {
    ready();
    enable(IRQ_ADC);
    bench_volts(b, PIN_GPIO26, 0.33);
    bench_volts(b, PIN_GPIO27, 0.66);
    set(ADC_DIV, 479 << 8); /* 100 kHz */
    set(ADC_FCS, 4u << 24 | 1);
    set(ADC_INTE, 1);
    set(ADC_CS, EN | MANY | 3 << 16);
    nh_time from = bench_now(b);
    while (entered() == NO_HANDLER)
        run_for(100 * NH_NS);
    CHECK_NEAR((double)(bench_now(b) - from), 32.0 * NH_US, 0.2 * NH_US);
    CHECK((get(ADC_FCS) >> 16 & 15) == 4);
    for (int i = 0; i < 4; i++)
        CHECK_NEAR(get(ADC_FIFO), i % 2 ? 819 : 409, 1);
    leave();
    CHECK(entered() == NO_HANDLER);
    run_for(200 * NH_US);
    CHECK(get(ADC_FCS) & BIT(11));
}

int main(void) {
    RUN(converts);
    RUN(feels_the_temperature);
    RUN(goes_on_by_itself);
    return verdict();
}
