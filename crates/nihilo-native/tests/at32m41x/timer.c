/* timer.c - TMR1 with four half bridges, brakes, the timers as masters, inputs, and requests for DMA. RM chapter 14. */
#include "rig.h"

enum { TMREN = 1, OCMEN = 8, CENTRED = 3 << 5, PRBEN = 128 };
enum { OVFIF = 1, C1IF = 2, TRGIF = 64, BRKIF = 128, BRK2IF = 256, SBRKIF = 1 << 13, C5IF = 1 << 16 };
enum { FCSODIS = 1 << 10, FCSOEN = 1 << 11, BRKEN = 1 << 12, BRKV = 1 << 13, AOEN = 1 << 14, OEN = 1 << 15 };
enum { PWM_A = 0x68, PWM_B = 0x78 }; /* with buffer */
enum { IRQ_TMR1_BRK_TMR9 = 24, IRQ_TMR1_OVF_TMR10, IRQ_TMR1_TRG_HALL_TMR11, IRQ_TMR1_CH, IRQ_TMR3 = 29, IRQ_TMR4 };
enum { IRQ_TMR6_DAC = 54, IRQ_TMR7 };
#define CLOCK (1e12 / FAST)

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(CRM_APB2EN, BIT(0) | BIT(16) | BIT(17) | BIT(18));
    set_bits(CRM_APB1EN, BIT(1) | BIT(2) | BIT(4) | BIT(5));
}

/* ----------------------------------------------------------- half bridges */

static const int uppers[] = {PIN_PA8, PIN_PA9, PIN_PA10, PIN_PA11}, lowers[] = {PIN_PB13, PIN_PB14, PIN_PB15, PIN_PB4};
static nh_time edge[4][2][2]; /* the last one of each side, by its direction */
static double width[4], gap[4][2];
static bool both;

static void bridges(int pin, bool high) {
    nh_time now = bench_now(b);
    for (int i = 0; i < 4; i++) {
        int low = pin == lowers[i];
        if (!low && pin != uppers[i])
            continue;
        edge[i][low][high] = now;
        if (high) {
            both |= bench_level(b, low ? uppers[i] : lowers[i]);
            gap[i][low] = (double)(now - edge[i][!low][0]);
        } else if (!low) {
            width[i] = (double)(now - edge[i][0][1]);
        }
    }
}

/* RM 14.4.3.4 and 14.4.4.9: four pairs, the lower one complementary, both later by the dead time DTC */
TEST(four_half_bridges) {
    start();
    for (int i = 0; i < 4; i++)
        pin_function(A, 8 + i, 1);
    for (int i = 13; i < 16; i++)
        pin_function(B, i, 1);
    pin_function(B, 4, 1);
    set(PR(TMR1), 4500); /* 20 kHz up and down */
    set(CM1(TMR1), PWM_A | PWM_A << 8);
    set(CM2(TMR1), PWM_A | PWM_A << 8);
    for (int i = 0; i < 4; i++)
        set(CDT(TMR1, 1 + i), 900u * (uint32_t)(i + 1));
    set(CCTRL(TMR1), 0x5555);
    set(BRK(TMR1), 90 | OEN);
    set(CTRL1(TMR1), CENTRED | PRBEN);
    set(SWEVT(TMR1), 1);
    watch(bridges);
    set_bits(CTRL1(TMR1), TMREN);
    run_for(130 * NH_US);
    both = false;
    run_for(200 * NH_US);
    CHECK(!both);
    for (int i = 0; i < 4; i++) {
        CHECK_NEAR(width[i], (2 * 900 * (i + 1) - 90) * CLOCK, 10);
        CHECK_NEAR(gap[i][0], 90 * CLOCK, 10);
        CHECK_NEAR(gap[i][1], 90 * CLOCK, 10);
    }
}

/* ---------------------------------------------------------------- brakes */

/* RM 14.4.4.18 and table 14-15: BRK on PB12 and BRK2 on PC14; with FCSODIS the outputs go to their idle levels after
 * the dead time, and BRKF makes the input slower. */
