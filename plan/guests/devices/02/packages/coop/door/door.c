/* Physical simulation of the hen-house door, 12 V 40 rpm gearmotor, toothed rack,
 * top/bottom limit switches, hen anti-pinch force monitor, ice/branch jam and motor heating.
 */
#include <math.h>
#include <stdio.h>
#include <string.h>

#include "nh_model.h"

#define STEP_NS (500 * NH_US) /* 0.5 ms mechanical integration step */
#define DT 5e-4               /* seconds */

#define TRAVEL_M 0.30
#define SW_MARGIN_M 0.002 /* limit switch actuates within 2 mm of end stop */
#define DOOR_MASS_KG 1.0
#define EFF_MASS_KG 2.0 /* door + reflected rotor/gearbox inertia */
#define GRAVITY 9.81
#define DOOR_WEIGHT_N (DOOR_MASS_KG * GRAVITY)

#define PINION_R_M 0.01 /* 2 cm diameter wheel */
#define RA_20C 7.0588   /* 12 V / 1.7 A stall */
#define KE_VS_RAD 1.8537 /* (12 - 0.6 * 7.0588) / (40 * 2*pi/60) */
#define I0_UP 0.18       /* no-load drag current lifting */
#define I0_DOWN 0.14     /* no-load drag current lowering (gravity helps through worm/gear) */
#define KF_N_PER_A (7.0 * GRAVITY / (1.7 - I0_UP)) /* 45.18 N/A at the rack */
#define HOLD_FRIC_N 18.0 /* high-ratio/worm holding friction when unpowered (> 9.81 N) */

#define HEN_LIMIT_N 20.5 /* ~2.09 kg ceiling ("about two kilos at most") */
#define C_TH 40.0        /* J/K motor thermal mass (estimate) */
#define R_TH 12.0        /* K/W motor to ambient (estimate) */
#define MAX_TEMP_C 110.0 /* winding insulation burn threshold */

typedef struct door_state {
    bool initialized;
    double y;           /* door height in m, 0 = closed, 0.30 = open */
    double v;           /* vertical velocity in m/s, >0 = up */
    double temp_c;      /* motor winding temperature in C */
    double last_emf;    /* last back-EMF sent to circuit via nh_tune */
    nh_time last_t;     /* timestamp of last integration step */
    double hen_max_n;   /* peak force applied to hen during current touch */
    bool touching_hen;
    bool had_hen_touch;
    bool hen_cleared_reported;
    bool above_hen;
    uint8_t pos_state;  /* 0 = mid, 1 = closed, 2 = open */
    bool sw_top_closed;
    bool sw_bot_closed;
    bool sw_motor_closed;
    nh_time last_tell_t;
} door_state;

static void emit(nh_part *p, const char *s) {
    while (*s)
        nh_console(p, (uint8_t)*s++);
}

static void update_switches(nh_part *p, door_state *s) {
    bool top_broken = nh_stimulus(p, STIM_TOP_BROKEN) >= 0.5;
    bool bot_broken = nh_stimulus(p, STIM_BOT_BROKEN) >= 0.5;
    bool motor_closed = nh_stimulus(p, STIM_MOTOR_OPEN) < 0.5;
    bool top = !top_broken && (s->y >= TRAVEL_M - SW_MARGIN_M);
    bool bot = !bot_broken && (s->y <= SW_MARGIN_M);
    if (top != s->sw_top_closed) {
        s->sw_top_closed = top;
        nh_tune(p, ELEM_SW_TOP_CLOSED, top ? 1.0 : 0.0);
    }
    if (bot != s->sw_bot_closed) {
        s->sw_bot_closed = bot;
        nh_tune(p, ELEM_SW_BOT_CLOSED, bot ? 1.0 : 0.0);
    }
    if (motor_closed != s->sw_motor_closed) {
        s->sw_motor_closed = motor_closed;
        nh_tune(p, ELEM_SW_MOTOR_CLOSED, motor_closed ? 1.0 : 0.0);
    }
}

static void report_position(nh_part *p, door_state *s) {
    uint8_t next = s->y <= SW_MARGIN_M ? 1 : (s->y >= TRAVEL_M - SW_MARGIN_M ? 2 : 0);
    if (next != s->pos_state) {
        s->pos_state = next;
        if (next == 1)
            emit(p, "POS=CLOSED\n");
        else if (next == 2)
            emit(p, "POS=OPEN\n");
    }
}

