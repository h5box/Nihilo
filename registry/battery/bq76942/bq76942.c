/* TI BQ7694203/BQ7694204 3-to-10S lithium battery monitor and protector (SLUSE14B Rev B).
 *
 * Models 24-bit SPI Mode 0 (CPOL=0, CPHA=0) with CRC-8 (x^8+x^2+x+1, init 0x00), pipelined
 * response framing (0xFFFFFF while HFO wakes on CS falling edge, 0xFFFFAA on incoming CRC error),
 * 10-cell differential measurement (VC0..VC10), stack/PACK voltage, CC2 shunt current, COV/CUV/
 * OCD1/SCD protections, 11 V charge pump, high-side CHG/DSG FET drivers, and cell balancing. */
#include "nh_model.h"

#include <math.h>

enum {
    REG_SAFETY_A = 0x03,
    REG_BATTERY_STATUS = 0x12,
    REG_CELL_1 = 0x14,
    REG_STACK = 0x34,
    REG_PACK = 0x36,
    REG_LD = 0x38,
    REG_CC2 = 0x3A,
    REG_SUBCMD = 0x3E,
    REG_BUFFER = 0x40,
    REG_CHECKSUM = 0x60,
    REG_LENGTH = 0x61,
    REG_FET_STATUS = 0x7F,
};

enum {
    CFG_ENABLED_A = 0x9261,
    CFG_CUV_THRESH = 0x9275,
    CFG_COV_THRESH = 0x9278,
    CFG_OCD1_THRESH = 0x9282,
    CFG_SCD_THRESH = 0x9286,
    CFG_DA_CONFIG = 0x9303,
    CFG_FET_OPTIONS = 0x9308,
    CFG_BALANCING = 0x9335,
    CFG_MFG_STATUS = 0x9343,
};

enum { FAULT_CUV = 1u << 2, FAULT_COV = 1u << 3, FAULT_OCD1 = 1u << 5, FAULT_SCD = 1u << 7 };
enum { FET_CHG = 1u, FET_DSG = 4u };

#define HFO_WAKE (50 * NH_US) /* Sec. 14.3 p. 55: up to 50 us on CS falling edge */
#define COMPARE_TICK (3300 * NH_US)
#define SHORT_TICK (50 * NH_US)
#define CELL_STEP_MV 50.6
#define PUMP_VOLTS 11.0

static const uint16_t SCD_MV[16] = {10, 20, 40, 60, 80, 100, 125, 150, 175, 200, 250, 300, 350, 400, 450, 500};

static const int CELL_PINS[11] = {
    PIN_VC0, PIN_VC1, PIN_VC2, PIN_VC3, PIN_VC4, PIN_VC5, PIN_VC6, PIN_VC7, PIN_VC8, PIN_VC9, PIN_VC10,
};

static const int BAL_ELEMS[10] = {
    ELEM_CELL1_CLOSED, ELEM_CELL2_CLOSED, ELEM_CELL3_CLOSED, ELEM_CELL4_CLOSED, ELEM_CELL5_CLOSED,
    ELEM_CELL6_CLOSED, ELEM_CELL7_CLOSED, ELEM_CELL8_CLOSED, ELEM_CELL9_CLOSED, ELEM_CELL10_CLOSED,
};

typedef struct {
    bool powered;
    bool configuring;
    bool por;
    bool hfo_ready;
    nh_time hfo_ready_at;
    nh_time next_compare;
    nh_time next_short;

    /* SPI Mode 0 24-bit + CRC-8 state. */
    bool spi_sel;
    uint32_t rx_word;
    uint32_t tx_word;
    uint32_t resp_word;
    uint8_t spi_bits;

    /* Subcommand / data-memory buffer. */
    uint8_t ram[128];
    uint16_t subcmd;
    nh_time subcmd_done;

    /* Configuration settings. */
    uint8_t enabled_a;
    uint8_t cuv_step;
    uint8_t cov_step;
    uint8_t ocd1_step;
    uint8_t ocd1_delay;
    uint8_t scd_idx;
    uint8_t da_config;
    uint16_t vcell_mode;
    uint8_t fet_options;
    uint8_t bal_cfg;
    uint16_t mfg_status;

    /* Measurements and protection state. */
    uint16_t cell_mv[10];
    uint16_t stack_10mv;
    uint16_t pack_10mv;
    uint16_t ld_10mv;
    int16_t cc2_user;
    uint8_t faults;
    uint8_t ocd_ticks;
    uint16_t scd_heal_ticks;
    uint8_t blocked;
    uint8_t fets;
    uint16_t balanced;
} bq76942_state;

