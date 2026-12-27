/* adc.c - the converters: channels, times, triggers, oversampling, both together, thresholds. RM chapter 18. */
#include "rig.h"

#include <math.h>

enum { VMOR = 1, OCCE = 2, PCCE = 4, PCCS = 8, OCCS = 16, OCCO = 32, RDY = 64 };
enum { OCCEIEN = 1 << 5, PCCEIEN = 1 << 7, SQEN = 1 << 8, OCVMEN = 1 << 23 };
enum { ADCEN = 1, ADCAL = 4, ADCALINIT = 8, ADABRT = 16, OCDMAEN = 1 << 8, OCDRCEN = 1 << 9, EOCSFEN = 1 << 10 };
enum { PCSWTRG = 1 << 22, OCSWTRG = 1 << 30 };
enum { TMREN = 1, PWM_A = 0x68, OEN = 1 << 15, IRQ_ADC1_2 = 18 };
#define CLOCK (6e12 / FAST) /* of the converters, in picoseconds: ADCDIV = 4 */

static void on(void) {
    rig_start();
    rig_fast();
    set_bits(CRM_APB2EN, 1 | BIT(8) | BIT(9) | BIT(16));
    set_bits(CRM_APB1EN, BIT(1) | BIT(2) | BIT(4) | BIT(5));
    set(CFGR(A), get(CFGR(A)) | 0xffff); /* PA0 to PA7 analog */
    set(ADC_CCTRL, 4 << 16);
    CHECK(get(ADC_VMHB(ADC1)) == 0xffff); /* RM table 18-5 */
}

static void start(void) {
    on();
    set(ADC_CTRL2(ADC1), ADCEN);
    set(ADC_CTRL2(ADC2), ADCEN);
    CHECK(wait_bits(ADC_CSTS, RDY | RDY << 8, RDY | RDY << 8, 10 * NH_US));
}

/* VREF+ is VDDA, 3.3 V: DS table 42, note 3. */
static uint32_t code_of(double volts) {
    return (uint32_t)fmin(4095, floor(volts / 3.3 * 4096 + 0.5));
}

static uint32_t convert(uint32_t adc, uint32_t channel) {
    set(ADC_OSQ3(adc), channel);
    set_bits(ADC_CTRL2(adc), OCSWTRG);
    CHECK(wait_bits(ADC_STS(adc), OCCE, OCCE, 30 * NH_US));
    CHECK(get(ADC_STS(adc)) & OCCS);
    uint32_t value = get(ADC_ODT(adc));
    CHECK(!(get(ADC_STS(adc)) & OCCE) && value == get(ADC_ODTX(adc == ADC2 ? 2 : 1, 1)));
    set(ADC_STS(adc), 0);
    return value;
}

/* RM table 18-1 */
TEST(channels) {
    static const struct {
        int pin, port, bit, one, two; /* channels, -1 for none */
    } pins[] = {{PIN_PA0, A, 0, 0, 0},     {PIN_PA1, A, 1, -1, 1},    {PIN_PA2, A, 2, 2, 2},
                {PIN_PA3, A, 3, -1, 3},    {PIN_PA4, A, 4, 4, 4},     {PIN_PA5, A, 5, -1, 5},
                {PIN_PA6, A, 6, 6, 6},     {PIN_PA7, A, 7, -1, 7},    {PIN_PB0, B, 0, -1, 8},
                {PIN_PB1, B, 1, 9, 9},     {PIN_PB2, B, 2, -1, 10},   {PIN_PB11, B, 11, 11, 11},
                {PIN_PB12, B, 12, 12, 12}, {PIN_PB14, B, 14, 14, 14}, {PIN_PB15, B, 15, 15, -1},
                {PIN_PF9, F, 9, 23, -1},   {PIN_PF10, F, 10, 24, -1}, {PIN_PF12, F, 12, 26, -1}};
    start();
    for (int i = 0; i < 18; i++) {
        double volts = 0.15 + 0.17 * i;
        pin_mode(pins[i].port, pins[i].bit, 3);
        bench_volts(b, pins[i].pin, volts);
        if (pins[i].one >= 0)
            CHECK(convert(ADC1, (uint32_t)pins[i].one) == code_of(volts));
        if (pins[i].two >= 0)
            CHECK(convert(ADC2, (uint32_t)pins[i].two) == code_of(volts));
    }
    /* RM 18.4.1; DS tables 46 and 47: 1.28 V at 25 °C, 4.25 mV less for each kelvin */
    bench_ambient(b, 65);
    set_bits(ADC_CCTRL, BIT(23));
    CHECK(convert(ADC1, 16) == code_of(1.28 - 40 * 0.00425));
    CHECK(convert(ADC1, 17) == code_of(1.2));
    CHECK(convert(ADC2, 16) == 4095 && convert(ADC2, 17) == 0);
    convert(ADC1, 1);
    expect_fault("ADC1 converts channel 1, which leads nowhere");
}