static void power(nh_part *p, void *state, bool on) {
    door_state *s = state;
    if (!on)
        return;
    double y0 = nh_stimulus(p, STIM_START_POS);
    if (y0 < 0.0)
        y0 = 0.0;
    if (y0 > TRAVEL_M)
        y0 = TRAVEL_M;
    *s = (door_state){
        .initialized = true,
        .y = y0,
        .v = 0.0,
        .temp_c = nh_ambient(p),
        .last_emf = 0.0,
        .last_t = nh_now(p),
        .pos_state = 255, /* force initial position log */
        .sw_top_closed = false,
        .sw_bot_closed = false,
        .sw_motor_closed = true,
        .last_tell_t = nh_now(p),
    };
    /* Set initial switch state immediately at t=0. */
    double hen_y0 = nh_stimulus(p, STIM_HEN_POS);
    s->above_hen = (hen_y0 < 0.0) || (s->y >= hen_y0 - 0.002);
    bool top_broken = nh_stimulus(p, STIM_TOP_BROKEN) >= 0.5;
    bool bot_broken = nh_stimulus(p, STIM_BOT_BROKEN) >= 0.5;
    s->sw_motor_closed = nh_stimulus(p, STIM_MOTOR_OPEN) < 0.5;
    s->sw_top_closed = !top_broken && (s->y >= TRAVEL_M - SW_MARGIN_M);
    s->sw_bot_closed = !bot_broken && (s->y <= SW_MARGIN_M);
    nh_tune(p, ELEM_SW_TOP_CLOSED, s->sw_top_closed ? 1.0 : 0.0);
    nh_tune(p, ELEM_SW_BOT_CLOSED, s->sw_bot_closed ? 1.0 : 0.0);
    nh_tune(p, ELEM_SW_MOTOR_CLOSED, s->sw_motor_closed ? 1.0 : 0.0);
    nh_tune(p, ELEM_BACKEMF_VOLTS, 0.0);
    nh_tell(p, NH_TEMPERATURE, s->temp_c);
    report_position(p, s);
    nh_wake_at(p, nh_now(p) + 5 * NH_MS);
}

