/* analog.c - the converters to analog, the comparators with the brake of TMR1, and the amplifiers. RM chapters 19 to
 * 21, DS tables 48 to 50. The circuit of an amplifier with its output at a pin is another test's. */
#include "rig.h"
#include <math.h>

#define DAC_CTRL_ 0x40007400u
#define DAC_SWTRG_ 0x40007404u
#define DAC_D1DTH_ 0x40007408u
#define DAC_DDDTH_ 0x40007410u
#define DAC_D1ODT_ 0x40007414u
#define DAC_D2ODT_ 0x40007418u
#define DAC_STS_ 0x4000741cu
#define DAC_OUTEN_ 0x40007420u
#define CMP1 0x40013830u
#define CMP1_FILTER 0x40013834u
#define CMP1_HIGH 0x40013838u
#define CMP1_LOW 0x4001383cu
#define CMP2 0x40013840u
#define OP1 0x40013b00u
#define OP2 0x40013b04u
#define OP1_TC_ 0x40013b18u
#define TMR1_ 0x40010000u
#define TMR6_ 0x40001000u
enum { CTRL1 = 0x00, CTRL2 = 0x04, IDEN = 0x0c, ISTS = 0x10, CM1 = 0x18, CCTRL = 0x20, PR = 0x2c, C1DT = 0x34 };
enum { BRK = 0x44, OPT2 = 0x60, BRKIF = 1 << 7, OEN = 1 << 15, BRKEN = 1 << 12, BRKV = 1 << 13 };

static void starts(void) {
    rig_start();
    rig_fast();
    set_bits(CRM_APB1EN, BIT(29));
    set_bits(CRM_APB2EN, BIT(14));
}

TEST(dac) {
    starts();
    set(DAC_OUTEN_, 3);
    set(DAC_DDDTH_, 16 | 48 << 8);
    CHECK(get(DAC_D1ODT_) == 16 && get(DAC_D2ODT_) == 48);
    set(DAC_CTRL_, 1 | 3 << 16); /* the second from VINTRV */
    CHECK(isnan(bench_tuned(b, ELEM_DAC1_ON_CLOSED)) || bench_tuned(b, ELEM_DAC1_ON_CLOSED) == 0);
    run_for(8 * NH_US);
    CHECK(bench_tuned(b, ELEM_DAC1_ON_CLOSED) == 1 && bench_tuned(b, ELEM_DAC2_ON_CLOSED) == 1);
    CHECK_NEAR(bench_tuned(b, ELEM_DAC1_VOLTS), 3.3 / 4, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_DAC2_VOLTS), 1.2 * 3 / 4, 1e-9);
    set(DAC_D1DTH_, 0x7f); /* six bits */
    CHECK_NEAR(bench_tuned(b, ELEM_DAC1_VOLTS), 3.3 * 63 / 64, 1e-9);
    /* By software, and by TMR6 with a request that nobody serves */
    set(DAC_CTRL_, 1 | 4 | 7 << 3);
    set(DAC_D1DTH_, 5);
    CHECK(get(DAC_D1ODT_) == 63);
    set(DAC_SWTRG_, 1);
    CHECK(get(DAC_D1ODT_) == 5 && !get(DAC_SWTRG_));
    set(DAC_CTRL_, 1 | 4 | BIT(12) | BIT(13));
    set(DAC_D1DTH_, 6);
    set_bits(CRM_APB1EN, BIT(4));
    set(TMR6_ + PR, 179);
    set(TMR6_ + CTRL2, 2 << 4);
    enable(54);
    set(TMR6_ + CTRL1, 1);
    run_for(1100 * NH_NS);
    CHECK(get(DAC_D1ODT_) == 6 && !get(DAC_STS_));
    run_for(NH_US);
    CHECK(entered() == 54 && get(DAC_STS_) == BIT(13));
    set(DAC_STS_, BIT(13));
    CHECK(!get(DAC_STS_));
}

static double volts(int pin, double v) {
    bench_volts(b, pin, v);
    return v;
}

/* PB1 against DAC1, as on Artery's motor board */
static void compares(uint32_t more) {
    starts();
    set(DAC_CTRL_, 1);
    set(DAC_D1DTH_, 32); /* 1.65 V */
    volts(PIN_PB1, 1);
    set(CMP1, more | 3 << 8 | 2 << 4 | 1);
    run_for(5 * NH_US);
    CHECK(!(get(CMP1) & BIT(30)));
}
/* A jump of the input is seen within a microsecond. */
static void follows(double v, bool high) {
    volts(PIN_PB1, v);
    CHECK(wait_bits(CMP1, BIT(30), high ? BIT(30) : 0, 3 * NH_US));
}

TEST(comparator) {
    compares(0);
    follows(1.7, true);
    follows(1.6, false);
    /* With hysteresis, 30 mV: 1.63 V are not low enough. */
    compares(2 << 16);
    follows(1.7, true);
    volts(PIN_PB1, 1.63);
    run_for(5 * NH_US);
    CHECK(get(CMP1) & BIT(30));
    follows(1.61, false);
    /* The other way round, and locked */
    compares(0);
    set(CMP1, get(CMP1) | BIT(15));
    CHECK(get(CMP1) & BIT(30));
    set_bits(CMP1, BIT(31));
    set(CMP1, 0);
    expect_fault("CMP1 is locked");
    CHECK(get(CMP1) & 1);
}

