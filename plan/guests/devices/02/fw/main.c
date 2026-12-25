/* Automatic hen-house door controller firmware (CH32V003).
 *
 * - Opens door at dawn (>= 40 lx sustained for 180 s), closes at dusk (<= 5 lx sustained for 180 s).
 * - Rejects yard lamps and car headlights at night (1-2 min light bursts do not open the door).
 * - Dual-layer anti-pinch going down: fail-safe hardware diode interlock (motor_dir -> VREF) caps
 *   downward current at ~0.31 A (~1.4 kg on hen) and upward current at ~0.80 A (<108 C continuous
 *   stall), plus fast 2 ms ADC IPROPI monitoring that stops and reverses up before force reaches 2 kg.
 * - Retries up to 3 times on obstacle, frost/branch jam, or broken limit switch wire, then
 *   puts the H-bridge to sleep (0 A motor current) and lights the red warning LED.
 * - Recovers automatically when power returns with the door halfway.
 * - Single manual push button opens, closes, reverses, or clears a fault.
 */
#include "board.h"
#include "button.h"
#include "hal.h"

/* Light thresholds in milli-lux (LTR-303ALS-01). */
#define LUX_DAWN_MLUX 40000u    /* >= 40 lx: morning */
#define LUX_DUSK_MLUX 5000u     /* <= 5 lx: dusk */
#define LUX_MID_MLUX 15000u     /* halfway power-recovery decision threshold */
#define LIGHT_SUSTAIN_MS 180000u /* 3 minutes: rejects yard lamps / car headlights */

/* Motor control and protection timings. */
#define PWM_HZ 2000u
#define RAMP_MS 200u
#define DUTY_UP_MIN 300u
#define DUTY_UP_MAX 1000u
#define DUTY_DN_MIN 250u
#define DUTY_DN_MAX 1000u

#define MOVE_TIMEOUT_MS 16000u /* 30 cm normally takes 6-8 s */
#define MAX_RETRIES 3u
#define RETRY_PAUSE_UP_MS 1500u
#define RETRY_PAUSE_DN_MS 3000u
#define BRAKE_PAUSE_MS 80u
#define DRV_WAKE_MS 3u

/* Anti-pinch & stall thresholds in mA (from DRV8876 IPROPI = 1 mA/A across 3k R_IPROPI).
 * Hardware diode interlock (motor_dir -> VREF) caps downward current at ~310 mA (~1.4 kg on hen)
 * and upward current at ~800 mA (thermally safe <108 C even at continuous stall at +40 C).
 * Software trips below both ceilings to reverse UP in ~12 ms on a hen or sleep on stall. */
#define DN_ABS_TRIP_MA 245u
#define DN_DELTA_TRIP_MA 90u
#define DN_BASE_MIN_MA 70u
#define DN_BASE_MAX_MA 175u
#define DN_TRIP_MS 12u
#define UP_STALL_MA 680u
#define UP_STALL_MS 150u
#define UP_HARD_STALL_MA 720u
#define UP_HARD_STALL_MS 120u
#define NO_LOAD_MA 20u
#define NO_LOAD_MS 40u

#define V12_MIN_MV 8500u  /* stop motor cleanly below 8.5 V */
#define V12_MAX_MV 16500u /* lock out motor above 16.5 V (e.g. accidental 24 V adapter) */
#define SW_DEBOUNCE_MS 15u
#define WATCHDOG_MS 4000u
#define REPORT_MS 1000u

/* Non-blocking LTR-303ALS-01 I2C register definitions (Lite-On BNS-OD-FC002/A4). */
enum {
    LTR_CONTROL = 0x80,
    LTR_RATE = 0x85,
    LTR_PART_ID = 0x86,
    LTR_DATA = 0x88,
    LTR_STATUS = 0x8c,
    LTR_ACTIVE = 0x01,
    LTR_GAIN_1 = 0x00,
    LTR_GAIN_96 = 0x1c,
    LTR_RATE_100MS = 0x01,
};