TEST(brakes) {
    static const int pins[] = {PIN_PB12, PIN_PC14};
    for (int second = 0; second < 2; second++) {
        start();
        pin_function(A, 8, 1);
        pin_function(B, 13, 1);
        bench_wire(b, pins[second], NH_LOW);
        if (second)
            pin_function(C, 14, 1);
        else
            pin_function(B, 12, 1);
        set(PR(TMR1), 999);
        set(CM1(TMR1), 0x50); /* CH1 forced high */
        set(CCTRL(TMR1), 5);
        set(CTRL2(TMR1), BIT(9)); /* C1CIOS */
        uint32_t polarity = second ? BIT(25) | BIT(24) | 3u << 20 : BRKV | BRKEN | 3u << 16;
        set(BRK(TMR1), 9 | FCSODIS | FCSOEN | polarity | OEN);
        set(CTRL1(TMR1), TMREN);
        set(IDEN(TMR1), BRKIF);
        enable(IRQ_TMR1_BRK_TMR9);
        run_for(NH_US);
        CHECK(bench_level(b, PIN_PA8) && !bench_level(b, PIN_PB13));
        bench_wire(b, pins[second], NH_HIGH);
        run_for((nh_time)(7.5 * CLOCK)); /* N = 8 */
        CHECK(bench_level(b, PIN_PA8));
        run_for((nh_time)CLOCK);
        CHECK(!bench_level(b, PIN_PA8) && !bench_level(b, PIN_PB13));
        CHECK(entered() == IRQ_TMR1_BRK_TMR9);
        CHECK((get(ISTS(TMR1)) & (BRKIF | BRK2IF)) == (second ? BRK2IF : BRKIF) && !(get(BRK(TMR1)) & OEN));
        run_for((nh_time)(10 * CLOCK));
        /* RM table 14-15, FCSODIS; the second brake leaves them inactive, as ST has it. */
        CHECK(bench_level(b, PIN_PB13) == !second);
        bench_wire(b, pins[second], NH_LOW);
        run_for(NH_US);
        set(ISTS(TMR1), 0);
        CHECK(!(get(ISTS(TMR1)) & (BRKIF | BRK2IF)));
        leave();
        rig_end();
    }
}

/* RM 4.1.4: the clock fail detector brakes. */
TEST(the_crystal_stops) {
    rig_start_with(8e6);
    bench_param(b, PARAM_HSE_LASTS, 0.004);
    set_bits(CRM_CTRL, BIT(16));
    CHECK(wait_bits(CRM_CTRL, BIT(17), BIT(17), 3 * NH_MS));
    set_bits(CRM_CTRL, BIT(19));
    set_bits(CRM_AHBEN1, 3);
    set_bits(CRM_APB2EN, 1 | BIT(16));
    set(PR(TMR1), 999), set(PR(TMR9), 999);
    set(BRK(TMR1), OEN | BRKEN | BRKV), set(BRK(TMR9), OEN | BRKEN | BRKV);
    run_for(4 * NH_MS);
    CHECK(get(ISTS(TMR1)) & SBRKIF && !(get(BRK(TMR1)) & OEN));
    CHECK(get(ISTS(TMR9)) & BRKIF && !(get(BRK(TMR9)) & OEN));
}

/* --------------------------------------------------- masters and slaves */

/* RM tables 14-3, 14-7 and 14-12: the overflow of a master clocks its slave (external clock mode A). */
TEST(cascades) {
    static const struct {
        uint32_t master, slave, input;
    } links[] = {{TMR9, TMR1, 0}, {TMR3, TMR1, 2}, {TMR4, TMR1, 3},  {TMR1, TMR3, 0},
                 {TMR9, TMR3, 2}, {TMR4, TMR3, 3}, {TMR1, TMR4, 0},  {TMR3, TMR4, 2},
                 {TMR9, TMR4, 3}, {TMR3, TMR9, 1}, {TMR10, TMR9, 2}, {TMR11, TMR9, 3}};
    for (int i = 0; i < 12; i++) {
        start();
        uint32_t m = links[i].master, s = links[i].slave;
        set(PR(m), 179);
        if (m == TMR10 || m == TMR11) { /* their output 1 is the trigger */
            set(CM1(m), PWM_A);
            set(CDT(m, 1), 90);
            set(CCTRL(m), 1);
            set(BRK(m), OEN);
        }
        set(CTRL2(m), 2 << 4);
        set(STCTRL(s), links[i].input << 4 | 7);
        set(CTRL1(s), TMREN);
        set(CTRL1(m), TMREN);
        run_for((nh_time)(100.8 * 1e6)); /* 1 us each */
        CHECK(get(CVAL(s)) == 100);
        rig_end();
    }
    start();
    set(STCTRL(TMR1), 1 << 4 | 7);
    expect_fault("not connected on this chip");
}

