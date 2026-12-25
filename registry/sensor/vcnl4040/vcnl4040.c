/* Vishay VCNL4040 behavioral model after Doc. 84274 Rev. 2.0 (20-Jan-2026).
 *
 * Models:
 *   - 16-bit LSB-first I2C word read/write protocol at fixed 7-bit address 0x60 (pp. 8-11)
 *   - Register map 0x00..0x0C with exact power-on defaults (ALS_SD=1, PS_SD=1, Device ID 0x0186)
 *   - ALS integration timing and illuminance scaling per Table 14 (p. 12: 80/160/320/640 ms,
 *     0.10/0.05/0.025/0.0125 lx/step); ALS_DATA stays at its prior value (0 after POR) until an
 *     integration window completes
 *   - Proximity 12-bit/16-bit readout scaling with LED_I, PS_IT, PS_CANC, and pin 2/5 cathode linkage
 *   - Open-drain active-low INT output and read-to-clear INT_Flag register (0x0B MSB).
 */
#include "nh_model.h"
#include <math.h>

#define VCNL_ID_WORD 0x0186u
#define TICK_PERIOD (5 * NH_MS) /* Periodic sampling tick for PS updates and INT evaluation */

static const double LED_CURRENT_MA[8] = {50.0, 75.0, 100.0, 120.0, 140.0, 160.0, 180.0, 200.0};
static const double DUTY_DIV[4] = {40.0, 80.0, 160.0, 320.0};
static const double PS_IT_SCALE[8] = {1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 8.0};
static const double ALS_LUX_PER_STEP[4] = {0.10, 0.05, 0.025, 0.0125};
static const nh_time ALS_IT_TIME[4] = {80 * NH_MS, 160 * NH_MS, 320 * NH_MS, 640 * NH_MS};

typedef struct {
    bool powered;
    uint16_t als_conf;   /* 0x00 */
    uint16_t als_thdh;   /* 0x01 */
    uint16_t als_thdl;   /* 0x02 */
    uint16_t ps_conf12;  /* 0x03: L=PS_CONF1, H=PS_CONF2 */
    uint16_t ps_conf3ms; /* 0x04: L=PS_CONF3, H=PS_MS */
    uint16_t ps_canc;    /* 0x05 */
    uint16_t ps_thdl;    /* 0x06 */
    uint16_t ps_thdh;    /* 0x07 */
    uint16_t ps_data;    /* 0x08 */
    uint16_t als_data;   /* 0x09 */
    uint16_t white_data; /* 0x0A */
    uint8_t int_flag;    /* 0x0B MSB */
    nh_time als_next;    /* Next ALS integration completion timestamp (Table 14 p. 12) */
    uint8_t cmd;
    uint8_t wr_idx;
    uint8_t wr_lsb;
    uint8_t rd_idx;
    uint16_t rd_word;
    bool clear_int_on_read;
} vcnl4040_state;

static void plan_wake(nh_part *p, const vcnl4040_state *s) {
    if (!s->powered)
        return;
    nh_time next = nh_now(p) + TICK_PERIOD;
    if (s->als_next < next)
        next = s->als_next;
    nh_wake_at(p, next);
}

static void update_int_pin(nh_part *p, const vcnl4040_state *s) {
    if (!s->powered || s->int_flag == 0u)
        nh_drive(p, PIN_INT, NH_Z);
    else
        nh_drive(p, PIN_INT, NH_LOW);
}

static void update_loads(nh_part *p, const vcnl4040_state *s) {
    bool als_on = (s->als_conf & 0x0001u) == 0u;
    bool ps_on = (s->ps_conf12 & 0x0001u) == 0u;
    double idd = 0.2e-6; /* p. 3: IDD(SD) = 0.2 uA typ */
    if (als_on && ps_on)
        idd = 300e-6;
    else if (ps_on)
        idd = 200e-6;
    else if (als_on)
        idd = 260e-6;
    nh_load(p, PIN_VDD, idd);

    double i_anode = 0.0;
    if (ps_on) {
        unsigned led_sel = (s->ps_conf3ms >> 8) & 0x07u;
        unsigned duty_sel = (s->ps_conf12 >> 6) & 0x03u;
        i_anode = (LED_CURRENT_MA[led_sel] * 1e-3) / DUTY_DIV[duty_sel];
    }
    nh_load(p, PIN_ANODE, i_anode);
}