static uint8_t crc8_two(uint8_t b0, uint8_t b1) {
    uint8_t d[2] = {b0, b1};
    uint8_t crc = 0u;
    for (int i = 0; i < 2; i++) {
        crc ^= d[i];
        for (int b = 0; b < 8; b++)
            crc = (crc & 0x80u) ? (uint8_t)((crc << 1) ^ 0x07u) : (uint8_t)(crc << 1);
    }
    return crc;
}

static uint32_t pack_frame(uint8_t b0, uint8_t b1) {
    return ((uint32_t)b0 << 16) | ((uint32_t)b1 << 8) | (uint32_t)crc8_two(b0, b1);
}

static void plan_wake(nh_part *p, const bq76942_state *s) {
    if (!s->powered)
        return;
    nh_time next = s->next_compare;
    if (s->next_short < next)
        next = s->next_short;
    if (!s->hfo_ready && s->hfo_ready_at < next)
        next = s->hfo_ready_at;
    nh_wake_at(p, next);
}

static void apply_fets(nh_part *p, bq76942_state *s) {
    bool fet_en = (s->mfg_status & 0x0010u) != 0u;
    bool chg = fet_en && !s->configuring && (s->faults & (FAULT_COV | FAULT_SCD)) == 0u && (s->blocked & FET_CHG) == 0u;
    bool dsg = fet_en && !s->configuring && (s->faults & (FAULT_CUV | FAULT_OCD1 | FAULT_SCD)) == 0u &&
               (s->blocked & FET_DSG) == 0u;
    s->fets = (uint8_t)((chg ? FET_CHG : 0u) | (dsg ? FET_DSG : 0u));

    nh_tune(p, ELEM_PUMP_VOLTS, (chg || dsg) ? PUMP_VOLTS : 0.0);
    nh_tune(p, ELEM_CHG_ON_CLOSED, chg ? 1.0 : 0.0);
    nh_tune(p, ELEM_CHG_OFF_CLOSED, chg ? 0.0 : 1.0);
    nh_tune(p, ELEM_DSG_ON_CLOSED, dsg ? 1.0 : 0.0);
    nh_tune(p, ELEM_DSG_OFF_CLOSED, dsg ? 0.0 : 1.0);
    nh_drive(p, PIN_ALERT, s->faults ? NH_LOW : NH_Z);
}

static void apply_balance(nh_part *p, bq76942_state *s, uint16_t mask) {
    s->balanced = mask;
    for (int i = 0; i < 10; i++)
        nh_tune(p, BAL_ELEMS[i], ((mask >> i) & 1u) ? 1.0 : 0.0);
}

static double shunt_mv(nh_part *p) {
    return (nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN)) * 1000.0;
}

static void measure(nh_part *p, bq76942_state *s) {
    double dev = 5.0 * nh_stimulus(p, STIM_DEVIATION);
    double vss = nh_volts(p, PIN_VSS);
    for (int i = 0; i < 10; i++) {
        double mv = (nh_volts(p, CELL_PINS[i + 1]) - nh_volts(p, CELL_PINS[i])) * 1000.0 + dev;
        if (mv < 0.0)
            mv = 0.0;
        if (mv > 65535.0)
            mv = 65535.0;
        s->cell_mv[i] = (uint16_t)lround(mv);
    }
    double st = (nh_volts(p, PIN_VC10) - vss) * 100.0;
    double pk = (nh_volts(p, PIN_PACK) - vss) * 100.0;
    double ld = (nh_volts(p, PIN_LD) - vss) * 100.0;
    s->stack_10mv = (uint16_t)(st > 0.0 ? lround(st) : 0L);
    s->pack_10mv = (uint16_t)(pk > 0.0 ? lround(pk) : 0L);
    s->ld_10mv = (uint16_t)(ld > 0.0 ? lround(ld) : 0L);

    /* Default 1 mOhm shunt scaling -> 1 mV = 1000 mA; da_config bits 1:0 select 0.1/1/10/100 mA/LSB. */
    static const double AMP_LSB[4] = {0.1, 1.0, 10.0, 100.0};
    double ma = shunt_mv(p) * 1000.0;
    long cc = lround(ma / AMP_LSB[s->da_config & 3u]);
    if (cc > 32767L)
        cc = 32767L;
    if (cc < -32768L)
        cc = -32768L;
    s->cc2_user = (int16_t)cc;
}