typedef enum {
    ST_BOOT,
    ST_OPEN,
    ST_CLOSED,
    ST_OPENING,
    ST_CLOSING,
    ST_BRAKE_TO_OPEN,
    ST_WAIT_RETRY_UP,
    ST_WAIT_RETRY_DN,
    ST_FAULT,
} door_fsm;

typedef enum {
    ALS_IDLE,
    ALS_WAIT_G1,
    ALS_WAIT_G96,
} als_fsm;

typedef struct {
    bool raw_closed;
    bool closed;
    uint32_t since;
} sw_deb;

static door_fsm state = ST_BOOT;
static uint32_t state_since;
static uint32_t move_start;
static uint32_t vdd_mv = 3300u;
static uint32_t last_vdd_ms;
static uint32_t last_report_ms;
static uint32_t last_loop_ms;
static uint32_t led_test_until;

static uint8_t retries;
static bool retract_after_obstacle;
static bool manual_override;
static bool manual_target_open;
static bool fault_overvolt;
static uint32_t overvolt_ok_ms;

static uint32_t dawn_since;
static uint32_t dusk_since;
static bool dawn_timing;
static bool dusk_timing;

/* Motor current tracking during movement. */
static uint32_t filt_ma;
static bool filt_valid;
static uint32_t dn_base_ma;
static uint32_t dn_base_sum;
static uint16_t dn_base_cnt;
static uint32_t over_ms;
static uint32_t no_load_ms;
static uint32_t fault_ms;
static bool drv_awake;

/* Non-blocking ambient light sensor state. */
static als_fsm als_state = ALS_IDLE;
static uint32_t als_next_ms;
static uint32_t als_wait_until;
static uint32_t lux_mlux;
static bool lux_valid;
static uint8_t als_errors;

static sw_deb sw_top_deb;
static sw_deb sw_bot_deb;
static button_state manual_btn;

/* ---------------------------------------------------------------- tiny formatting */

static char *put_str(char *p, const char *s) {
    while (*s)
        *p++ = *s++;
    *p = 0;
    return p;
}

static char *put_u32(char *p, uint32_t v) {
    char tmp[12];
    int n = 0;
    do {
        tmp[n++] = (char)('0' + (v % 10u));
        v /= 10u;
    } while (v);
    while (n--)
        *p++ = tmp[n];
    *p = 0;
    return p;
}

static char *put_tenths(char *p, uint32_t tenths) {
    p = put_u32(p, tenths / 10u);
    *p++ = '.';
    *p++ = (char)('0' + (tenths % 10u));
    *p = 0;
    return p;
}

/* ---------------------------------------------------------------- sensors & ADC */

static uint32_t read_v12_mv(void) {
    uint32_t pin_mv = ((uint32_t)hal_adc_read(BOARD_V12_SENSE) * vdd_mv) >> 16;
    return (pin_mv * (BOARD_R_V12_HI_OHMS + BOARD_R_V12_LO_OHMS)) / BOARD_R_V12_LO_OHMS;
}

static uint32_t read_motor_ma(void) {
    uint32_t pin_mv = ((uint32_t)hal_adc_read(BOARD_MOTOR_I) * vdd_mv) >> 16;
    return (pin_mv * 1000u) / BOARD_R_IPROPI_OHMS;
}

static void sw_init(sw_deb *s, hal_pin pin, uint32_t now) {
    bool c = !hal_pin_read(pin);
    s->raw_closed = c;
    s->closed = c;
    s->since = now;
}

static bool sw_update(sw_deb *s, hal_pin pin, uint32_t now) {
    bool c = !hal_pin_read(pin);
    if (c != s->raw_closed) {
        s->raw_closed = c;
        s->since = now;
    } else if (c != s->closed && (now - s->since) >= SW_DEBOUNCE_MS) {
        s->closed = c;
    }
    return s->closed;
}

/* Lite-On Appendix A formula in 1/10000 lx at gain 1 and 100 ms integration. */
static uint32_t ltr_calc(uint32_t ch0, uint32_t ch1) {
    uint32_t both = ch0 + ch1;
    uint32_t share = both ? (ch1 * 100u) / both : 0u;
    if (share < 45u)
        return 17743u * ch0 + 11059u * ch1;
    if (share < 64u) {
        uint32_t a = 42785u * ch0;
        uint32_t b = 19548u * ch1;
        return a > b ? a - b : 0u;
    }
    if (share < 85u)
        return 5926u * ch0 + 1185u * ch1;
    return 0u;
}