static void wake(nh_part *p, void *state) {
    door_state *s = state;
    if (!s->initialized)
        return;

    nh_time now = nh_now(p);
    double dt = (double)(now - s->last_t) * 1e-12;
    s->last_t = now;
    if (dt <= 0.0)
        dt = DT;
    if (dt > 0.02)
        dt = 0.02;

    /* Current from M1 to M2: positive lifts door UP, negative pushes door DOWN. */
    double amps = nh_amps(p, ELEMENT_COIL);
    double amb = nh_ambient(p);
    bool jammed = nh_stimulus(p, STIM_JAMMED) >= 0.5;
    double hen_y = nh_stimulus(p, STIM_HEN_POS);
    double hen_k = nh_stimulus(p, STIM_HEN_STIFF);
    double rail_drag = nh_stimulus(p, STIM_RAIL_DRAG);
    /* Cold weather thickens grease / frosts rails below 0 C (+0.12 N per degree below 0 C). */
    if (amb < 0.0)
        rail_drag += (-amb) * 0.12;

    /* Winding heating model. */
    double ra_now = RA_20C * (1.0 + 0.00393 * (s->temp_c - 20.0));
    double p_elec = amps * amps * ra_now;
    double p_cool = (s->temp_c - amb) / R_TH;
    s->temp_c += (p_elec - p_cool) * (dt / C_TH);
    if (s->temp_c > MAX_TEMP_C) {
        nh_fault(p, "motor burned: winding reached %.1f C (limit %.0f C)", s->temp_c, MAX_TEMP_C);
    }
    if (now >= s->last_tell_t + 100 * NH_MS) {
        s->last_tell_t = now;
        nh_tell(p, NH_TEMPERATURE, s->temp_c);
    }

    /* Continuous electromagnetic rack force from motor current (matches 7 kg at 1.7 A with 8.13 N gear drag). */
    double f_em = KF_N_PER_A * amps;
    double f_gear_drag = KF_N_PER_A * I0_UP; /* 8.13 N internal brush/gearbox dry friction */

    /* Hen contact force (upward on door, equal and opposite downward on hen).
     * Only engages when the door was above the hen and descends onto it (prevents an
     * unphysical spring launch if hen_pos is set above an already-closed door). */
    if (hen_y < 0.0 || s->y >= hen_y - 0.002) {
        s->above_hen = true;
    }
    double f_hen = 0.0;
    if (hen_y >= 0.0 && s->above_hen && s->y < hen_y) {
        double pen = hen_y - s->y;
        double damp = 0.15 * sqrt(hen_k * EFF_MASS_KG);
        f_hen = hen_k * pen + damp * (s->v < 0.0 ? -s->v : 0.0);
        if (f_hen < 0.0)
            f_hen = 0.0;
    }

    if (f_hen > 0.5) {
        if (!s->touching_hen) {
            s->touching_hen = true;
            s->had_hen_touch = true;
            s->hen_cleared_reported = false;
            emit(p, "HEN_HIT\n");
        }
        if (f_hen > s->hen_max_n)
            s->hen_max_n = f_hen;
        if (f_hen > HEN_LIMIT_N) {
            nh_fault(p, "door pressed on hen with %.2f kg (%.1f N), exceeding 2.0 kg limit",
                     f_hen / GRAVITY, f_hen);
        }
    } else {
        s->touching_hen = false;
        if (s->had_hen_touch && !s->hen_cleared_reported && hen_y >= 0.0 && s->y >= hen_y + 0.02) {
            s->hen_cleared_reported = true;
            char buf[48];
            snprintf(buf, sizeof buf, "HEN_CLEAR FMAX=%.1fkg\n", s->hen_max_n / GRAVITY);
            emit(p, buf);
        }
    }

    if (jammed) {
        s->v = 0.0;
    } else {
        /* Continuous dry friction (gearbox drag + rail drag + small seal holding friction)
         * naturally holds the 1 kg door (9.81 N) when unpowered and requires ~0.12-0.18 A to lower. */
        double f_drive = f_em - DOOR_WEIGHT_N + f_hen;
        double f_fric_max = f_gear_drag + rail_drag + 2.0; /* >= 10.6 N at 20 C > 9.81 N door weight */
        double viscous = 20.0;
        double f_net;
        if (fabs(s->v) < 1e-4) {
            if (fabs(f_drive) <= f_fric_max) {
                f_net = 0.0;
                s->v = 0.0;
            } else {
                f_net = f_drive - (f_drive > 0.0 ? f_fric_max : -f_fric_max);
            }
        } else {
            double sign = s->v > 0.0 ? 1.0 : -1.0;
            f_net = f_drive - sign * f_fric_max - viscous * s->v;
        }

        double v_next = s->v + (f_net / EFF_MASS_KG) * dt;
        if (s->v * v_next < 0.0 && fabs(f_drive) <= f_fric_max) {
            v_next = 0.0;
        }
        s->v = v_next;
        s->y += s->v * dt;

        /* Mechanical end stops at bottom (0 m) and top (0.30 m). */
        if (s->y <= 0.0) {
            s->y = 0.0;
            if (s->v < 0.0)
                s->v = 0.0;
        } else if (s->y >= TRAVEL_M) {
            s->y = TRAVEL_M;
            if (s->v > 0.0)
                s->v = 0.0;
        }
    }

    /* Update back-EMF only when changed meaningfully so circuit solver is not forced unnecessarily. */
    double emf = KE_VS_RAD * (s->v / PINION_R_M);
    if (fabs(emf - s->last_emf) >= 0.01 || (emf == 0.0 && s->last_emf != 0.0)) {
        s->last_emf = emf;
        nh_tune(p, ELEM_BACKEMF_VOLTS, emf);
    }

    update_switches(p, s);
    report_position(p, s);

    nh_time step = 10 * NH_MS;
    if (s->touching_hen || (hen_y >= 0.0 && s->y < hen_y + 0.02)) {
        step = STEP_NS; /* 0.5 ms fine resolution near/touching hen */
    } else if (fabs(amps) >= 0.02 || fabs(s->v) >= 1e-4) {
        step = 1 * NH_MS; /* 1 ms resolution during normal motion */
    }
    nh_wake_at(p, now + step);
}

static void on_stimulus(nh_part *p, void *state, int index, double value) {
    door_state *s = state;
    if (!s->initialized)
        return;
    if (index == STIM_START_POS) {
        if (value < 0.0)
            value = 0.0;
        if (value > TRAVEL_M)
            value = TRAVEL_M;
        s->y = value;
        s->v = 0.0;
        double hen_y = nh_stimulus(p, STIM_HEN_POS);
        s->above_hen = (hen_y < 0.0) || (s->y >= hen_y - 0.002);
        update_switches(p, s);
        report_position(p, s);
    } else if (index == STIM_HEN_POS) {
        if (value < 0.0) {
            s->touching_hen = false;
            s->had_hen_touch = false;
            s->hen_cleared_reported = false;
            s->hen_max_n = 0.0;
            s->above_hen = true;
        } else {
            s->above_hen = (s->y >= value - 0.002);
        }
    } else if (index == STIM_TOP_BROKEN || index == STIM_BOT_BROKEN || index == STIM_MOTOR_OPEN) {
        update_switches(p, s);
    }
}

const nh_model coop_door = {
    .name = "coop_door",
    .state_size = sizeof(door_state),
    .power = power,
    .wake = wake,
    .stimulus = on_stimulus,
};