static void check_short(nh_part *p, bq76942_state *s) {
    if (s->configuring || (s->enabled_a & FAULT_SCD) == 0u)
        return;
    double dsg_mv = -shunt_mv(p);
    if (dsg_mv >= (double)SCD_MV[s->scd_idx & 0x0Fu]) {
        s->faults |= FAULT_SCD;
        s->scd_heal_ticks = 0u;
        apply_fets(p, s);
    }
}

static void check_comparators(nh_part *p, bq76942_state *s) {
    measure(p, s);
    if (s->configuring) {
        apply_balance(p, s, 0u);
        apply_fets(p, s);
        return;
    }

    uint16_t active_cells = s->vcell_mode ? s->vcell_mode : 0x03FFu;
    double cov_hi = (double)s->cov_step * CELL_STEP_MV;
    double cov_lo = (double)(s->cov_step > 2u ? s->cov_step - 2u : 0u) * CELL_STEP_MV;
    double cuv_lo = (double)s->cuv_step * CELL_STEP_MV;
    double cuv_hi = (double)(s->cuv_step + 2u) * CELL_STEP_MV;

    bool any_over = false, all_below_cov_rec = true;
    bool any_under = false, all_above_cuv_rec = true;
    for (int i = 0; i < 10; i++) {
        if (((active_cells >> i) & 1u) == 0u)
            continue;
        double v = (double)s->cell_mv[i];
        if (v >= cov_hi)
            any_over = true;
        if (v > cov_lo)
            all_below_cov_rec = false;
        if (v <= cuv_lo)
            any_under = true;
        if (v < cuv_hi)
            all_above_cuv_rec = false;
    }

    if (s->enabled_a & FAULT_COV) {
        if (any_over)
            s->faults |= FAULT_COV;
        else if (all_below_cov_rec)
            s->faults &= (uint8_t)~FAULT_COV;
    }
    if (s->enabled_a & FAULT_CUV) {
        if (any_under)
            s->faults |= FAULT_CUV;
        else if (all_above_cuv_rec)
            s->faults &= (uint8_t)~FAULT_CUV;
    }

    if (s->enabled_a & FAULT_OCD1) {
        double dsg_mv = -shunt_mv(p);
        if (dsg_mv >= (double)s->ocd1_step * 2.0) {
            if (s->ocd_ticks < 255u)
                s->ocd_ticks++;
            if (s->ocd_ticks >= (unsigned)s->ocd1_delay + 2u)
                s->faults |= FAULT_OCD1;
        } else {
            s->ocd_ticks = 0u;
            if ((s->faults & FAULT_OCD1) && dsg_mv < 1.0)
                s->faults &= (uint8_t)~FAULT_OCD1;
        }
    }

    if (s->faults & FAULT_SCD) {
        if (-shunt_mv(p) < 5.0) {
            s->scd_heal_ticks++;
            if (s->scd_heal_ticks >= 300u) { /* ~1 s recovery once short is removed */
                s->faults &= (uint8_t)~FAULT_SCD;
                s->scd_heal_ticks = 0u;
            }
        } else {
            s->scd_heal_ticks = 0u;
        }
    }

    apply_fets(p, s);
}

static uint8_t buf_checksum(const bq76942_state *s, unsigned n) {
    uint8_t sum = (uint8_t)((s->subcmd & 0xFFu) + (s->subcmd >> 8));
    for (unsigned i = 0; i < n; i++)
        sum = (uint8_t)(sum + s->ram[REG_BUFFER + i]);
    return (uint8_t)~sum;
}

