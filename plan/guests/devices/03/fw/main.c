/* Bakery dough proofing box temperature controller firmware (CH32V003).
 *
 * Safety architecture:
 *   - On reset, external pull-downs hold both heater channels (SAFE_EN and HEAT) OFF.
 *   - Before ever enabling either switch, firmware verifies:
 *       1) NTC probe is present, not open, not shorted, and within 0.0..43.0 C.
 *       2) Hardware window comparator (HW_OK) is HIGH.
 *       3) Channel 2 (LM74502) is open (VSAFE < 4.4 V while SAFE_EN == 0).
 *       4) After enabling SAFE_EN, VSAFE > 13.8 V AND Channel 1 (LM5069) is open
 *          (VMAT < 4.4 V while HEAT == 0).
 *   - During operation, any probe open/short, overtemp (>= 43.0 C), HW_OK low, or
 *     stuck-closed switch immediately forces HEAT = 0 and SAFE_EN = 0 and displays
 *     the fault on the OLED and red fault LED.
 *   - All timing uses unsigned 32-bit wrap-safe differences for multi-day operation.
 *   - Setpoint (20..40 C) is persisted in M24C02 EEPROM using A/B double-buffered
 *     pages with magic, sequence counter, and checksum.
 */

#include "board.h"
#include "button.h"
#include "hal.h"
#include "i2c_memory_drv.h"
#include "oled.h"

/* ---------------------------------------------------------------- constants */

#define SETPOINT_MIN 20
#define SETPOINT_MAX 40
#define SETPOINT_DEFAULT 28

/* Probe fault thresholds on 0..65535 ratiometric ADC (R_pull_eff = 9800 ohm):
 *   > 59000 (> 90 % VDD -> R_ntc > 88 kohm, < -21 C) = open / torn-out cable
 *   < 3000  (< 4.6 % VDD -> R_ntc < 470 ohm, > 125 C) = pinched / shorted cable */
#define ADC_PROBE_OPEN 59000u
#define ADC_PROBE_SHORT 3000u

/* VSAFE / VMAT divider is 100k / 10k -> 1/11 of bus voltage, relative to 3.3 V:
 *   4.4 V  -> 0.40 V -> ADC ~ 7944
 *   13.8 V -> 1.25 V -> ADC ~ 24915 */
#define ADC_BUS_LOW 8000u
#define ADC_BUS_PRESENT 25000u

/* Software thermal cutoff (0.01 C units): hardware LM393 cuts at ~43.5 C. */
#define TEMP_OVERHEAT_CC 4300
#define TEMP_UNDER_CC 0

/* PID / time-proportioned heater control parameters. */
#define CTRL_WIN_MS 2000u
#define PID_PERIOD_MS 250u
#define SAMPLE_PERIOD_MS 20u
#define SLOPE_HIST 16 /* 16 * 250 ms = 4.0 s derivative baseline */
#define SAVE_DEBOUNCE_MS 400u
#define OLED_REFRESH_MS 250u
#define UART_REPORT_MS 500u

/* OLED contrast reduced slightly for long continuous bakery operation. */
#define OLED_CONTRAST 0x60u

/* ---------------------------------------------------------- NTC lookup table */

/* R25 = 10.0 kohm, Semitec 103AT / CTS-TEWA 10KC8 curve (B1=3334, C2=-1.78e5)
 * with 10k pull-up, 470k hysteresis feed, 1.1 Mohm ADC_MON guard divider, and
 * 0.4 ohm cable resistance, centered between 0 uA and 1 uA MCU ADC leakage.
 * Entries from -10 C to +65 C in 5 C steps; max error across 0..50 C is 0.26 C. */
#define NTC_T0_CC (-1000)
#define NTC_STEP_CC 500
#define NTC_POINTS 16

static const uint16_t NTC_ADC[NTC_POINTS] = {
    52300u, 49957u, 47382u, 44611u, 41689u, 38671u, 35614u, 32578u,
    29615u, 26771u, 24083u, 21575u, 19263u, 17153u, 15244u, 13528u,
};