/* RM 18.4.2.3: sampling, a clock for each bit and half a clock; before it two clocks for the start (DS table 42) */
TEST(times) {
    static const double sampling[] = {1.5, 7.5, 13.5, 28.5, 41.5, 55.5, 71.5, 239.5};
    start();
    pin_mode(F, 10, 3);
    for (uint32_t res = 0; res < 4; res++)
        for (uint32_t i = 0; i < 24; i++) {
            uint32_t code = i & 7, place = i >> 3, channel = place == 0 ? 6 : place == 1 ? 17 : 24;
            set(ADC_CCTRL, 4 << 16 | BIT(23));
            set(ADC_CTRL1(ADC1), res << 24);
            set(place == 0 ? ADC_SPT2(ADC1) : place == 1 ? ADC_SPT1(ADC1) : ADC_SPT3(ADC1), code << 3 * (channel % 10));
            set(ADC_OSQ3(ADC1), channel);
            nh_time from = bench_now(b);
            set_bits(ADC_CTRL2(ADC1), OCSWTRG);
            while (!(get(ADC_STS(ADC1)) & OCCE))
                run_for(1000);
            get(ADC_ODT(ADC1));
            CHECK_NEAR((double)(bench_now(b) - from), (2 + sampling[code] + 12 - 2 * res + 0.5) * CLOCK, 2000);
        }
}

/* RM 18.4.2.1 and DS table 42: 42 clocks until RDY */
TEST(waking) {
    on();
    nh_time from = bench_now(b);
    set(ADC_CTRL2(ADC1), ADCEN);
    CHECK(wait_bits(ADC_STS(ADC1), RDY, RDY, 10 * NH_US));
    CHECK_NEAR((double)(bench_now(b) - from), 42 * CLOCK, 1000);
    set_bits(ADC_CTRL2(ADC1), ADCALINIT);
    CHECK(wait_bits(ADC_CTRL2(ADC1), ADCALINIT, 0, 10 * NH_US));
    set_bits(ADC_CTRL2(ADC1), ADCAL);
    CHECK(get(ADC_CTRL2(ADC1)) & ADCAL);
    CHECK(wait_bits(ADC_CTRL2(ADC1), ADCAL, 0, 10 * NH_US));
    set_bits(ADC_CTRL2(ADC1), ADCAL);
    set_bits(ADC_CTRL2(ADC1), OCSWTRG);
    expect_fault("while its calibration runs");
    on();
    set(ADC_CTRL2(ADC1), ADCEN);
    set_bits(ADC_CTRL2(ADC1), OCSWTRG);
    expect_fault("before RDY");
    on();
    set(ADC_CCTRL, 3 << 16);
    set(ADC_CTRL2(ADC1), ADCEN);
    run_for(5 * NH_US);
    set_bits(ADC_CTRL2(ADC1), OCSWTRG);
    expect_fault("the ADC runs at 36.00 MHz");
}

/* RM table 18-2: what each timer tells, by the way a motor would use it: channel 4 of TMR1 or its second output starts
 * the preempted groups of both converters in the middle of the pulses, RM 18.5.2. */