static void run_subcmd(nh_part *p, bq76942_state *s) {
    uint16_t word = (uint16_t)s->ram[REG_SUBCMD] | ((uint16_t)s->ram[REG_SUBCMD + 1] << 8);
    s->subcmd = word;
    unsigned n = 0u;
    switch (word) {
    case 0x0001u: /* DEVICE_NUMBER: 0x7694 (SLUAA11B) */
        s->ram[REG_BUFFER] = 0x94u;
        s->ram[REG_BUFFER + 1] = 0x76u;
        n = 2u;
        break;
    case 0x0083u: /* CB_ACTIVE_CELLS */
        s->ram[REG_BUFFER] = (uint8_t)(s->balanced & 0xFFu);
        s->ram[REG_BUFFER + 1] = (uint8_t)(s->balanced >> 8);
        n = 2u;
        break;
    case 0x0090u: /* SET_CFGUPDATE */
        s->configuring = true;
        apply_balance(p, s, 0u);
        apply_fets(p, s);
        break;
    case 0x0092u: /* EXIT_CFGUPDATE */
        s->configuring = false;
        s->por = false;
        check_comparators(p, s);
        break;
    case 0x0095u: /* ALL_FETS_OFF */
        s->blocked = 0x0Fu;
        apply_fets(p, s);
        break;
    case 0x0096u: /* ALL_FETS_ON */
        s->blocked = 0u;
        apply_fets(p, s);
        break;
    case 0x0097u: /* FET_CONTROL (data applied when LENGTH written) */
        break;
    default:
        break;
    }
    s->ram[REG_LENGTH] = (uint8_t)(n + 4u);
    s->ram[REG_CHECKSUM] = buf_checksum(s, n);
    s->subcmd_done = nh_now(p) + 500 * NH_US;
}

static void apply_ram_write(nh_part *p, bq76942_state *s) {
    unsigned len = s->ram[REG_LENGTH];
    if (len < 5u || len > 36u)
        return;
    unsigned n = len - 4u;
    if (s->ram[REG_CHECKSUM] != buf_checksum(s, n)) {
        nh_note(p, "BQ76942 transfer-buffer checksum mismatch for 0x%04x", (unsigned)s->subcmd);
        return;
    }
    if (s->subcmd == 0x0097u) {
        uint8_t off = s->ram[REG_BUFFER];
        s->blocked = (uint8_t)(((off & 0x01u) ? FET_DSG : 0u) | ((off & 0x04u) ? FET_CHG : 0u));
        apply_fets(p, s);
        return;
    }
    if (s->subcmd >= 0x9180u && s->subcmd < 0x9350u) {
        if (!s->configuring) {
            nh_fault(p, "BQ76942 data memory 0x%04x written outside CONFIG_UPDATE", (unsigned)s->subcmd);
            return;
        }
        switch (s->subcmd) {
        case CFG_ENABLED_A:
            s->enabled_a = s->ram[REG_BUFFER];
            break;
        case CFG_CUV_THRESH:
            s->cuv_step = s->ram[REG_BUFFER];
            break;
        case CFG_COV_THRESH:
            s->cov_step = s->ram[REG_BUFFER];
            break;
        case CFG_OCD1_THRESH:
            s->ocd1_step = s->ram[REG_BUFFER];
            if (n >= 2u)
                s->ocd1_delay = s->ram[REG_BUFFER + 1];
            break;
        case CFG_SCD_THRESH:
            s->scd_idx = s->ram[REG_BUFFER] & 0x0Fu;
            break;
        case CFG_DA_CONFIG:
            s->da_config = s->ram[REG_BUFFER];
            if (n >= 3u)
                s->vcell_mode = (uint16_t)s->ram[REG_BUFFER + 1] | ((uint16_t)s->ram[REG_BUFFER + 2] << 8);
            break;
        case CFG_FET_OPTIONS:
            s->fet_options = s->ram[REG_BUFFER];
            break;
        case CFG_BALANCING:
            s->bal_cfg = s->ram[REG_BUFFER];
            break;
        case CFG_MFG_STATUS:
            s->mfg_status =
                (uint16_t)s->ram[REG_BUFFER] | (n >= 2u ? (uint16_t)((uint16_t)s->ram[REG_BUFFER + 1] << 8) : 0u);
            break;
        default:
            break;
        }
    }
}

