/* TI DRV8300D, ZHCSMX4D. */
#include "nh_model.h"
#define SUPPLY PIN_GVDD
#define STANDBY 800e-6
#include "leg.h"
static const leg LEGS[] = {{.in = {PIN_INHA, PIN_INLA},
                            SWITCHES(HA, LA),
                            .boot = PIN_BSTA,
                            .source = PIN_SHA,
                            .out = {PIN_GHA, PIN_GLA},
                            .takes = ELEM_QA_AMPS},
                           {.in = {PIN_INHB, PIN_INLB},
                            SWITCHES(HB, LB),
                            .boot = PIN_BSTB,
                            .source = PIN_SHB,
                            .out = {PIN_GHB, PIN_GLB},
                            .takes = ELEM_QB_AMPS},
                           {.in = {PIN_INHC, PIN_INLC},
                            SWITCHES(HC, LC),
                            .boot = PIN_BSTC,
                            .source = PIN_SHC,
                            .out = {PIN_GHC, PIN_GLC},
                            .takes = ELEM_QC_AMPS}};
static const timing TIMING = {
    .on = {125, 125}, .off = {125, 125}, .dead = 215, .locks = true, .boot_on = 4.2, .boot_off = 4.0, .most = 21.5};
/* 5 ns for each kiloohm, from 200 ns at 40 to 2 us at 400: section 7.5. */
static double dead_ns(nh_part *p, bool *told) {
    double volts = nh_volts(p, PIN_DT), kiloohms = volts < 0.95 ? 100 * fmax(volts, 0) / (1 - volts) : 1e9;
    if (kiloohms < 1 || kiloohms > 1900)
        return TIMING.dead;
    if ((kiloohms < 39 || kiloohms > 410) && !*told && nh_now(p) > NH_MS) {
        *told = true;
        nh_fault(p, "DT has %.0f kiloohms to ground: the datasheet knows 40 to 400, ground and nothing", kiloohms);
    }
    return 5 * kiloohms;
}
#define DEAD dead_ns
#define INVERTS PIN_MODE
#include "half.c"