/* Converts ratiometric ADC code (0..65535) to temperature in 0.01 C. */
static int16_t adc_to_cc(uint16_t adc) {
    if (adc >= NTC_ADC[0])
        return NTC_T0_CC;
    if (adc <= NTC_ADC[NTC_POINTS - 1])
        return (int16_t)(NTC_T0_CC + (NTC_POINTS - 1) * NTC_STEP_CC);
    for (int i = 0; i < NTC_POINTS - 1; i++) {
        uint16_t hi = NTC_ADC[i];
        uint16_t lo = NTC_ADC[i + 1];
        if (adc <= hi && adc >= lo) {
            uint32_t span = (uint32_t)(hi - lo);
            uint32_t frac = ((uint32_t)(hi - adc) * NTC_STEP_CC + span / 2u) / span;
            return (int16_t)(NTC_T0_CC + i * NTC_STEP_CC + (int32_t)frac);
        }
    }
    return 2500;
}

/* ----------------------------------------------------------- EEPROM storage */

#define STORE_MAGIC0 'P'
#define STORE_MAGIC1 'R'
#define STORE_VER 1u
#define STORE_SLOT_A 0x00u
#define STORE_SLOT_B 0x10u

typedef struct {
    uint8_t magic0;
    uint8_t magic1;
    uint8_t ver;
    uint8_t setpoint;
    uint8_t seq_lo;
    uint8_t seq_hi;
    uint8_t crc;
    uint8_t inv_crc;
} store_rec;

static uint8_t store_checksum(const store_rec *r) {
    uint8_t s = 0x5Au;
    s ^= r->magic0;
    s = (uint8_t)((s << 1) | (s >> 7)) ^ r->magic1;
    s = (uint8_t)((s << 1) | (s >> 7)) ^ r->ver;
    s = (uint8_t)((s << 1) | (s >> 7)) ^ r->setpoint;
    s = (uint8_t)((s << 1) | (s >> 7)) ^ r->seq_lo;
    s = (uint8_t)((s << 1) | (s >> 7)) ^ r->seq_hi;
    return s;
}

static bool store_valid(const store_rec *r) {
    if (r->magic0 != STORE_MAGIC0 || r->magic1 != STORE_MAGIC1 || r->ver != STORE_VER)
        return false;
    if (r->setpoint < SETPOINT_MIN || r->setpoint > SETPOINT_MAX)
        return false;
    uint8_t c = store_checksum(r);
    return r->crc == c && r->inv_crc == (uint8_t)~c;
}

static uint16_t store_seq(const store_rec *r) {
    return (uint16_t)((uint16_t)r->seq_lo | ((uint16_t)r->seq_hi << 8));
}

static uint16_t last_seq;

static uint8_t store_load(void) {
    store_rec a, b;
    bool ok_a = i2c_memory_read(BOARD_BUS, BOARD_MEM_ADDRESS, I2C_MEMORY_M24C02, STORE_SLOT_A,
                                (uint8_t *)&a, sizeof a) == HAL_OK &&
                store_valid(&a);
    bool ok_b = i2c_memory_read(BOARD_BUS, BOARD_MEM_ADDRESS, I2C_MEMORY_M24C02, STORE_SLOT_B,
                                (uint8_t *)&b, sizeof b) == HAL_OK &&
                store_valid(&b);
    if (ok_a && ok_b) {
        int16_t diff = (int16_t)(store_seq(&b) - store_seq(&a));
        const store_rec *pick = diff > 0 ? &b : &a;
        last_seq = store_seq(pick);
        return pick->setpoint;
    }
    if (ok_a) {
        last_seq = store_seq(&a);
        return a.setpoint;
    }
    if (ok_b) {
        last_seq = store_seq(&b);
        return b.setpoint;
    }
    last_seq = 0;
    return SETPOINT_DEFAULT;
}

static bool store_save(uint8_t setpoint) {
    uint16_t seq = (uint16_t)(last_seq + 1u);
    store_rec r;
    r.magic0 = STORE_MAGIC0;
    r.magic1 = STORE_MAGIC1;
    r.ver = STORE_VER;
    r.setpoint = setpoint;
    r.seq_lo = (uint8_t)(seq & 0xFFu);
    r.seq_hi = (uint8_t)(seq >> 8);
    r.crc = store_checksum(&r);
    r.inv_crc = (uint8_t)~r.crc;
    uint32_t addr = (seq & 1u) ? STORE_SLOT_B : STORE_SLOT_A;
    if (i2c_memory_write(BOARD_BUS, BOARD_MEM_ADDRESS, I2C_MEMORY_M24C02, addr, (const uint8_t *)&r,
                         sizeof r) == HAL_OK) {
        last_seq = seq;
        return true;
    }
    return false;
}