TEST(with_a_bridge) {
    for (int way = 0; way < 2; way++) {
        start();
        bench_volts(b, PIN_PA0, 1.0), bench_volts(b, PIN_PA1, 2.0), bench_volts(b, PIN_PA2, 0.5);
        set(ADC_CCTRL, 4 << 16 | 5); /* preempted groups together */
        set(ADC_CTRL1(ADC1), SQEN | PCCEIEN), set(ADC_CTRL1(ADC2), SQEN);
        set(ADC_PSQ(ADC1), 1 << 20 | 2 << 15 | 0 << 10);
        set(ADC_PSQ(ADC2), 1 << 20 | 1 << 15 | 2 << 10);
        uint32_t trigger = way ? 19 : 0; /* TRGOUT2 or CH4, RM table 18-2 */
        set(PR(TMR1), 4500);
        set(CM2(TMR1), 0x78 << 8); /* PWM mode B: high at the top */
        set(CDT(TMR1, 4), 4400);
        set(CCTRL(TMR1), 1 << 12);
        set(BRK(TMR1), OEN);
        set(CTRL2(TMR1), way ? BIT(31) | 7 << 20 : 0);
        set(CTRL1(TMR1), 3 << 5 | 128);
        set(SWEVT(TMR1), 1);
        set(ADC_CTRL2(ADC1), ADCEN | 1 << 20 | (trigger & 15) << 16 | (trigger & 16) << 19);
        enable(IRQ_ADC1_2);
        set_bits(CTRL1(TMR1), TMREN);
        run_for((nh_time)(4400 / 180e6 * 1e12 + (2 + 2 * 14) * CLOCK) - 20000);
        CHECK(entered() == NO_HANDLER && !(get(ADC_STS(ADC1)) & PCCE));
        run_for(40000);
        CHECK(entered() == IRQ_ADC1_2);
        CHECK((get(ADC_CSTS) & (PCCE | PCCE << 8)) == (PCCE | PCCE << 8));
        CHECK(get(ADC_PDT(ADC1, 1)) == code_of(1.0) && get(ADC_PDT(ADC1, 2)) == code_of(0.5));
        CHECK(get(ADC_PDT(ADC2, 1)) == code_of(0.5) && get(ADC_PDT(ADC2, 2)) == code_of(2.0));
        set(ADC_STS(ADC1), 0);
        leave();
        rig_end();
    }
    /* Without TRGOUT2EN nothing comes. */
    start();
    set(ADC_CTRL2(ADC1), ADCEN | 1 << 20 | 3 << 16 | BIT(23));
    set(PR(TMR1), 999);
    set(CTRL2(TMR1), 2 << 20);
    set(CTRL1(TMR1), TMREN);
    run_for(20 * NH_US);
    CHECK(!(get(ADC_STS(ADC1)) & PCCS));
}

/* RM table 18-2, ordinary group: the overflow of these timers */
TEST(triggers) {
    static const struct {
        uint32_t timer, code;
    } all[] = {{TMR9, 6}, {TMR3, 8}, {TMR4, 23}, {TMR6, 24}, {TMR1, 27}, {TMR6 + 0x400, 30}};
    for (int i = 0; i < 6; i++)
        for (int group = 0; group < 2; group++) {
            static const uint32_t preempted[] = {3, 23, 9, 25, 1, 30};
            start();
            uint32_t code = group ? preempted[i] : all[i].code;
            set(ADC_CTRL2(ADC2), ADCEN | (group ? 1u << 20 | (code & 15) << 16 | (code & 16) << 19
                                                : 1u << 28 | (code & 15) << 24 | (code & 16) << 27));
            set(PR(all[i].timer), 1799);
            set(CTRL2(all[i].timer), 2 << 4);
            set(CTRL1(all[i].timer), TMREN);
            run_for(9900 * NH_NS);
            CHECK(!(get(ADC_STS(ADC2)) & (PCCS | OCCS)));
            run_for(2 * NH_US);
            CHECK((get(ADC_STS(ADC2)) & (PCCS | OCCS)) == (group ? PCCS : OCCS));
            rig_end();
        }
}

/* RM 18.4.7.2 and table 9-3, requests 5 and 36: a sequence into memory, again and again */
TEST(by_dma) {
    enum { MINCM = 128, LM = 32, HALF_WORDS = 1 << 8 | 1 << 10 };
    for (int n = 0; n < 2; n++) {
        start();
        uint32_t adc = n ? ADC2 : ADC1;
        bench_volts(b, PIN_PA0, 0.7), bench_volts(b, PIN_PA2, 1.4), bench_volts(b, PIN_PA4, 2.1);
        set(ADC_OSQ1(adc), 2 << 20);
        set(ADC_OSQ3(adc), 0 | 2 << 5 | 4 << 10);
        set(ADC_CTRL1(adc), SQEN);
        channel(1, n ? 36 : 5, ADC_ODT(adc), 0x20000100, 6, MINCM | LM | HALF_WORDS);
        set_bits(ADC_CTRL2(adc), OCDMAEN | OCDRCEN);
        for (int k = 0; k < 4; k++) {
            set_bits(ADC_CTRL2(adc), OCSWTRG);
            run_for(5 * NH_US);
        }
        CHECK(get(DMA_DTCNT(1)) == 6 && !(get(ADC_STS(adc)) & OCCO));
        for (uint32_t i = 0; i < 6; i++)
            CHECK(get16(0x20000100 + 2 * i) == code_of(0.7 * (i % 3 + 1)));
        /* RM 18.6.20: each has a register, too. */
        for (uint32_t i = 0; i < 3; i++)
            CHECK(get(ADC_ODTX(n + 1, i + 1)) == code_of(0.7 * (i + 1)));
        rig_end();
    }
}