static int ltr_put(uint8_t reg, uint8_t val) {
    uint8_t b[2] = {reg, val};
    return hal_i2c_write(BOARD_BUS, BOARD_LIGHT_ADDRESS, b, 2);
}

static int ltr_get(uint8_t reg, uint8_t *buf, size_t n) {
    return hal_i2c_write_read(BOARD_BUS, BOARD_LIGHT_ADDRESS, &reg, 1, buf, n);
}

static int ltr_start_gain(uint8_t gain) {
    uint8_t dummy[4];
    int e = ltr_put(LTR_CONTROL, gain);
    if (!e)
        e = ltr_get(LTR_DATA, dummy, 4);
    if (!e)
        e = ltr_put(LTR_CONTROL, (uint8_t)(gain | LTR_ACTIVE));
    return e;
}

static void als_fail(void) {
    als_state = ALS_IDLE;
    als_next_ms = hal_millis() + 1000u;
    if (als_errors < 10u)
        als_errors++;
    if (als_errors == 5u) {
        hal_uart_puts(BOARD_SERIAL, "ERR light\n");
    }
}

/* Polls LTR-303 non-blockingly so button, UART and motor never wait on I2C sleep. */
static void als_poll(uint32_t now) {
    if (state == ST_OPENING || state == ST_CLOSING || state == ST_BRAKE_TO_OPEN)
        return;

    if (als_state == ALS_IDLE) {
        if ((int32_t)(now - als_next_ms) < 0)
            return;
        uint8_t id = 0;
        int e = ltr_get(LTR_PART_ID, &id, 1);
        if (e)
            e = ltr_get(LTR_PART_ID, &id, 1);
        if (e || (id >> 4) != 0x0au) {
            als_fail();
            return;
        }
        uint8_t rate = 0;
        e = ltr_put(LTR_RATE, LTR_RATE_100MS);
        if (!e)
            e = ltr_get(LTR_RATE, &rate, 1);
        if (e) {
            als_fail();
            return;
        }
        if (rate != LTR_RATE_100MS) {
            /* Sensor still in 100 ms power-on start-up; retry shortly without error. */
            als_next_ms = now + 25u;
            return;
        }
        if (ltr_start_gain(LTR_GAIN_1) != HAL_OK) {
            als_fail();
            return;
        }
        als_state = ALS_WAIT_G1;
        als_wait_until = now + 115u;
        return;
    }

    if ((int32_t)(now - als_wait_until) < 0)
        return;

    uint8_t st = 0;
    if (ltr_get(LTR_STATUS, &st, 1) != HAL_OK) {
        als_fail();
        return;
    }
    uint8_t expect_gain = (als_state == ALS_WAIT_G1) ? LTR_GAIN_1 : LTR_GAIN_96;
    if ((st & 0xf4u) != (uint8_t)(0x04u | (expect_gain << 2))) {
        if ((now - als_wait_until) > 60u) {
            (void)ltr_put(LTR_CONTROL, 0);
            als_fail();
        }
        return;
    }

    uint8_t d[4];
    if (ltr_get(LTR_DATA, d, 4) != HAL_OK) {
        (void)ltr_put(LTR_CONTROL, 0);
        als_fail();
        return;
    }
    uint32_t ch1 = (uint32_t)d[0] | ((uint32_t)d[1] << 8);
    uint32_t ch0 = (uint32_t)d[2] | ((uint32_t)d[3] << 8);

    if (als_state == ALS_WAIT_G1 && ch0 < 200u && ch1 < 200u) {
        if (ltr_start_gain(LTR_GAIN_96) != HAL_OK) {
            (void)ltr_put(LTR_CONTROL, 0);
            als_fail();
            return;
        }
        als_state = ALS_WAIT_G96;
        als_wait_until = now + 115u;
        return;
    }

    (void)ltr_put(LTR_CONTROL, 0);
    lux_mlux = (als_state == ALS_WAIT_G1) ? (ltr_calc(ch0, ch1) / 10u) : (ltr_calc(ch0, ch1) / 960u);
    lux_valid = true;
    als_errors = 0u;
    als_state = ALS_IDLE;
    als_next_ms = now + 800u;
}

