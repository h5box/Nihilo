/* Everlight IRM-3638T 38 kHz IR receiver, Device No. SZDMO-036-077 Rev 1 (2-Mar-2007).
 *
 * Emulates a 38 kHz NEC remote control (supported per page 6 code table) received by the IRM-3638T:
 *   - Active-low demodulated output with internal pull-up (page 4 block diagram, page 5 app circuit).
 *   - Supply current 1.0 mA typical at no signal (page 3).
 *   - On-axis reception distance guaranteed >= 14 m from 0.3 m (page 3, note 2); drops out beyond 14 m.
 *   - Output pulse width distortion +/-200 us matching the 400..800 us spec for 600 us bursts (page 3).
 *   - Faults if supply VCC lies outside the 2.7..5.5 V recommended operating range (page 3).
 *
 * Left out: non-NEC codes (RC5, RC6, Sony 12-bit, JVC), off-axis angle attenuation (Fig. 5),
 * carrier detuning selectivity (Fig. 8), and ambient fluorescent light interference.
 */
#include "nh_model.h"

#include <math.h>

#define PERIOD (NH_S / 38000)
#define LEADER (9 * NH_MS)
#define PAUSE (4500 * NH_US)
#define PAUSE_AGAIN (2250 * NH_US)
#define MARK (562 * NH_US)
#define ZERO (1125 * NH_US)
#define ONE (2250 * NH_US)
#define SLOT (108 * NH_MS)
#define ICC_TYP 1.0e-3
#define DIST_MIN 0.3
#define DIST_MAX 14.0

typedef struct irm_state {
    bool sends;
    bool dark;
    bool again;
    bool fault_vcc;
    int mark;
    nh_time slot;
    nh_time now;
    uint32_t word;
} irm_state;

/* Page 3: TL/TH lie within 400..800 us for 600 us input bursts (+/-200 us pulse width distortion).
 * The datasheet specifies no fixed turn-on latency, so bursts begin at the transmitter edge. */
static nh_time burst_end(nh_part *p, nh_time start, nh_time nominal) {
    double s = nh_stimulus(p, STIM_STRETCH);
    s = s < -1.0 ? -1.0 : (s > 1.0 ? 1.0 : s);
    int64_t delta = (int64_t)llround(200.0 * s * (double)NH_US);
    int64_t end = (int64_t)start + (int64_t)nominal + delta;
    return end > (int64_t)start ? (nh_time)end : start + NH_US;
}

static bool in_range(nh_part *p) {
    double d = nh_stimulus(p, STIM_DISTANCE);
    return d >= DIST_MIN && d <= DIST_MAX;
}

static unsigned byte_stim(nh_part *p, int index) {
    double v = nh_stimulus(p, index);
    return v > 0.0 ? (v < 255.0 ? (unsigned)(v + 0.5) : 255u) : 0u;
}

static void check_supply(nh_part *p, irm_state *r) {
    double vcc = nh_volts(p, PIN_VCC);
    if ((vcc < 2.65 || vcc > 5.5) && !r->fault_vcc) {
        nh_fault(p, "VCC = %.2f V is outside the IRM-3638T operating range of 2.7 V to 5.5 V", vcc);
        r->fault_vcc = true;
    }
}

static void begin_frame(nh_part *p, irm_state *r, nh_time at, bool again) {
    unsigned addr = byte_stim(p, STIM_ADDRESS);
    unsigned key = byte_stim(p, STIM_KEY);
    r->word = addr | ((addr ^ 255u) << 8) | (key << 16) | ((key ^ 255u) << 24);
    r->sends = true;
    r->again = again;
    r->mark = 0;
    r->slot = r->now = at;
    nh_wake_at(p, at);
}

static void power(nh_part *p, void *state, bool on) {
    irm_state *r = state;
    if (!on)
        return;
    r->fault_vcc = false;
    check_supply(p, r);
    nh_load(p, PIN_VCC, ICC_TYP);
    nh_drive(p, PIN_OUT, NH_HIGH);
    if (nh_stimulus(p, STIM_PRESSED) >= 0.5)
        begin_frame(p, r, nh_now(p), false);
}

static void wake(nh_part *p, void *state) {
    irm_state *r = state;
    check_supply(p, r);
    if (!r->sends)
        return;
    if (!r->dark) {
        nh_drive(p, PIN_OUT, in_range(p) ? NH_LOW : NH_HIGH);
        r->dark = true;
        nh_wake_at(p, burst_end(p, r->now, r->mark ? MARK : LEADER));
        return;
    }
    nh_drive(p, PIN_OUT, NH_HIGH);
    r->dark = false;
    if (r->mark == (r->again ? 1 : 33)) {
        r->sends = false;
        if (nh_stimulus(p, STIM_PRESSED) >= 0.5)
            begin_frame(p, r, r->slot + SLOT, true);
        return;
    }
    if (r->mark == 0)
        r->now += LEADER + (r->again ? PAUSE_AGAIN : PAUSE);
    else
        r->now += ((r->word >> (r->mark - 1)) & 1u) ? ONE : ZERO;
    r->mark++;
    nh_wake_at(p, r->now);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    irm_state *r = state;
    if (index != STIM_PRESSED)
        return;
    if (value >= 0.5 && !r->sends)
        begin_frame(p, r, nh_now(p), false);
    else if (value < 0.5 && r->sends && nh_now(p) < r->slot)
        r->sends = false;
}

const nh_model irm3638t_model = {
    .name = "irm3638t",
    .state_size = sizeof(irm_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