/* Which interrupt each has, RM table 1-3, and the bits of the repetition counter */
TEST(interrupts) {
    static const struct {
        uint32_t timer;
        int irq;
    } all[] = {{TMR1, IRQ_TMR1_OVF_TMR10},
               {TMR3, IRQ_TMR3},
               {TMR4, IRQ_TMR4},
               {TMR6, IRQ_TMR6_DAC},
               {TMR6 + 0x400, IRQ_TMR7},
               {TMR9, IRQ_TMR1_BRK_TMR9},
               {TMR10, IRQ_TMR1_OVF_TMR10},
               {TMR11, IRQ_TMR1_TRG_HALL_TMR11}};
    for (int i = 0; i < 8; i++) {
        start();
        uint32_t t = all[i].timer;
        bool repeats = t == TMR1 || t >= TMR9;
        set(PR(t), 1799);
        if (repeats)
            set(RPR(t), 4), set(SWEVT(t), 1), set(ISTS(t), 0);
        set(IDEN(t), OVFIF);
        enable(all[i].irq);
        set(CTRL1(t), TMREN);
        run_for((repeats ? 50 : 10) * NH_US - 1000);
        CHECK(entered() == NO_HANDLER);
        run_for(2000);
        CHECK(entered() == all[i].irq && get(ISTS(t)) & OVFIF);
        rig_end();
    }
    start();
    set(PR(TMR1), 999);
    set(CDT(TMR1, 2), 500);
    set(IDEN(TMR1), 4);
    enable(IRQ_TMR1_CH);
    set(CTRL1(TMR1), TMREN);
    run_for(3 * NH_US);
    CHECK(entered() == IRQ_TMR1_CH);
    leave();
}

/* RM 14.4.4.14, input mode: the distance of edges at PA9; and an encoder at TMR3, RM table 14-4 */
TEST(inputs) {
    start();
    pin_function(A, 9, 1);
    bench_wire(b, PIN_PA9, NH_LOW);
    set(CM1(TMR1), 1 << 8);
    set(CCTRL(TMR1), 0xb0); /* both edges */
    set(CTRL1(TMR1), TMREN);
    run_for(5 * NH_US);
    bench_wire(b, PIN_PA9, NH_HIGH);
    uint32_t from = get(CDT(TMR1, 2));
    run_for(7 * NH_US);
    bench_wire(b, PIN_PA9, NH_LOW);
    CHECK_NEAR(get(CDT(TMR1, 2)) - from, 7 * 180, 1);

    pin_function(A, 6, 2);
    pin_function(A, 7, 2);
    bench_wire(b, PIN_PA6, NH_LOW), bench_wire(b, PIN_PA7, NH_LOW);
    set(CM1(TMR3), 1 | 1 << 8);
    set(CCTRL(TMR3), 0x11);
    set(STCTRL(TMR3), 3);
    set(CTRL1(TMR3), TMREN);
    static const uint8_t a[] = {1, 1, 0, 0}, c[] = {0, 1, 1, 0};
    for (int i = 0; i < 13; i++) {
        bench_wire(b, PIN_PA6, a[i & 3] ? NH_HIGH : NH_LOW);
        run_for(NH_US);
        bench_wire(b, PIN_PA7, c[i & 3] ? NH_HIGH : NH_LOW);
        run_for(NH_US);
    }
    CHECK(get(CVAL(TMR3)) == 13);
    for (int i = 13; i-- > 5;) {
        bench_wire(b, PIN_PA7, c[(i + 3) & 3] ? NH_HIGH : NH_LOW);
        run_for(NH_US);
        bench_wire(b, PIN_PA6, a[(i + 3) & 3] ? NH_HIGH : NH_LOW);
        run_for(NH_US);
    }
    CHECK(get(CVAL(TMR3)) == 5);
}