static uint8_t read_direct(nh_part *p, bq76942_state *s, uint8_t addr) {
    if (addr == REG_SAFETY_A)
        return s->faults;
    if (addr == REG_BATTERY_STATUS)
        return (uint8_t)((s->por ? 0x08u : 0u) | (s->configuring ? 0x01u : 0u));
    if (addr == REG_BATTERY_STATUS + 1u)
        return (uint8_t)((s->faults ? 0x08u : 0u) | 0x01u); /* FULLACCESS */
    if (addr >= REG_CELL_1 && addr < REG_CELL_1 + 20u) {
        unsigned idx = (unsigned)(addr - REG_CELL_1) / 2u;
        uint16_t v = s->cell_mv[idx];
        return (addr & 1u) ? (uint8_t)(v >> 8) : (uint8_t)(v & 0xFFu);
    }
    if (addr == REG_STACK || addr == REG_STACK + 1u)
        return (addr & 1u) ? (uint8_t)(s->stack_10mv >> 8) : (uint8_t)(s->stack_10mv & 0xFFu);
    if (addr == REG_PACK || addr == REG_PACK + 1u)
        return (addr & 1u) ? (uint8_t)(s->pack_10mv >> 8) : (uint8_t)(s->pack_10mv & 0xFFu);
    if (addr == REG_LD || addr == REG_LD + 1u)
        return (addr & 1u) ? (uint8_t)(s->ld_10mv >> 8) : (uint8_t)(s->ld_10mv & 0xFFu);
    if (addr == REG_CC2 || addr == REG_CC2 + 1u) {
        uint16_t u = (uint16_t)s->cc2_user;
        return (addr & 1u) ? (uint8_t)(u >> 8) : (uint8_t)(u & 0xFFu);
    }
    if (addr == REG_FET_STATUS)
        return s->fets;
    if ((addr == REG_SUBCMD || addr == REG_SUBCMD + 1u) && nh_now(p) < s->subcmd_done)
        return 0xFFu;
    return s->ram[addr & 0x7Fu];
}

static void write_direct(nh_part *p, bq76942_state *s, uint8_t addr, uint8_t val) {
    if (addr >= REG_SUBCMD && addr <= REG_LENGTH) {
        s->ram[addr] = val;
        if (addr == REG_SUBCMD + 1u)
            run_subcmd(p, s);
        else if (addr == REG_LENGTH)
            apply_ram_write(p, s);
    }
}

static bool spi_give_bit(const bq76942_state *s) {
    if (s->spi_bits >= 24u)
        return true;
    return ((s->tx_word >> (23u - s->spi_bits)) & 1u) != 0u;
}

static void spi_take_bit(bq76942_state *s, bool bit) {
    s->rx_word = (s->rx_word << 1) | (bit ? 1u : 0u);
    if (s->spi_bits < 255u)
        s->spi_bits++;
}