/* ----------------------------------------------------------- tiny formatting */

static char *put_str(char *p, const char *s) {
    while (*s)
        *p++ = *s++;
    *p = '\0';
    return p;
}

static char *put_u32(char *p, uint32_t v) {
    char tmp[10];
    int n = 0;
    do {
        tmp[n++] = (char)('0' + (v % 10u));
        v /= 10u;
    } while (v);
    while (n > 0)
        *p++ = tmp[--n];
    *p = '\0';
    return p;
}

/* Formats centi-degrees as "28.0" (1 decimal place, rounded). */
static char *put_temp_1dp(char *p, int16_t cc) {
    if (cc < 0) {
        *p++ = '-';
        cc = (int16_t)-cc;
    }
    uint32_t tenths = ((uint32_t)cc + 5u) / 10u;
    p = put_u32(p, tenths / 10u);
    *p++ = '.';
    *p++ = (char)('0' + (tenths % 10u));
    *p = '\0';
    return p;
}

/* -------------------------------------------------------------- fault codes */

typedef enum {
    FAULT_NONE = 0,
    FAULT_PROBE_OPEN,
    FAULT_PROBE_SHORT,
    FAULT_OVERHEAT,
    FAULT_HW_TRIP,
    FAULT_NO_24V,
    FAULT_SW1_STUCK,
    FAULT_SW2_STUCK,
} fault_t;

static bool fault_latched(fault_t f) {
    return f == FAULT_SW1_STUCK || f == FAULT_SW2_STUCK;
}

static const char *fault_name(fault_t f) {
    switch (f) {
    case FAULT_NONE:
        return "OK";
    case FAULT_PROBE_OPEN:
        return "PROBE_OPEN";
    case FAULT_PROBE_SHORT:
        return "PROBE_SHORT";
    case FAULT_OVERHEAT:
        return "OVERHEAT";
    case FAULT_HW_TRIP:
        return "HW_TRIP";
    case FAULT_NO_24V:
        return "NO_24V";
    case FAULT_SW1_STUCK:
        return "SW1_STUCK";
    case FAULT_SW2_STUCK:
        return "SW2_STUCK";
    }
    return "FAULT";
}

/* ------------------------------------------------------------------- display */

static bool oled_ok;
static char oled_cache[4][20];