TEST(comparator_inputs) {
    starts();
    set(CMP2, 3 << 8 | 4 << 4 | 1);
    run_for(2 * NH_US);
    expect_fault("CMP2 has no such input");
}

/* The filter counts clocks of PCLK2, here 180 MHz: 64 of them are 356 ns, and a pulse that is shorter is lost. */
TEST(comparator_filter) {
    compares(0);
    set(CMP1_HIGH, 63);
    set(CMP1_LOW, 0);
    set(CMP1_FILTER, 1);
    volts(PIN_PB1, 2);
    CHECK(wait_bits(CMP1, BIT(30), BIT(30), 3 * NH_US));
    CHECK(get(CMP1_HIGH) == 63 && get(CMP1_FILTER) == 1 && get(CMP1_LOW) == 0);
}

/* RM 14.4.4.25: a comparator puts out the outputs of TMR1. */
TEST(brake) {
    compares(0);
    set_bits(CRM_APB2EN, BIT(0));
    pin_function(0, 8, 1);
    set(TMR1_ + PR, 9999);
    set(TMR1_ + C1DT, 5000);
    set(TMR1_ + CM1, 6 << 4);
    set(TMR1_ + CCTRL, 1);
    set(TMR1_ + OPT2, 1 << 1 | 1 << 10); /* CMP1, turned round, with a brake that is active when it is low */
    set(TMR1_ + BRK, OEN | BRKEN);
    set(TMR1_ + CTRL1, 1);
    run_for(NH_US);
    CHECK(get(TMR1_ + BRK) & OEN && !(get(TMR1_ + ISTS) & BRKIF));
    nh_time from = bench_now(b);
    volts(PIN_PB1, 1.8);
    CHECK(wait_bits(TMR1_ + BRK, OEN, 0, 3 * NH_US));
    CHECK(get(TMR1_ + ISTS) & BRKIF);
    CHECK((double)(bench_now(b) - from) / NH_US < 1.15); /* and it was looked at every 0.1 us */
    /* As long as it lasts OEN stays 0. */
    set_bits(TMR1_ + BRK, OEN);
    run_for(NH_US);
    CHECK(!(get(TMR1_ + BRK) & OEN));
}

/* Artery's own way: PMOS, then NMOS, each value a millisecond until OPCAL falls */
static void trims(uint32_t op) {
    for (int which = 0; which < 2; which++) {
        uint32_t shift = which ? 24 : 19;
        set(op, (get(op) & ~(3u << 12) & ~BIT(30)) | BIT(11) | BIT(4) | 1 | (which ? 3u : 1u) << 12);
        uint32_t value = 0;
        for (;; value++) {
            CHECK(value < 32);
            set(op, (get(op) & ~(31u << shift) & ~BIT(30)) | value << shift);
            CHECK(get(op) & BIT(30)); /* too early to say something */
            run_for(NH_MS);
            if (!(get(op) & BIT(30)))
                break;
        }
        CHECK(value > 0);
    }
    clear_bits(op, BIT(11) | BIT(30));
}

/* With its own gain of 16 for channel 19 of the converter */
static double inside(void) {
    enum { STS = 0x40012000, CTRL2_ = 0x40012008, SPT2 = 0x40012010, OSQ3 = 0x40012034, ODT = 0x4001204c };
    set(OSQ3, 19);
    set(CTRL2_, get(CTRL2_) | BIT(30));
    CHECK(wait_bits(STS, 2, 2, 100 * NH_US));
    return get(ODT) * 3.3 / 4096;
}
TEST(amplifier_inside) {
    starts();
    set_bits(CRM_APB2EN, BIT(8));
    set(0x40012304, 4 << 16);
    set(0x40012008, 1);
    CHECK(wait_bits(0x40012000, BIT(6), BIT(6), 100 * NH_US));
    volts(PIN_PA1, 0.1);
    set(OP1, 1 | 2 << 5 | BIT(8) | 3 << 14);
    run_for(5 * NH_US);
    double raw = inside();
    CHECK(raw > 0.1 * 16 + 0.05); /* what the factory has left is worth 6.5 mV */
    trims(OP1);
    CHECK_NEAR(inside(), 0.1 * 16, 1.5e-3 * 16 + 1e-3); /* DS table 50, typical */
    set(OP1, (get(OP1) & ~(31u << 14 | 3u << 5)) | 3 << 5);
    CHECK_NEAR(inside(), 0.1, 3e-3); /* as a follower; the output does not go below 0.1 V */
    set_bits(OP1, BIT(31));
    set(OP1, 0);
    expect_fault("CTRL of OP1 is locked");
}

TEST(amplifier_at_a_pin) {
    starts();
    set(OP2, 1);
    expect_fault("write `amplifiers: 1` where the chip is placed");
}
TEST(amplifier_by_a_timer) {
    starts();
    set(OP1_TC_, 1);
    no_fault();
    set(OP1_TC_, BIT(3));
    expect_fault("TMR1EN");
}

int main(void) {
    RUN(dac);
    RUN(comparator);
    RUN(comparator_inputs);
    RUN(comparator_filter);
    RUN(brake);
    RUN(amplifier_inside);
    RUN(amplifier_at_a_pin);
    RUN(amplifier_by_a_timer);
    return verdict();
}
