/* Semtech SX1262 bare chip (DS.SX1261-2.W.APP Rev. 1.2, June 2019), reusing model/sx126x/sx126x.h.
 * Checks bare-chip power wiring requirements: VDD_IN tied to VBAT (not VREG, which is SX1261 only),
 * VBAT_IO <= VBAT (section 5.2), and VREG not shorted to ground. */
#define SPI_CS PIN_NSS
#define SX_NRESET PIN_NRESET
#define SX_SUPPLY PIN_VBAT
/* Table 3-5 (p. 16): STDBY_RC supply current of the bare chip is 0.6 mA typical. */
#define SX_STANDBY_AMPS 0.6e-3
#include "model/sx126x/sx126x.h"

static void sx1262_check_rails(nh_part *p, bool check_vreg) {
    double vbat = nh_volts(p, PIN_VBAT);
    double vdd_in = nh_volts(p, PIN_VDD_IN);
    double vbat_io = nh_volts(p, PIN_VBAT_IO);
    double vreg = nh_volts(p, PIN_VREG);
    if (fabs(vdd_in - vbat) > 0.25)
        nh_fault(p, "SX1262 VDD_IN is %.2f V while VBAT is %.2f V: tie VDD_IN to VBAT (VREG is SX1261 only)", vdd_in,
                 vbat);
    if (vbat_io > vbat + 0.15)
        nh_fault(p, "VBAT_IO (%.2f V) exceeds VBAT (%.2f V): datasheet section 5.2 requires VBAT_IO <= VBAT", vbat_io,
                 vbat);
    if (check_vreg && vreg < 1.0)
        nh_fault(p, "VREG is %.2f V (expected 1.55 V): check VREG decoupling or short to GND", vreg);
}

static double sx_antenna(nh_part *p, bool sends) {
    sx1262_check_rails(p, true);
    double vbat = nh_volts(p, PIN_VBAT);
    /* Page 27/30: VR_PA regulates up to 3.1 V (~200 mV dropout below VBAT) during TX. */
    nh_tune(p, ELEM_VRPA_VOLTS, sends ? fmin(3.1, fmax(vbat - 0.2, 0.0)) : 0.0);
    return 0.0;
}

static void sx1262_power(nh_part *p, void *state, bool on) {
    if (on)
        sx1262_check_rails(p, false);
    sx_power(p, state, on);
}

const nh_model sx1262_model = {
    .name = "sx1262",
    .state_size = sizeof(sx_chip),
    .power = sx1262_power,
    .wake = sx_wake,
    .edge = sx_edge,
    .spi = sx_spi,
    .radio = sx_radio,
};