static void spi_cs(nh_part *p, bq76942_state *s, bool high) {
    nh_time now = nh_now(p);
    if (!high) {
        s->spi_sel = true;
        s->rx_word = 0u;
        s->spi_bits = 0u;
        if (!s->hfo_ready) {
            if (s->hfo_ready_at == NH_NEVER)
                s->hfo_ready_at = now + HFO_WAKE;
            if (now >= s->hfo_ready_at)
                s->hfo_ready = true;
        }
        s->tx_word = s->hfo_ready ? s->resp_word : 0xFFFFFFu;
        nh_drive(p, PIN_SDA, spi_give_bit(s) ? NH_HIGH : NH_LOW);
        plan_wake(p, s);
        return;
    }

    nh_drive(p, PIN_SDA, NH_Z);
    if (!s->spi_sel)
        return;
    s->spi_sel = false;
    if (!s->hfo_ready)
        return;
    if (s->spi_bits != 24u) {
        s->resp_word = 0xFFFFAAu;
        nh_fault(p, "BQ76942 SPI CRC mode expects 24 bits per frame, got %u", (unsigned)s->spi_bits);
        return;
    }

    uint8_t b0 = (uint8_t)((s->rx_word >> 16) & 0xFFu);
    uint8_t b1 = (uint8_t)((s->rx_word >> 8) & 0xFFu);
    uint8_t crc = (uint8_t)(s->rx_word & 0xFFu);
    if (crc != crc8_two(b0, b1)) {
        /* SLUSE14B p. 55: incoming CRC error discards transaction and loads 0xFFFFAA for next frame. */
        s->resp_word = 0xFFFFAAu;
        return;
    }
    bool is_write = (b0 & 0x80u) != 0u;
    uint8_t addr = b0 & 0x7Fu;
    if (is_write) {
        write_direct(p, s, addr, b1);
        s->resp_word = pack_frame(b0, b1);
    } else {
        uint8_t val = read_direct(p, s, addr);
        s->resp_word = pack_frame(b0, val);
    }
}

static void power(nh_part *p, void *st, bool on) {
    bq76942_state *s = st;
    if (!on) {
        s->powered = false;
        nh_drive(p, PIN_SDA, NH_Z);
        nh_drive(p, PIN_ALERT, NH_Z);
        return;
    }
    nh_time now = nh_now(p);
    *s = (bq76942_state){
        .powered = true,
        .por = true,
        .hfo_ready = false,
        .hfo_ready_at = NH_NEVER,
        .next_compare = now + COMPARE_TICK,
        .next_short = now + SHORT_TICK,
        .resp_word = 0xFFFFFFu,
        .enabled_a = FAULT_COV | FAULT_SCD,
        .cuv_step = 50u,  /* 2.53 V */
        .cov_step = 86u,  /* 4.35 V */
        .ocd1_step = 20u, /* 40 mV */
        .ocd1_delay = 4u,
        .scd_idx = 4u, /* 80 mV */
        .da_config = 0x06u,
        .vcell_mode = 0x03FFu,
        .fet_options = 0x0Du,
        .mfg_status = 0x0040u, /* FET_EN = 0 at POR */
    };
    nh_drive(p, PIN_SDA, NH_Z);
    nh_drive(p, PIN_ALERT, NH_Z);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = 0});
    measure(p, s);
    apply_balance(p, s, 0u);
    apply_fets(p, s);
    plan_wake(p, s);
}

static void wake(nh_part *p, void *st) {
    bq76942_state *s = st;
    if (!s->powered)
        return;
    nh_time now = nh_now(p);
    if (!s->hfo_ready && now >= s->hfo_ready_at) {
        s->hfo_ready = true;
        s->resp_word = pack_frame(REG_BATTERY_STATUS, read_direct(p, s, REG_BATTERY_STATUS));
    }
    if (now >= s->next_short) {
        s->next_short = now + SHORT_TICK;
        check_short(p, s);
    }
    if (now >= s->next_compare) {
        s->next_compare = now + COMPARE_TICK;
        check_comparators(p, s);
    }
    plan_wake(p, s);
}

static void edge(nh_part *p, void *st, int pin, bool high) {
    bq76942_state *s = st;
    if (!s->powered)
        return;
    if (pin == PIN_CFETOFF) {
        spi_cs(p, s, high);
    } else if (pin == PIN_SCL && s->spi_sel) {
        if (high)
            spi_take_bit(s, nh_level(p, PIN_HDQ));
        else
            nh_drive(p, PIN_SDA, spi_give_bit(s) ? NH_HIGH : NH_LOW);
    }
}

static uint32_t spi(nh_part *p, void *st, int port, uint32_t in, int bits) {
    bq76942_state *s = st;
    (void)p;
    (void)port;
    if (!s->spi_sel)
        return 1u;
    if (bits)
        spi_take_bit(s, in != 0u);
    return spi_give_bit(s) ? 1u : 0u;
}

const nh_model bq76942 = {
    .name = "bq76942",
    .state_size = sizeof(bq76942_state),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
};