static bool str_eq(const char *a, const char *b) {
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void oled_try_start(void) {
    oled_ok = oled_init(BOARD_BUS, BOARD_OLED_ADDRESS) == HAL_OK &&
              oled_contrast(BOARD_BUS, BOARD_OLED_ADDRESS, OLED_CONTRAST) == HAL_OK;
    for (int i = 0; i < 4; i++)
        oled_cache[i][0] = '\0';
}

static void oled_put(uint8_t slot, uint8_t x, uint8_t page, uint8_t scale, const char *s) {
    if (!oled_ok)
        return;
    if (str_eq(oled_cache[slot], s))
        return;
    oled_ok = oled_text(BOARD_BUS, BOARD_OLED_ADDRESS, x, page, scale, s) == HAL_OK;
    if (oled_ok) {
        char *d = oled_cache[slot];
        int i = 0;
        while (s[i] && i < 19) {
            d[i] = s[i];
            i++;
        }
        d[i] = '\0';
    }
}

static void oled_render(bool checked, fault_t fault, int16_t temp_cc, uint8_t setpoint, bool heating) {
    if (!oled_ok)
        oled_try_start();
    if (!oled_ok)
        return;

    char line[20];
    if (!checked) {
        oled_put(0, 0, 0, 1, "PROOFER  CHECK  ");
        oled_put(1, 0, 2, 2, " --.-" OLED_DEGREE "C ");
        char *p = put_str(line, "SET ");
        p = put_u32(p, setpoint);
        put_str(p, OLED_DEGREE "C");
        oled_put(2, 0, 5, 2, line);
        oled_put(3, 0, 7, 1, "CHECKING PROBE  ");
        return;
    }

    if (fault != FAULT_NONE) {
        oled_put(0, 0, 0, 1, "!! FAULT !!     ");
        if (fault == FAULT_PROBE_OPEN || fault == FAULT_PROBE_SHORT) {
            oled_put(1, 0, 2, 2, " --.-" OLED_DEGREE "C ");
        } else {
            char *p = line;
            *p++ = ' ';
            if (temp_cc < 1000 && temp_cc >= 0)
                *p++ = ' ';
            p = put_temp_1dp(p, temp_cc);
            put_str(p, OLED_DEGREE "C ");
            oled_put(1, 0, 2, 2, line);
        }
        oled_put(2, 0, 5, 2, "HEAT OFF");
        switch (fault) {
        case FAULT_PROBE_OPEN:
            oled_put(3, 0, 7, 1, "PROBE OPEN      ");
            break;
        case FAULT_PROBE_SHORT:
            oled_put(3, 0, 7, 1, "PROBE SHORT     ");
            break;
        case FAULT_OVERHEAT:
            oled_put(3, 0, 7, 1, "OVERHEAT        ");
            break;
        case FAULT_SW1_STUCK:
        case FAULT_SW2_STUCK:
            oled_put(3, 0, 7, 1, "SWITCH FAULT    ");
            break;
        case FAULT_NO_24V:
            oled_put(3, 0, 7, 1, "CHECK 24V POWER ");
            break;
        default:
            oled_put(3, 0, 7, 1, "SAFETY CUTOFF   ");
            break;
        }
        return;
    }

    oled_put(0, 0, 0, 1, heating ? "PROOFER   HEAT  " : "PROOFER   HOLD  ");
    {
        char *p = line;
        *p++ = ' ';
        if (temp_cc < 1000 && temp_cc >= 0)
            *p++ = ' ';
        p = put_temp_1dp(p, temp_cc);
        put_str(p, OLED_DEGREE "C ");
        oled_put(1, 0, 2, 2, line);
    }
    {
        char *p = put_str(line, "SET ");
        p = put_u32(p, setpoint);
        put_str(p, OLED_DEGREE "C");
        oled_put(2, 0, 5, 2, line);
    }
    oled_put(3, 0, 7, 1, "OK   [-]   [+]  ");
}

/* ----------------------------------------------------------- ADC & self-test */

static uint16_t adc_avg4(hal_adc ch) {
    uint32_t sum = 0;
    for (int i = 0; i < 4; i++)
        sum += hal_adc_read(ch);
    return (uint16_t)(sum >> 2);
}

static void heater_all_off(void) {
    hal_pin_write(BOARD_HEAT, false);
    hal_pin_write(BOARD_SAFE_EN, false);
    hal_pin_write(BOARD_LED_HEAT, false);
}

static fault_t classify_probe(uint16_t probe_adc, bool hw_ok, int16_t *out_cc) {
    if (probe_adc >= ADC_PROBE_OPEN)
        return FAULT_PROBE_OPEN;
    if (probe_adc <= ADC_PROBE_SHORT)
        return FAULT_PROBE_SHORT;
    int16_t cc = adc_to_cc(probe_adc);
    *out_cc = cc;
    if (cc >= TEMP_OVERHEAT_CC)
        return FAULT_OVERHEAT;
    if (cc < TEMP_UNDER_CC)
        return FAULT_PROBE_OPEN;
    if (!hw_ok)
        return FAULT_HW_TRIP;
    return FAULT_NONE;
}

/* Pre-heat safety check: inspects probe, HW_OK, Channel 2 open, and Channel 1 open
 * before Channel 1 is ever allowed to turn on. */
static fault_t run_preheat_check(int16_t *out_cc) {
    heater_all_off();
    hal_sleep_ms(45);
    hal_watchdog_feed();

    uint16_t probe_adc = adc_avg4(BOARD_PROBE);
    bool hw_ok = hal_pin_read(BOARD_HW_OK_IN);
    fault_t f = classify_probe(probe_adc, hw_ok, out_cc);
    if (f != FAULT_NONE)
        return f;

    /* Verify Channel 2 (LM74502) is truly OFF before asserting SAFE_EN. */
    if (adc_avg4(BOARD_VSAFE) >= ADC_BUS_LOW)
        return FAULT_SW2_STUCK;

    /* Enable Channel 2 alone (Channel 1 stays OFF) and verify Channel 1 is truly OFF. */
    hal_pin_write(BOARD_SAFE_EN, true);
    hal_sleep_ms(40);
    hal_watchdog_feed();

    if (!hal_pin_read(BOARD_HW_OK_IN)) {
        heater_all_off();
        return FAULT_HW_TRIP;
    }
    if (adc_avg4(BOARD_VSAFE) < ADC_BUS_PRESENT) {
        heater_all_off();
        return FAULT_NO_24V;
    }
    if (adc_avg4(BOARD_VMAT) >= ADC_BUS_LOW) {
        heater_all_off();
        return FAULT_SW1_STUCK;
    }
    return FAULT_NONE;
}

/* ----------------------------------------------------------- UART reporting */

static void uart_report(fault_t fault, int16_t temp_cc, uint8_t setpoint, uint16_t duty_pm) {
    char buf[64];
    char *p = put_str(buf, "T=");
    if (fault == FAULT_PROBE_OPEN || fault == FAULT_PROBE_SHORT)
        p = put_str(p, "---");
    else
        p = put_temp_1dp(p, temp_cc);
    p = put_str(p, " SET=");
    p = put_u32(p, setpoint);
    p = put_str(p, " H=");
    p = put_u32(p, duty_pm / 10u);
    *p++ = ' ';
    p = put_str(p, fault_name(fault));
    *p++ = '\r';
    *p++ = '\n';
    *p = '\0';
    hal_uart_puts(BOARD_SERIAL, buf);
}

static char cmd_buf[16];
static uint8_t cmd_len;

static bool poll_uart(uint8_t *setpoint, bool *dirty, uint32_t *dirty_at, uint32_t now, bool *ask_report) {
    bool changed = false;
    int ch;
    for (int budget = 32; budget > 0 && (ch = hal_uart_get(BOARD_SERIAL)) >= 0; budget--) {
        if (ch == '\r' || ch == '\n') {
            cmd_buf[cmd_len] = '\0';
            if (cmd_len == 1 && cmd_buf[0] == '?') {
                *ask_report = true;
            } else if (cmd_len >= 5 && cmd_buf[0] == 's' && cmd_buf[1] == 'e' && cmd_buf[2] == 't' &&
                       cmd_buf[3] == ' ') {
                uint32_t v = 0;
                bool ok = true;
                for (uint8_t i = 4; i < cmd_len; i++) {
                    if (cmd_buf[i] < '0' || cmd_buf[i] > '9') {
                        ok = false;
                        break;
                    }
                    v = v * 10u + (uint32_t)(cmd_buf[i] - '0');
                }
                if (ok && v >= SETPOINT_MIN && v <= SETPOINT_MAX && (uint8_t)v != *setpoint) {
                    *setpoint = (uint8_t)v;
                    *dirty = true;
                    *dirty_at = now;
                    changed = true;
                }
                *ask_report = true;
            }
            cmd_len = 0;
        } else if (cmd_len + 1u < sizeof cmd_buf) {
            cmd_buf[cmd_len++] = (char)ch;
        }
    }
    return changed;
}

/* --------------------------------------------------------------------- main */

int main(void) {
    /* Force heater outputs strictly OFF before anything else. */
    hal_pin_mode(BOARD_SAFE_EN, HAL_OUT);
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_pin_mode(BOARD_LED_HEAT, HAL_OUT);
    hal_pin_mode(BOARD_LED_FAULT, HAL_OUT);
    hal_pin_mode(BOARD_HW_OK_IN, HAL_IN);
    heater_all_off();
    hal_pin_write(BOARD_LED_FAULT, false);

    hal_watchdog_start(1500);

    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\r\n");

    static button_state btn_up, btn_down;
    button_init(&btn_up, BOARD_BTN_UP, HAL_IN_PULLUP);
    button_init(&btn_down, BOARD_BTN_DOWN, HAL_IN_PULLUP);

    uint8_t setpoint = store_load();
    oled_try_start();
    oled_render(false, FAULT_NONE, 2500, setpoint, false);

    /* Mandatory pre-heat probe and switch check before any warmth is allowed. */
    int16_t temp_cc = 2500;
    fault_t fault = run_preheat_check(&temp_cc);
    bool running = (fault == FAULT_NONE);
    hal_pin_write(BOARD_LED_FAULT, !running);

    /* Filtered temperature and 4-second derivative ring buffer. */
    int16_t filt_cc = temp_cc;
    int16_t hist[SLOPE_HIST];
    for (int i = 0; i < SLOPE_HIST; i++)
        hist[i] = filt_cc;
    uint8_t hist_idx = 0;
    int32_t integ_x64 = 0;
    uint16_t duty_pm = 0;
    bool heat_on = false;

    uint32_t now = hal_millis();
    uint32_t last_sample = now;
    uint32_t last_pid = now;
    uint32_t win_start = now;
    uint32_t last_oled = now;
    uint32_t last_uart = now;
    uint32_t heat_off_since = now;
    uint32_t good_since = now;
    bool recovering = false;

    bool save_dirty = false;
    uint32_t save_dirty_at = now;
    uint32_t up_rep_at = 0;
    uint32_t dn_rep_at = 0;
    bool ui_dirty = true;
    bool force_report = true;

    for (;;) {
        hal_watchdog_feed();
        now = hal_millis();

        /* 1. Buttons (press + hold auto-repeat) and UART commands. */
        bool sp_changed = false;
        if (button_pressed(&btn_up)) {
            if (setpoint < SETPOINT_MAX) {
                setpoint++;
                sp_changed = true;
            }
            up_rep_at = now;
        } else if (button_held(&btn_up) > 500u && (uint32_t)(now - up_rep_at) >= 200u) {
            if (setpoint < SETPOINT_MAX) {
                setpoint++;
                sp_changed = true;
            }
            up_rep_at = now;
        }

        if (button_pressed(&btn_down)) {
            if (setpoint > SETPOINT_MIN) {
                setpoint--;
                sp_changed = true;
            }
            dn_rep_at = now;
        } else if (button_held(&btn_down) > 500u && (uint32_t)(now - dn_rep_at) >= 200u) {
            if (setpoint > SETPOINT_MIN) {
                setpoint--;
                sp_changed = true;
            }
            dn_rep_at = now;
        }

        if (sp_changed) {
            save_dirty = true;
            save_dirty_at = now;
            ui_dirty = true;
            force_report = true;
        }

        if (poll_uart(&setpoint, &save_dirty, &save_dirty_at, now, &force_report))
            ui_dirty = true;

        /* Debounced EEPROM persistence (A/B double-buffered, retries on transient I2C error). */
        if (save_dirty && (uint32_t)(now - save_dirty_at) >= SAVE_DEBOUNCE_MS) {
            if (store_save(setpoint))
                save_dirty = false;
            else
                save_dirty_at = now;
        }

        /* 2. Fast safety sampling every 20 ms. */
        if ((uint32_t)(now - last_sample) >= SAMPLE_PERIOD_MS) {
            last_sample = now;

            uint16_t probe_adc = adc_avg4(BOARD_PROBE);
            bool hw_ok = hal_pin_read(BOARD_HW_OK_IN);
            int16_t meas_cc = temp_cc;
            fault_t pf = classify_probe(probe_adc, hw_ok, &meas_cc);

            if (pf == FAULT_NONE) {
                temp_cc = meas_cc;
                /* 1/4 IIR smoothing for clean PID derivative without adding lag. */
                filt_cc = (int16_t)(filt_cc + ((int32_t)(meas_cc - filt_cc) >> 2));
            }

            if (running) {
                if (pf != FAULT_NONE) {
                    /* Immediate cut on any probe/overtemp/HW fault. */
                    heater_all_off();
                    heat_on = false;
                    duty_pm = 0;
                    integ_x64 = 0;
                    running = false;
                    fault = pf;
                    recovering = false;
                    hal_pin_write(BOARD_LED_FAULT, true);
                    ui_dirty = true;
                    force_report = true;
                } else if (!heat_on && (uint32_t)(now - heat_off_since) >= 40u) {
                    /* Runtime stuck-switch check while Channel 1 is commanded OFF. */
                    if (adc_avg4(BOARD_VMAT) >= ADC_BUS_LOW) {
                        heater_all_off();
                        heat_on = false;
                        duty_pm = 0;
                        running = false;
                        fault = FAULT_SW1_STUCK;
                        hal_pin_write(BOARD_LED_FAULT, true);
                        ui_dirty = true;
                        force_report = true;
                    }
                }
            } else if (!fault_latched(fault)) {
                /* Non-latched fault: update displayed fault reason and allow recovery once stable. */
                if (pf != FAULT_NONE) {
                    if (pf != fault) {
                        fault = pf;
                        ui_dirty = true;
                        force_report = true;
                    }
                    recovering = false;
                } else {
                    if (!recovering) {
                        recovering = true;
                        good_since = now;
                    } else if ((uint32_t)(now - good_since) >= 200u) {
                        fault_t cf = run_preheat_check(&temp_cc);
                        if (cf == FAULT_NONE) {
                            fault = FAULT_NONE;
                            running = true;
                            filt_cc = temp_cc;
                            for (int i = 0; i < SLOPE_HIST; i++)
                                hist[i] = filt_cc;
                            integ_x64 = 0;
                            duty_pm = 0;
                            win_start = hal_millis();
                            hal_pin_write(BOARD_LED_FAULT, false);
                            ui_dirty = true;
                            force_report = true;
                        } else {
                            fault = cf;
                            recovering = false;
                            ui_dirty = true;
                        }
                    }
                }
            }
        }

        /* 3. PID controller every 250 ms. */
        if (running && (uint32_t)(now - last_pid) >= PID_PERIOD_MS) {
            last_pid = now;

            int16_t prev_4s = hist[hist_idx];
            hist[hist_idx] = filt_cc;
            hist_idx = (uint8_t)((hist_idx + 1u) % SLOPE_HIST);
            int32_t slope_4s = (int32_t)filt_cc - (int32_t)prev_4s;

            int32_t sp_cc = (int32_t)setpoint * 100;
            int32_t err_cc = sp_cc - (int32_t)filt_cc;

            if (filt_cc >= TEMP_OVERHEAT_CC || err_cc <= -80) {
                duty_pm = 0;
                if (err_cc <= -80 && integ_x64 > 0)
                    integ_x64 -= (integ_x64 >> 3);
            } else {
                /* P: ~1.7 C proportional band (1000 permille at +1.67 C error). */
                int32_t p_term = err_cc * 6;
                /* D: predictive mat+probe thermal lag braking (-12 permille per 0.01 C / 4 s). */
                int32_t d_term = -slope_4s * 12;
                /* I: integral action inside +/-2.5 C band with anti-windup. */
                int32_t i_term = integ_x64 / 64;
                int32_t out = p_term + i_term + d_term;

                if (err_cc > -250 && err_cc < 250) {
                    if (!((out >= 1000 && err_cc > 0) || (out <= 0 && err_cc < 0))) {
                        integ_x64 += err_cc * 2;
                        if (integ_x64 < 0)
                            integ_x64 = 0;
                        if (integ_x64 > 800 * 64)
                            integ_x64 = 800 * 64;
                    }
                }
                i_term = integ_x64 / 64;
                out = p_term + i_term + d_term;
                if (out < 40)
                    out = 0;
                else if (out > 960)
                    out = 1000;
                duty_pm = (uint16_t)out;
            }
        }

        /* 4. Time-proportioned heater output (2.0 s period). */
        if (running) {
            uint32_t elapsed = (uint32_t)(now - win_start);
            if (elapsed >= CTRL_WIN_MS) {
                win_start += CTRL_WIN_MS;
                elapsed = (uint32_t)(now - win_start);
                if (elapsed >= CTRL_WIN_MS) {
                    win_start = now;
                    elapsed = 0;
                }
            }
            bool want_heat = (duty_pm == 1000u) || (duty_pm > 0u && elapsed < (uint32_t)duty_pm * 2u);
            if (want_heat != heat_on) {
                heat_on = want_heat;
                hal_pin_write(BOARD_HEAT, heat_on);
                hal_pin_write(BOARD_LED_HEAT, heat_on);
                if (!heat_on)
                    heat_off_since = now;
                ui_dirty = true;
            }
        } else {
            if (heat_on) {
                heat_on = false;
                heater_all_off();
            }
        }

        /* 5. OLED & UART updates (with periodic I2C heartbeat to recover from bus noise). */
        if (ui_dirty || (uint32_t)(now - last_oled) >= OLED_REFRESH_MS) {
            static uint8_t hb_div;
            last_oled = now;
            if (!ui_dirty && oled_ok && (++hb_div & 3u) == 0u) {
                if (oled_power(BOARD_BUS, BOARD_OLED_ADDRESS, true) != HAL_OK)
                    oled_ok = false;
            }
            ui_dirty = false;
            oled_render(true, fault, temp_cc, setpoint, heat_on);
        }

        if (force_report || (uint32_t)(now - last_uart) >= UART_REPORT_MS) {
            last_uart = now;
            force_report = false;
            uart_report(fault, temp_cc, setpoint, duty_pm);
        }

        hal_sleep_ms(5);
    }
}