/* RM 14.6.4.7, CxC = 11: STCI, here both edges of C1 (STIS = 100), and those of a master */
TEST(captures_of_a_trigger) {
    start();
    pin_function(A, 8, 1);
    bench_wire(b, PIN_PA8, NH_LOW);
    set(CM2(TMR1), 3);
    set(CCTRL(TMR1), 0x100); /* the rising ones, which says nothing about pulses made of both */
    set(STCTRL(TMR1), 4 << 4);
    set(CTRL1(TMR1), TMREN);
    run_for(5 * NH_US);
    for (int i = 0; i < 4; i++) {
        uint32_t before = get(CDT(TMR1, 3));
        bench_wire(b, PIN_PA8, i & 1 ? NH_LOW : NH_HIGH);
        uint32_t now = get(CVAL(TMR1));
        CHECK(get(CDT(TMR1, 3)) != before && now - get(CDT(TMR1, 3)) < 20);
        run_for(3 * NH_US);
    }

    /* TMR3 turns over every 10 us and tells TMR1, whose input 2 it is (RM table 14-4). */
    set(PR(TMR3), 1799);
    set(CTRL2(TMR3), 2 << 4);
    set(CM2(TMR1), 3 | 1 << 2); /* every second one */
    set(STCTRL(TMR1), 2 << 4);
    set(ISTS(TMR1), 0);
    set(CTRL1(TMR3), TMREN);
    CHECK(wait_bits(ISTS(TMR1), 1 << 3, 1 << 3, 30 * NH_US));
    uint32_t first = get(CDT(TMR1, 3)); /* and with it the flag is gone */
    CHECK(wait_bits(ISTS(TMR1), 1 << 3, 1 << 3, 30 * NH_US));
    CHECK_NEAR(get(CDT(TMR1, 3)) - first, 3600, 1);
}

/* RM table 9-3: a request for each event of each timer, seen by a channel that moves a word each time */
TEST(requests) {
    static const struct {
        uint32_t timer, bit, request;
    } all[] = {{TMR1, 1, 42},  {TMR1, 2, 43},  {TMR1, 3, 44},  {TMR1, 4, 45},  {TMR1, 0, 46}, {TMR1, 6, 47},
               {TMR1, 5, 48},  {TMR3, 1, 61},  {TMR3, 2, 62},  {TMR3, 3, 63},  {TMR3, 4, 64}, {TMR3, 0, 65},
               {TMR3, 6, 66},  {TMR4, 1, 67},  {TMR4, 2, 68},  {TMR4, 3, 69},  {TMR4, 4, 70}, {TMR4, 0, 71},
               {TMR4, 6, 127}, {TMR9, 1, 78},  {TMR9, 2, 124}, {TMR9, 0, 79},  {TMR9, 6, 80}, {TMR9, 5, 81},
               {TMR10, 1, 82}, {TMR10, 0, 83}, {TMR11, 1, 84}, {TMR11, 0, 85}, {TMR6, 0, 8},  {TMR6 + 0x400, 0, 9}};
    for (int i = 0; i < 30; i++) {
        start();
        set(0x20000100, 0x1234);
        channel(4, all[i].request, 0x20000100, 0x20000200, 2, 2 << 8 | 2 << 10);
        set(IDEN(all[i].timer), 0x7f00);
        set(SWEVT(all[i].timer), 1u << all[i].bit);
        run_for(NH_US);
        CHECK(get(DMA_DTCNT(4)) == 1 && get(0x20000200) == 0x1234);
        rig_end();
    }
}

/* RM 14.4.4.22 to 14.4.4.24: channels 5 and 6 have flags and no pins. */
TEST(channels_inside) {
    start();
    set(PR(TMR1), 999);
    set(CM3(TMR1), 0x60);
    set(C5DT(TMR1), 300);
    set(CTRL1(TMR1), TMREN);
    run_for(NH_US);
    CHECK(!(get(ISTS(TMR1)) & C5IF));
    run_for(NH_US);
    CHECK(get(ISTS(TMR1)) & C5IF);
    set(CM1(TMR1), 1 << 16 | 0x40); /* mode 12 */
    expect_fault("combined PWM");
    set(CTRL2(TMR1), BIT(30));
    expect_fault("IASYMEN");
}

int main(void) {
    RUN(four_half_bridges);
    RUN(brakes);
    RUN(the_crystal_stops);
    RUN(cascades);
    RUN(interrupts);
    RUN(inputs);
    RUN(captures_of_a_trigger);
    RUN(requests);
    RUN(channels_inside);
    return verdict();
}