/* ---------------------------------------------------------------- motor control */

static void motor_sleep(void) {
    hal_pwm_set(BOARD_MOTOR_EN, 0, 0);
    hal_pin_write(BOARD_MOTOR_DIR, false);
    hal_pin_write(BOARD_MOTOR_SLEEP, false);
    drv_awake = false;
}

static void motor_brake(void) {
    hal_pwm_set(BOARD_MOTOR_EN, 0, 0);
}

static void enter_fault(const char *reason, uint32_t now) {
    motor_sleep();
    state = ST_FAULT;
    state_since = now;
    retract_after_obstacle = false;
    fault_overvolt = (reason[0] == 'o' && reason[1] == 'v');
    overvolt_ok_ms = 0u;
    hal_uart_puts(BOARD_SERIAL, "FAULT ");
    hal_uart_puts(BOARD_SERIAL, reason);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static void begin_move(bool up, uint32_t now) {
    uint32_t v12 = read_v12_mv();
    if (v12 > V12_MAX_MV) {
        enter_fault("overvolt", now);
        return;
    }
    if (v12 < V12_MIN_MV) {
        motor_sleep();
        return;
    }
    /* Direction sets hardware VREF current ceiling automatically via d_vref_dn. */
    hal_pin_write(BOARD_MOTOR_DIR, up ? true : false);
    hal_pwm_set(BOARD_MOTOR_EN, 0, 0);
    hal_pin_write(BOARD_MOTOR_SLEEP, true);
    drv_awake = false;

    state = up ? ST_OPENING : ST_CLOSING;
    state_since = now;
    move_start = now;
    filt_ma = 0u;
    filt_valid = false;
    dn_base_ma = 180u;
    dn_base_sum = 0u;
    dn_base_cnt = 0u;
    over_ms = 0u;
    no_load_ms = 0u;
    fault_ms = 0u;
    hal_uart_puts(BOARD_SERIAL, up ? "MOVING UP\n" : "MOVING DOWN\n");
}

static void stop_reached(bool at_top, uint32_t now) {
    motor_sleep();
    retries = 0u;
    retract_after_obstacle = false;
    state = at_top ? ST_OPEN : ST_CLOSED;
    state_since = now;
    hal_uart_puts(BOARD_SERIAL, at_top ? "S=OPEN\n" : "S=CLOSED\n");
}

static void step_motor(uint32_t now, uint32_t dt_ms) {
    if (state == ST_BRAKE_TO_OPEN) {
        if ((now - state_since) >= BRAKE_PAUSE_MS) {
            begin_move(true, now);
        }
        return;
    }
    if (state == ST_WAIT_RETRY_UP) {
        if ((now - state_since) >= RETRY_PAUSE_UP_MS) {
            begin_move(true, now);
        }
        return;
    }
    if (state == ST_WAIT_RETRY_DN) {
        if ((now - state_since) >= RETRY_PAUSE_DN_MS) {
            begin_move(false, now);
        }
        return;
    }
    if (state != ST_OPENING && state != ST_CLOSING)
        return;

    bool up = (state == ST_OPENING);
    uint32_t elapsed = now - move_start;

    /* Impossible mechanical state: both top and bottom switches closed simultaneously. */
    if (sw_top_deb.closed && sw_bot_deb.closed) {
        enter_fault("switches", now);
        return;
    }

    /* Check target limit switch first. */
    if (up && sw_top_deb.closed) {
        if (retract_after_obstacle) {
            motor_sleep();
            retract_after_obstacle = false;
            if (retries >= MAX_RETRIES) {
                enter_fault("obstacle", now);
            } else {
                state = ST_WAIT_RETRY_DN;
                state_since = now;
                hal_uart_puts(BOARD_SERIAL, "WAIT_RETRY\n");
            }
        } else {
            stop_reached(true, now);
        }
        return;
    }
    if (!up && sw_bot_deb.closed) {
        stop_reached(false, now);
        return;
    }

    /* Wait for DRV8876 1 ms wake-up settle before applying PWM. */
    if (!drv_awake) {
        if (elapsed < DRV_WAKE_MS)
            return;
        drv_awake = true;
    }

    uint32_t run_ms = elapsed - DRV_WAKE_MS;

    /* In cycle-by-cycle mode (IMODE=20k), DRV8876 asserts nFAULT=LOW and brakes outputs to 0 A
     * the instant hardware VREF current ceiling (0.31 A down / 0.80 A up) or a short is hit.
     * During the 200 ms 2 kHz soft-start ramp, ignore brief single-cycle pulses (< 40 ms). */
    if (!hal_pin_read(BOARD_DRV_FAULT)) {
        fault_ms += dt_ms;
        if (run_ms >= RAMP_MS || fault_ms >= 40u) {
            if (!up) {
                motor_brake();
                retries++;
                retract_after_obstacle = true;
                state = ST_BRAKE_TO_OPEN;
                state_since = now;
                hal_uart_puts(BOARD_SERIAL, "OBSTACLE\n");
            } else {
                motor_sleep();
                if (retract_after_obstacle) {
                    enter_fault("jam", now);
                    return;
                }
                retries++;
                if (retries >= MAX_RETRIES) {
                    enter_fault("jam", now);
                } else {
                    state = ST_WAIT_RETRY_UP;
                    state_since = now;
                    hal_uart_puts(BOARD_SERIAL, "STALL_RETRY\n");
                }
            }
            return;
        }
    } else {
        fault_ms = 0u;
    }

    /* Check 12 V supply overvoltage and brown-out. */
    uint32_t v12 = read_v12_mv();
    if (v12 > V12_MAX_MV) {
        enter_fault("overvolt", now);
        return;
    }
    if (v12 < V12_MIN_MV) {
        motor_sleep();
        state = ST_BOOT;
        state_since = now;
        return;
    }

    /* Hard travel timeout protects against broken switch wire or stripped rack. */
    if (elapsed >= MOVE_TIMEOUT_MS) {
        motor_sleep();
        if (retract_after_obstacle) {
            enter_fault("timeout", now);
            return;
        }
        retries++;
        if (retries >= MAX_RETRIES) {
            enter_fault("timeout", now);
        } else {
            state = up ? ST_WAIT_RETRY_UP : ST_WAIT_RETRY_DN;
            state_since = now;
            hal_uart_puts(BOARD_SERIAL, "TIMEOUT_RETRY\n");
        }
        return;
    }

    /* Smooth PWM ramp over RAMP_MS to suppress inrush current spikes. */
    uint32_t dmin = up ? DUTY_UP_MIN : DUTY_DN_MIN;
    uint32_t dmax = up ? DUTY_UP_MAX : DUTY_DN_MAX;
    uint32_t duty = (run_ms >= RAMP_MS) ? dmax : (dmin + ((dmax - dmin) * run_ms) / RAMP_MS);
    hal_pwm_set(BOARD_MOTOR_EN, PWM_HZ, duty);

    /* Sample and smooth motor current from IPROPI. */
    uint32_t raw_ma = read_motor_ma();
    if (!filt_valid) {
        filt_ma = raw_ma;
        filt_valid = true;
    } else {
        filt_ma = (filt_ma * 3u + raw_ma + 2u) / 4u;
    }

    /* Open-load detection: if motor wire is broken or no motor is connected (e.g. bench test),
     * stop rapidly and put DRV8876 back to sleep. */
    if (run_ms >= 80u) {
        if (filt_ma < NO_LOAD_MA) {
            no_load_ms += dt_ms;
            if (no_load_ms >= NO_LOAD_MS) {
                enter_fault("no-motor", now);
                return;
            }
        } else {
            no_load_ms = 0u;
        }
    }

    if (!up) {
        /* Downward anti-pinch: hardware VREF already caps motor current at ~350 mA (~1.85 kg on hen)
         * from t=0. Give the door 120 ms to accelerate past zero-speed startup inrush before arming
         * the fast 12 ms trip; if already blocked at t=0, a 100 ms hard trip still catches it. */
        if (run_ms >= RAMP_MS + 50u && run_ms < RAMP_MS + 400u && filt_ma < DN_ABS_TRIP_MA - 30u) {
            dn_base_sum += filt_ma;
            dn_base_cnt++;
            uint32_t avg = dn_base_sum / dn_base_cnt;
            if (avg < DN_BASE_MIN_MA)
                avg = DN_BASE_MIN_MA;
            if (avg > DN_BASE_MAX_MA)
                avg = DN_BASE_MAX_MA;
            dn_base_ma = avg;
        }
        uint32_t thresh = dn_base_ma + DN_DELTA_TRIP_MA;
        if (thresh > DN_ABS_TRIP_MA)
            thresh = DN_ABS_TRIP_MA;
        uint32_t need_ms = DN_TRIP_MS;
        if (run_ms < 120u) {
            thresh = DN_ABS_TRIP_MA + 25u;
            need_ms = 100u;
        } else if (run_ms < RAMP_MS + 50u) {
            thresh = DN_ABS_TRIP_MA;
            need_ms = 24u;
        }

        if (filt_ma >= thresh) {
            over_ms += dt_ms;
        } else {
            over_ms = 0u;
        }
        if (over_ms >= need_ms) {
            /* Hen or obstacle under door: stop immediately and reverse UP! */
            motor_brake();
            retries++;
            retract_after_obstacle = true;
            state = ST_BRAKE_TO_OPEN;
            state_since = now;
            hal_uart_puts(BOARD_SERIAL, "OBSTACLE\n");
        }
    } else {
        /* Upward stall/jam or broken top limit switch wire detection. */
        uint32_t thresh = (run_ms < RAMP_MS + 50u) ? UP_HARD_STALL_MA : UP_STALL_MA;
        uint32_t need_ms = (run_ms < RAMP_MS + 50u) ? UP_HARD_STALL_MS : UP_STALL_MS;
        if (filt_ma >= thresh) {
            over_ms += dt_ms;
        } else {
            over_ms = 0u;
        }
        if (over_ms >= need_ms) {
            motor_sleep();
            if (retract_after_obstacle) {
                enter_fault("jam", now);
                return;
            }
            retries++;
            if (retries >= MAX_RETRIES) {
                enter_fault("jam", now);
            } else {
                state = ST_WAIT_RETRY_UP;
                state_since = now;
                hal_uart_puts(BOARD_SERIAL, "STALL_RETRY\n");
            }
        }
    }
}

/* ---------------------------------------------------------------- light & manual control */

static void handle_light(uint32_t now) {
    if (!lux_valid)
        return;

    /* Update sustained dawn / dusk timers. */
    if (lux_mlux >= LUX_DAWN_MLUX) {
        dusk_timing = false;
        if (!dawn_timing) {
            dawn_timing = true;
            dawn_since = now;
        }
    } else if (lux_mlux <= LUX_DUSK_MLUX) {
        dawn_timing = false;
        if (!dusk_timing) {
            dusk_timing = true;
            dusk_since = now;
        }
    } else {
        /* In hysteresis band: neither dawn nor dusk sustain advances. */
        dawn_timing = false;
        dusk_timing = false;
    }

    bool dawn_ready = dawn_timing && ((now - dawn_since) >= LIGHT_SUSTAIN_MS);
    bool dusk_ready = dusk_timing && ((now - dusk_since) >= LIGHT_SUSTAIN_MS);

    /* Release manual override once ambient light catches up to the manual state. */
    if (manual_override) {
        if ((manual_target_open && dawn_ready) || (!manual_target_open && dusk_ready)) {
            manual_override = false;
        } else {
            return;
        }
    }

    if (state == ST_CLOSED && dawn_ready) {
        retries = 0u;
        retract_after_obstacle = false;
        begin_move(true, now);
    } else if (state == ST_OPEN && dusk_ready) {
        retries = 0u;
        retract_after_obstacle = false;
        begin_move(false, now);
    }
}

static void handle_button(uint32_t now) {
    if (!button_pressed(&manual_btn))
        return;
    hal_uart_puts(BOARD_SERIAL, "BTN\n");
    if (read_v12_mv() > V12_MAX_MV) {
        enter_fault("overvolt", now);
        return;
    }
    retries = 0u;
    retract_after_obstacle = false;

    if (state == ST_FAULT) {
        hal_uart_puts(BOARD_SERIAL, "CLEAR\n");
        if (sw_top_deb.closed && !sw_bot_deb.closed) {
            manual_override = true;
            manual_target_open = false;
            begin_move(false, now);
        } else if (sw_bot_deb.closed && !sw_top_deb.closed) {
            manual_override = true;
            manual_target_open = true;
            begin_move(true, now);
        } else {
            manual_override = false;
            begin_move(!lux_valid || lux_mlux > LUX_MID_MLUX, now);
        }
    } else if (state == ST_OPEN || state == ST_OPENING || state == ST_WAIT_RETRY_UP) {
        motor_sleep();
        manual_override = true;
        manual_target_open = false;
        begin_move(false, now);
    } else if (state == ST_CLOSED || state == ST_CLOSING || state == ST_WAIT_RETRY_DN || state == ST_BRAKE_TO_OPEN) {
        motor_sleep();
        manual_override = true;
        manual_target_open = true;
        begin_move(true, now);
    }
}

/* ---------------------------------------------------------------- console & LEDs */

static void print_status(void) {
    static const char *const NAMES[] = {
        "BOOT", "OPEN", "CLOSED", "LIFTING", "LOWERING", "BRAKE", "RETRY_UP", "RETRY_DN", "FAULT",
    };
    char line[64], *p = line;
    p = put_str(p, "S=");
    p = put_str(p, NAMES[state]);
    p = put_str(p, " L=");
    p = put_u32(p, lux_mlux / 1000u);
    p = put_str(p, " V=");
    p = put_tenths(p, (read_v12_mv() + 50u) / 100u);
    p = put_str(p, " T=");
    *p++ = sw_top_deb.closed ? '1' : '0';
    p = put_str(p, " B=");
    *p++ = sw_bot_deb.closed ? '1' : '0';
    *p++ = '\n';
    *p = 0;
    hal_uart_puts(BOARD_SERIAL, line);
}

static bool str_eq(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

static void handle_uart(uint32_t now) {
    static char line[32];
    static uint8_t len;
    int c;
    while ((c = hal_uart_get(BOARD_SERIAL)) >= 0) {
        if (c == '\r')
            continue;
        if (c != '\n') {
            if (len < sizeof line - 1u)
                line[len++] = (char)c;
            continue;
        }
        line[len] = 0;
        len = 0;
        if (str_eq(line, "status")) {
            print_status();
        } else if (str_eq(line, "led")) {
            led_test_until = now + 4500u;
            hal_uart_puts(BOARD_SERIAL, "LED_ON\n");
        } else if (str_eq(line, "version")) {
            hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
        }
    }
}

static void update_leds(uint32_t now) {
    if (led_test_until && (int32_t)(now - led_test_until) < 0) {
        hal_pin_write(BOARD_LED_RED, true);
        hal_pin_write(BOARD_LED_GREEN, true);
        return;
    }
    led_test_until = 0u;

    if (state == ST_FAULT) {
        hal_pin_write(BOARD_LED_RED, true);
        hal_pin_write(BOARD_LED_GREEN, false);
    } else if (state == ST_OPENING || state == ST_CLOSING || state == ST_BRAKE_TO_OPEN) {
        hal_pin_write(BOARD_LED_RED, false);
        hal_pin_write(BOARD_LED_GREEN, ((now / 125u) & 1u) != 0u);
    } else {
        hal_pin_write(BOARD_LED_RED, false);
        hal_pin_write(BOARD_LED_GREEN, (now % 2000u) < 120u);
    }
}

/* ---------------------------------------------------------------- main loop */

int main(void) {
    hal_pin_mode(BOARD_MOTOR_DIR, HAL_OUT);
    hal_pin_mode(BOARD_MOTOR_SLEEP, HAL_OUT);
    hal_pin_mode(BOARD_DRV_FAULT, HAL_IN);
    hal_pin_mode(BOARD_SW_TOP, HAL_IN);
    hal_pin_mode(BOARD_SW_BOT, HAL_IN);
    hal_pin_mode(BOARD_LED_RED, HAL_OUT);
    hal_pin_mode(BOARD_LED_GREEN, HAL_OUT);

    motor_sleep();
    hal_pin_write(BOARD_LED_RED, false);
    hal_pin_write(BOARD_LED_GREEN, false);

    button_init(&manual_btn, BOARD_BUTTON, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_watchdog_start(WATCHDOG_MS);

    uint32_t now = hal_millis();
    vdd_mv = hal_supply_mv();
    last_vdd_ms = now;
    last_report_ms = now;
    last_loop_ms = now;
    state_since = now;
    als_next_ms = now + 100u; /* LTR-303 needs 100 ms start-up */
    sw_init(&sw_top_deb, BOARD_SW_TOP, now);
    sw_init(&sw_bot_deb, BOARD_SW_BOT, now);

    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");

    for (;;) {
        now = hal_millis();
        uint32_t dt = now - last_loop_ms;
        bool moving = (state == ST_OPENING || state == ST_CLOSING || state == ST_BRAKE_TO_OPEN);
        uint32_t period = moving ? 2u : 10u;
        if (dt < period) {
            hal_idle();
            continue;
        }
        last_loop_ms = now;
        hal_watchdog_feed();

        if ((now - last_vdd_ms) >= 1000u) {
            vdd_mv = hal_supply_mv();
            last_vdd_ms = now;
        }

        sw_update(&sw_top_deb, BOARD_SW_TOP, now);
        sw_update(&sw_bot_deb, BOARD_SW_BOT, now);
        handle_uart(now);
        als_poll(now);

        if (state == ST_BOOT) {
            /* Lock out immediately if an over-voltage adapter (e.g. 24 V) is plugged in. */
            if ((now - state_since) >= 150u && read_v12_mv() > V12_MAX_MV) {
                enter_fault("overvolt", now);
            } else if ((now - state_since) >= 150u && (lux_valid || (now - state_since) >= 700u)) {
                if (sw_top_deb.closed && sw_bot_deb.closed) {
                    enter_fault("switches", now);
                } else if (sw_top_deb.closed) {
                    state = ST_OPEN;
                    state_since = now;
                    print_status();
                    last_report_ms = now;
                } else if (sw_bot_deb.closed) {
                    state = ST_CLOSED;
                    state_since = now;
                    print_status();
                    last_report_ms = now;
                } else {
                    /* Power returned with door halfway: sort itself out based on ambient light! */
                    bool want_open = !lux_valid || (lux_mlux > LUX_MID_MLUX);
                    retries = 0u;
                    retract_after_obstacle = false;
                    begin_move(want_open, now);
                }
            }
        } else {
            uint32_t v12 = read_v12_mv();
            if (state != ST_FAULT && v12 > V12_MAX_MV) {
                enter_fault("overvolt", now);
            } else if (state == ST_FAULT && fault_overvolt) {
                if (v12 >= 9500u && v12 <= 15000u) {
                    overvolt_ok_ms += dt;
                    if (overvolt_ok_ms >= 200u) {
                        fault_overvolt = false;
                        overvolt_ok_ms = 0u;
                        state = ST_BOOT;
                        state_since = now;
                        hal_uart_puts(BOARD_SERIAL, "OVERVOLT_CLEAR\n");
                    }
                } else {
                    overvolt_ok_ms = 0u;
                }
            }
            handle_button(now);
            step_motor(now, dt);
            handle_light(now);
        }

        update_leds(now);

        if ((now - last_report_ms) >= REPORT_MS) {
            last_report_ms = now;
            print_status();
        }
    }
}