static void sample_sensors(nh_part *p, vcnl4040_state *s) {
    if (!s->powered)
        return;

    /* ALS update only when a full integration window completes (Table 14 p. 12: 80..640 ms). */
    bool als_on = (s->als_conf & 0x0001u) == 0u;
    nh_time now = nh_now(p);
    if (als_on && s->als_next != NH_NEVER && now >= s->als_next) {
        unsigned it = (s->als_conf >> 6) & 0x03u;
        nh_time period = ALS_IT_TIME[it];
        while (s->als_next <= now)
            s->als_next += period;

        double lx = nh_stimulus(p, STIM_LUX);
        if (lx < 0.0)
            lx = 0.0;
        long cnt = lround(lx / ALS_LUX_PER_STEP[it]);
        if (cnt > 65535L)
            cnt = 65535L;
        s->als_data = (uint16_t)cnt;
        bool white_dis = ((s->ps_conf3ms >> 15) & 0x01u) != 0u;
        s->white_data = white_dis ? 0u : s->als_data;

        if ((s->als_conf & 0x0002u) != 0u) {
            if (s->als_data > s->als_thdh)
                s->int_flag |= (1u << 4); /* ALS_IF_H */
            if (s->als_data < s->als_thdl)
                s->int_flag |= (1u << 5); /* ALS_IF_L */
        }
    }

    /* PS update: requires PS_SD=0, ANODE >= 2.0 V, and pin 2/5 externally tied together (p. 7). */
    bool ps_on = (s->ps_conf12 & 0x0001u) == 0u;
    if (ps_on) {
        double v_anode = nh_volts(p, PIN_ANODE);
        double v_cs = nh_volts(p, PIN_CATHODE_S);
        double v_cl = nh_volts(p, PIN_CATHODE_LED);
        bool ired_ok = (v_anode >= 2.0) && (fabs(v_cl - v_cs) < 0.1) && (v_cs >= 1.0);
        if (!ired_ok) {
            nh_note_once(p, "VCNL4040 IRED circuit open (tie pin 2 CATHODE_S to pin 5 CATHODE_LED and power ANODE)");
            s->ps_data = 0u;
        } else {
            /* Estimate: inverse-square optical return curve over 0..200 mm Kodak white card range (p. 3). */
            double d = nh_stimulus(p, STIM_DISTANCE);
            if (d < 0.005)
                d = 0.005;
            unsigned led_sel = (s->ps_conf3ms >> 8) & 0x07u;
            unsigned ps_it = (s->ps_conf12 >> 1) & 0x07u;
            bool hd_16 = ((s->ps_conf12 >> 11) & 0x01u) != 0u;
            double ratio = 0.01 / d;
            double raw = 2000.0 * (LED_CURRENT_MA[led_sel] / 200.0) * PS_IT_SCALE[ps_it] * ratio * ratio;
            if (hd_16)
                raw *= 16.0;
            double max_cnt = hd_16 ? 65535.0 : 4095.0;
            if (raw > max_cnt)
                raw = max_cnt;
            long val = lround(raw) - (long)s->ps_canc;
            if (val < 0L)
                val = 0L;
            s->ps_data = (uint16_t)val;
        }

        unsigned ps_int = (s->ps_conf12 >> 8) & 0x03u;
        if ((ps_int & 0x01u) != 0u && s->ps_data > s->ps_thdh)
            s->int_flag |= (1u << 1); /* PS_IF_CLOSE */
        if ((ps_int & 0x02u) != 0u && s->ps_data < s->ps_thdl)
            s->int_flag |= (1u << 0); /* PS_IF_AWAY */
    }

    update_int_pin(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    vcnl4040_state *s = state;
    *s = (vcnl4040_state){
        .powered = on,
        .als_conf = 0x0001u,  /* ALS_SD = 1 default (Table 2 p. 9) */
        .ps_conf12 = 0x0001u, /* PS_SD = 1 default (Table 6 p. 10) */
        .als_next = NH_NEVER,
    };
    if (!on) {
        nh_drive(p, PIN_INT, NH_Z);
        return;
    }
    update_loads(p, s);
    update_int_pin(p, s);
    plan_wake(p, s);
}

static void wake(nh_part *p, void *state) {
    vcnl4040_state *s = state;
    if (!s->powered)
        return;
    sample_sensors(p, s);
    plan_wake(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    vcnl4040_state *s = state;
    (void)index;
    (void)value;
    if (s->powered)
        sample_sensors(p, s);
}

static uint16_t read_reg_word(nh_part *p, vcnl4040_state *s, uint8_t cmd) {
    sample_sensors(p, s);
    s->clear_int_on_read = false;
    switch (cmd) {
    case 0x00u:
        return s->als_conf;
    case 0x01u:
        return s->als_thdh;
    case 0x02u:
        return s->als_thdl;
    case 0x03u:
        return s->ps_conf12;
    case 0x04u:
        return s->ps_conf3ms;
    case 0x05u:
        return s->ps_canc;
    case 0x06u:
        return s->ps_thdl;
    case 0x07u:
        return s->ps_thdh;
    case 0x08u:
        return s->ps_data;
    case 0x09u:
        return s->als_data;
    case 0x0Au:
        return s->white_data;
    case 0x0Bu:
        s->clear_int_on_read = true;
        return (uint16_t)((uint16_t)s->int_flag << 8);
    case 0x0Cu:
        return VCNL_ID_WORD;
    default:
        return 0x0000u;
    }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    vcnl4040_state *s = state;
    (void)port;
    if (!s->powered)
        return false;
    if (read) {
        s->rd_word = read_reg_word(p, s, s->cmd);
        s->rd_idx = 0u;
    } else {
        s->wr_idx = 0u;
    }
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    vcnl4040_state *s = state;
    (void)port;
    if (!s->powered)
        return false;
    if (s->wr_idx == 0u) {
        s->cmd = byte;
        s->wr_idx = 1u;
        return true;
    }
    if (s->wr_idx == 1u) {
        s->wr_lsb = byte;
        s->wr_idx = 2u;
        return true;
    }
    if (s->wr_idx == 2u) {
        uint16_t val = (uint16_t)s->wr_lsb | ((uint16_t)byte << 8);
        switch (s->cmd) {
        case 0x00u: {
            bool was_on = (s->als_conf & 0x0001u) == 0u;
            unsigned old_it = (s->als_conf >> 6) & 0x03u;
            s->als_conf = val & 0x00CFu;
            bool now_on = (s->als_conf & 0x0001u) == 0u;
            unsigned new_it = (s->als_conf >> 6) & 0x03u;
            if (!now_on)
                s->als_next = NH_NEVER;
            else if (!was_on || new_it != old_it)
                s->als_next = nh_now(p) + ALS_IT_TIME[new_it];
            break;
        }
        case 0x01u:
            s->als_thdh = val;
            break;
        case 0x02u:
            s->als_thdl = val;
            break;
        case 0x03u:
            s->ps_conf12 = val & 0x0BFFu;
            break;
        case 0x04u:
            s->ps_conf3ms = val & 0xC77Du;
            break;
        case 0x05u:
            s->ps_canc = val;
            break;
        case 0x06u:
            s->ps_thdl = val;
            break;
        case 0x07u:
            s->ps_thdh = val;
            break;
        default:
            break;
        }
        s->wr_idx = 3u;
        update_loads(p, s);
        sample_sensors(p, s);
        plan_wake(p, s);
        return true;
    }
    return false;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    vcnl4040_state *s = state;
    (void)port;
    if (s->rd_idx == 0u) {
        s->rd_idx = 1u;
        return (uint8_t)(s->rd_word & 0xFFu);
    }
    if (s->rd_idx == 1u) {
        s->rd_idx = 2u;
        uint8_t msb = (uint8_t)((s->rd_word >> 8) & 0xFFu);
        if (s->clear_int_on_read) {
            s->int_flag = 0u;
            s->clear_int_on_read = false;
            update_int_pin(p, s);
        }
        return msb;
    }
    return 0xFFu;
}

const nh_model vcnl4040_model = {
    .name = "vcnl4040",
    .state_size = sizeof(vcnl4040_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