/* RM table 18-3: the sums of the highest code, shifted and rounded */
TEST(oversampling) {
    static const uint32_t table[9][8] = {{0x1FFE, 0x3FFC, 0x7FF8, 0xFFF0, 0xFFE0, 0xFFC0, 0xFF80, 0xFF00},
                                         {0x0FFF, 0x1FFE, 0x3FFC, 0x7FF8, 0xFFF0, 0xFFE0, 0xFFC0, 0xFF80},
                                         {0x0800, 0x0FFF, 0x1FFE, 0x3FFC, 0x7FF8, 0xFFF0, 0xFFE0, 0xFFC0},
                                         {0x0400, 0x0800, 0x0FFF, 0x1FFE, 0x3FFC, 0x7FF8, 0xFFF0, 0xFFE0},
                                         {0x0200, 0x0400, 0x0800, 0x0FFF, 0x1FFE, 0x3FFC, 0x7FF8, 0xFFF0},
                                         {0x0100, 0x0200, 0x0400, 0x0800, 0x0FFF, 0x1FFE, 0x3FFC, 0x7FF8},
                                         {0x0080, 0x0100, 0x0200, 0x0400, 0x0800, 0x0FFF, 0x1FFE, 0x3FFC},
                                         {0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0800, 0x0FFF, 0x1FFE},
                                         {0x0020, 0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0800, 0x0FFF}};
    start();
    bench_volts(b, PIN_PA0, 3.3);
    for (uint32_t shift = 0; shift < 9; shift++)
        for (uint32_t ratio = 0; ratio < 8; ratio++) {
            set(ADC_OVSP(ADC1), 1 | ratio << 2 | shift << 5);
            nh_time from = bench_now(b);
            set_bits(ADC_CTRL2(ADC1), OCSWTRG);
            while (!(get(ADC_STS(ADC1)) & OCCE))
                run_for(CLOCK / 4);
            CHECK(get(ADC_ODT(ADC1)) == table[shift][ratio]);
            CHECK_NEAR((double)(bench_now(b) - from), (2 + 14 * (2 << ratio)) * CLOCK, CLOCK);
        }
}

/* RM 18.4.4 and 18.4.8 */
TEST(abort_and_thresholds) {
    start();
    bench_volts(b, PIN_PA0, 1.0);
    set(ADC_VMHB(ADC1), code_of(1.1));
    set(ADC_VMLB(ADC1), code_of(0.9));
    set(ADC_CTRL1(ADC1), OCVMEN);
    convert(ADC1, 0);
    CHECK(!(get(ADC_STS(ADC1)) & VMOR));
    bench_volts(b, PIN_PA0, 1.2);
    set_bits(ADC_CTRL2(ADC1), OCSWTRG);
    run_for(2 * NH_US);
    CHECK(get(ADC_STS(ADC1)) & VMOR);
    set(ADC_STS(ADC1), 0);
    set(ADC_SPT2(ADC1), 7);
    set_bits(ADC_CTRL2(ADC1), OCSWTRG);
    run_for(NH_US);
    set_bits(ADC_CTRL2(ADC1), ADABRT);
    CHECK(!(get(ADC_CTRL2(ADC1)) & ADABRT));
    run_for(20 * NH_US);
    CHECK(!(get(ADC_STS(ADC1)) & OCCE));
}

int main(void) {
    RUN(channels);
    RUN(times);
    RUN(waking);
    RUN(with_a_bridge);
    RUN(triggers);
    RUN(by_dma);
    RUN(oversampling);
    RUN(abort_and_thresholds);
    return verdict();
}
