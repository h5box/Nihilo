/* sx126x.h - Semtech's SX1262 in LoRa mode, after DS.SX1261-2.W.APP, revision 1.1.
 *
 * A module includes it, after it has said which pins the chip's are if those have other names (SX_NRESET,
 * SX_BUSY, SX_DIO1 to SX_DIO3, SPI_CS and the others of spi.h), and defines
 *
 *     SX_SUPPLY         the pin that feeds it
 *     SX_STANDBY_AMPS   what the whole module takes in standby
 *     static double sx_antenna(nh_part *p, bool sends)
 *         dB that are lost between chip and antenna as the switch stands now
 *
 * and ends with SX126X_MODEL(symbol).
 *
 * BUSY after a command that only sets something is an estimate, 5 us; the sheet has times for changes of
 * mode only. What the model does not know it says with a fault: FSK, SetRxDutyCycle, the wake-up by the
 * chip's own clock, and the two test modes. Nobody is told that calibration for another band is missing, and
 * the over-current protection never acts. */
#ifndef SX126X_H
#define SX126X_H

#ifndef SPI_CS
#define SPI_CS PIN_NSS
#endif
#ifndef SX_NRESET
#define SX_NRESET PIN_NRESET
#endif
#ifndef SX_BUSY
#define SX_BUSY PIN_BUSY
#endif
#ifndef SX_DIO1
#define SX_DIO1 PIN_DIO1
#define SX_DIO2 PIN_DIO2
#define SX_DIO3 PIN_DIO3
#endif

#include "model/lora/lora.h"
#include "model/spi/spi.h"
#include "nh_math.h"

static double sx_antenna(nh_part *p, bool sends);

enum { SX_SLEEP, SX_START, SX_RC, SX_XOSC, SX_FS, SX_RX, SX_TX, SX_CAD };
enum {
    SX_TX_DONE = 1,
    SX_RX_DONE = 2,
    SX_PREAMBLE = 4,
    SX_HEADER_VALID = 0x10,
    SX_HEADER_ERROR = 0x20,
    SX_CRC_ERROR = 0x40,
    SX_CAD_DONE = 0x80,
    SX_CAD_DETECTED = 0x100,
    SX_TIMEOUT = 0x200,
};
enum { SX_NONE = 1, SX_DATA = 2, SX_UNKNOWN = 4, SX_FAILED = 5, SX_SENT = 6 }; /* of the last command */
#define SX_FIRST_REGISTER 0x06b0
#define SX_REGISTERS 0x0290
#define SX_STEP (15625 * NH_NS) /* of its timeouts, 15.625 us */
#define SX_NEVER_ENDS 0xffffffu

/* What a cold sleep forgets. */
typedef struct sx_settings {
    double hertz;
    bool lora, chosen; /* the type of packet, and that somebody has said so */
    uint8_t sf, bandwidth, cr, slow;
    uint16_t preamble;
    uint8_t implicit, size, crc, inverted;
    uint8_t duty, most, small, table; /* SetPaConfig */
    int8_t dbm;
    uint8_t ramp, tx_base, rx_base, symbols, on_preamble, fallback, dcdc, switches;
    uint16_t mask, to[3];
    uint8_t cad_symbols, cad_exit;
    uint32_t cad_timeout;
    uint8_t reg[SX_REGISTERS];
} sx_settings;

typedef struct sx_chip {
    spi_wire wire;
    uint8_t opcode, done; /* of the last command */
    uint16_t got;         /* bytes of this command, with the opcode */
    uint8_t arg[10];
    bool deaf;          /* this transfer began while the chip slept or was busy */
    bool waking;        /* and that woke it */
    uint8_t mode, next; /* next: what follows when BUSY falls */
    sx_settings set;
    uint8_t buffer[256];
    uint16_t irq, errors, stats[3];
    uint8_t rx_size, rx_start, rx_next, rssi, signal;
    int8_t snr;
    nh_time low;       /* NRESET fell */
    nh_time busy;      /* BUSY falls */
    nh_time unwilling; /* after SetSleep */
    nh_time since;     /* the receiver is awake */
    nh_time ends, header, preamble, window;
    uint32_t timeout;
    lora_ear ear;
    int8_t follows;
    bool on_air, single;
    lora_frame sent;
} sx_chip;

static const uint32_t SX_BANDWIDTH[16] = {7813, 15625, 31250, 62500, 125000, 250000, 500000, 0, 10417, 20833, 41667};

static void sx_defaults(sx_settings *s) {
    memset(s, 0, sizeof *s);
    s->sf = 7;
    s->bandwidth = 4;
    s->cr = 1;
    s->preamble = 12;
    s->small = 1;
    s->dbm = 14;
    s->fallback = 0x20;
    s->reg[0x0740 - SX_FIRST_REGISTER] = 0x14;
    s->reg[0x0741 - SX_FIRST_REGISTER] = 0x24;
    s->reg[0x08ac - SX_FIRST_REGISTER] = 0x94;
    s->reg[0x08e7 - SX_FIRST_REGISTER] = 0x18;
    s->reg[0x0911 - SX_FIRST_REGISTER] = 0x05;
    s->reg[0x0912 - SX_FIRST_REGISTER] = 0x05;
}

/* ------------------------------------------------------------------ pins and power */

static void sx_show(nh_part *p, const sx_chip *c) {
    bool awake = c->mode > SX_START;
    static const int PINS[3] = {SX_DIO1, SX_DIO2, SX_DIO3};
    for (int i = 0; i < 3; i++) {
        bool high = (c->irq & c->set.to[i]) != 0;
        if (i == 1 && c->set.switches)
            high = c->mode == SX_TX;
        nh_drive(p, PINS[i], !awake ? NH_Z : high ? NH_HIGH : NH_LOW);
        nh_pull(p, PINS[i], awake ? NH_Z : NH_LOW);
    }
    nh_drive(p, SX_BUSY, !awake ? NH_Z : c->busy != NH_NEVER ? NH_HIGH : NH_LOW);
    nh_pull(p, SX_BUSY, awake ? NH_Z : NH_HIGH);
}

/* Table 3-5 at 868 MHz, typical. Between its lines straight, below +14 dBm no less. */
static double sx_sending(const sx_settings *s) {
    static const double DBM[] = {14, 17, 20, 22}, AMPS[] = {90e-3, 95e-3, 102e-3, 118e-3};
    if (s->duty == 3 && s->most == 5)
        return 84e-3;
    if (s->duty == 2 && s->most == 3)
        return 58e-3;
    if (s->duty == 2 && s->most == 2)
        return 45e-3;
    for (int i = 0; i < 3; i++)
        if (s->dbm < DBM[i + 1])
            return s->dbm <= DBM[i] ? AMPS[i]
                                    : AMPS[i] + (s->dbm - DBM[i]) / (DBM[i + 1] - DBM[i]) * (AMPS[i + 1] - AMPS[i]);
    return AMPS[3];
}
static void sx_draw(nh_part *p, const sx_chip *c) {
    bool boosted = c->set.reg[0x08ac - SX_FIRST_REGISTER] == 0x96, dcdc = c->set.dcdc;
    double amps = SX_STANDBY_AMPS;
    switch (c->mode) {
    case SX_SLEEP:
        amps = 600e-9;
        break;
    case SX_XOSC:
        amps += 0.2e-3;
        break;
    case SX_FS:
        amps += dcdc ? 1.5e-3 : 2.95e-3;
        break;
    case SX_RX:
    case SX_CAD:
        amps += (dcdc ? boosted ? 5.3e-3 : 4.6e-3 : boosted ? 10.1e-3 : 8.8e-3) - 0.6e-3;
        break;
    case SX_TX:
        amps += sx_sending(&c->set) - 0.6e-3;
        break;
    default:
        break;
    }
    nh_load(p, SX_SUPPLY, amps);
}
static void sx_plan(nh_part *p, const sx_chip *c) {
    nh_time first = c->busy;
    const nh_time all[] = {c->ends, c->header, c->preamble, c->window};
    for (int i = 0; i < 4; i++)
        first = all[i] < first ? all[i] : first;
    nh_wake_at(p, first);
}
static void sx_tell(nh_part *p, sx_chip *c) {
    sx_show(p, c);
    sx_draw(p, c);
    sx_plan(p, c);
}
static void sx_raise(sx_chip *c, uint16_t what) {
    c->irq |= what & c->set.mask;
}

/* ------------------------------------------------------------------ modes */

static nh_time sx_steps(uint32_t n) {
    return (nh_time)n * SX_STEP;
}
static nh_time sx_us(double us) {
    return (nh_time)(us * (double)NH_US);
}
static void sx_forget(sx_chip *c) {
    c->ends = c->header = c->preamble = c->window = NH_NEVER;
    c->follows = -1;
}
/* It says so on the air if that stops a frame. */
static void sx_stop(nh_part *p, sx_chip *c) {
    if (c->on_air) {
        c->sent.broken_off = true;
        nh_radio(p, &c->sent, sizeof c->sent);
        c->on_air = false;
    }
    sx_forget(c);
}
static void sx_busy(nh_part *p, sx_chip *c, double us) {
    c->busy = nh_now(p) + sx_us(us);
}
/* Table 8-2. */
static double sx_switching(int from, int to) {
    static const uint8_t US[4][8] = {
        [0] = {[SX_XOSC] = 31, [SX_FS] = 50, [SX_RX] = 83, [SX_TX] = 126, [SX_CAD] = 83},
        [1] = {[SX_FS] = 40, [SX_RX] = 62, [SX_TX] = 105, [SX_CAD] = 62},
        [2] = {[SX_RX] = 41, [SX_TX] = 76, [SX_CAD] = 41},
        [3] = {[SX_FS] = 15, [SX_TX] = 92},
    };
    int row = from == SX_XOSC ? 1 : from == SX_FS ? 2 : from >= SX_RX ? 3 : 0;
    return US[row][to] ? US[row][to] : 5;
}
static double sx_ramp(uint8_t code) {
    static const uint16_t US[8] = {10, 20, 40, 80, 200, 800, 1700, 3400};
    return US[code & 7];
}

static void sx_enter(nh_part *p, sx_chip *c, int mode) {
    sx_stop(p, c);
    /* 36 us and the ramp are in the numbers for sending, table 3-9; which ramp is not said. */
    double us = sx_switching(c->mode, mode) + (mode == SX_TX ? sx_ramp(c->set.ramp) : 0);
    c->mode = (uint8_t)mode;
    c->since = NH_NEVER;
    sx_busy(p, c, us);
}
static void sx_start(nh_part *p, sx_chip *c, bool cold) {
    c->mode = SX_START;
    c->next = SX_RC;
    if (cold) {
        sx_defaults(&c->set);
        c->irq = 0;
    }
    sx_busy(p, c, cold ? 3500 : 340);
}
static void sx_reset(nh_part *p, sx_chip *c) {
    sx_stop(p, c);
    c->errors = 0;
    memset(c->stats, 0, sizeof c->stats);
    memset(c->buffer, 0, sizeof c->buffer);
    c->done = SX_NONE;
    sx_start(p, c, true);
}
static void sx_fall_back(nh_part *p, sx_chip *c) {
    sx_enter(p, c, c->set.fallback == 0x40 ? SX_FS : c->set.fallback == 0x30 ? SX_XOSC : SX_RC);
}

/* ------------------------------------------------------------------ frames */

static lora_frame sx_as(const sx_chip *c) {
    const sx_settings *s = &c->set;
    lora_frame f;
    memset(&f, 0, sizeof f); /* the gaps, too: they go over the air */
    f.mark = LORA_MARK;
    f.hertz = s->hertz;
    f.sf = s->sf;
    f.bandwidth = SX_BANDWIDTH[s->bandwidth];
    f.cr = s->cr;
    f.slow = s->slow;
    f.has_header = !s->implicit;
    f.has_crc = s->crc;
    f.inverted = s->inverted;
    f.preamble = s->preamble;
    f.size = s->size;
    f.sync = (uint16_t)(s->reg[0x0740 - SX_FIRST_REGISTER] << 8 | s->reg[0x0741 - SX_FIRST_REGISTER]);
    return f;
}
/* Table 3-9: less power with a low supply. */
static double sx_weakness(double volts) {
    static const double VOLTS[] = {1.8, 2.4, 2.7, 3.3}, DB[] = {6, 3, 2, 0};
    for (int i = 0; i < 3; i++)
        if (volts < VOLTS[i + 1])
            return DB[i] + (fmax(volts, VOLTS[i]) - VOLTS[i]) / (VOLTS[i + 1] - VOLTS[i]) * (DB[i + 1] - DB[i]);
    return 0;
}
static void sx_send(nh_part *p, sx_chip *c) {
    const sx_settings *s = &c->set;
    lora_frame *f = &c->sent;
    *f = sx_as(c);
    f->begins = nh_now(p);
    double most = s->most >= 7 && s->duty >= 4 ? 22 : s->most >= 5 ? 20 : s->most >= 3 ? 17 : s->most >= 2 ? 14 : 10;
    double dbm = s->dbm - (22 - most);
    if (s->small) {
        nh_fault(p, "sends without SetPaConfig for the SX1262: the amplifier that is on leads to no pin of this chip");
        dbm = -40;
    }
    f->dbm = dbm - sx_weakness(nh_volts(p, SX_SUPPLY)) - sx_antenna(p, true);
    for (int i = 0; i < f->size; i++)
        f->data[i] = c->buffer[(s->tx_base + i) & 0xff];
    nh_time length = lora_length(f);
    c->on_air = true;
    c->ends = nh_now(p) + length;
    if (c->timeout && sx_steps(c->timeout) < length)
        c->window = nh_now(p) + sx_steps(c->timeout);
    nh_radio(p, f, sizeof *f);
}

static double sx_least(nh_part *p, const sx_chip *c) {
    /* 3 dB more with the boosted gain, table 3-8 for FSK. */
    double saving = c->set.reg[0x08ac - SX_FIRST_REGISTER] == 0x96 ? 0 : 3;
    return lora_limit(c->set.sf, SX_BANDWIDTH[c->set.bandwidth]) + saving + sx_antenna(p, false);
}
static void sx_listen(nh_part *p, sx_chip *c) {
    if (c->mode != SX_RX || c->since == NH_NEVER || c->follows >= 0)
        return;
    lora_frame as = sx_as(c);
    int i = lora_find(&c->ear, &as, nh_now(p), c->since, sx_least(p, c));
    if (i < 0)
        return;
    const lora_frame *f = &c->ear.in[i];
    nh_time heard = f->begins > c->since ? f->begins : c->since;
    c->follows = (int8_t)i;
    c->preamble = heard + (nh_time)LORA_LOCK * lora_symbol(f);
    c->header = f->begins + lora_to_header(f);
    c->ends = lora_ends(f);
}
static void sx_loudness(nh_part *p, sx_chip *c, const lora_frame *f) {
    double dbm = lora_rssi(f, LORA_BESIDE) - sx_antenna(p, false), noise = lora_noise(f->bandwidth);
    double snr = dbm - noise, both = 10 * nh_log10(nh_pow(10, dbm / 10) + nh_pow(10, noise / 10));
    c->rssi = (uint8_t)lround(fmin(fmax(-2 * both, 0), 255));
    c->signal = (uint8_t)lround(fmin(fmax(-2 * dbm, 0), 255));
    /* What it reports ends somewhere above 10 dB. Estimate. */
    c->snr = (int8_t)(4 * fmin(fmax(snr, -30), 12));
}
/* The last symbol of a frame, or its header with an error. */
static void sx_received(nh_part *p, sx_chip *c) {
    const lora_frame *f = &c->ear.in[c->follows];
    bool same = f->has_header != (bool)c->set.implicit, spoiled = c->ear.spoiled[c->follows];
    int size = f->has_header ? f->size : c->set.size;
    bool checked = f->has_header ? f->has_crc : c->set.crc;
    if (!f->has_header && (f->size != c->set.size || f->cr != c->set.cr || f->has_crc != (bool)c->set.crc))
        same = false;
    c->rx_start = c->rx_next;
    c->rx_size = (uint8_t)size;
    c->rx_next = (uint8_t)(c->rx_next + size);
    for (int i = 0; i < size; i++) {
        uint8_t byte = i < f->size ? f->data[i] : 0;
        /* Which bits of a damaged frame are wrong nobody can say; that some are is enough. */
        c->buffer[(c->rx_start + i) & 0xff] = same && !spoiled ? byte : (uint8_t)(byte ^ (0x5a + 29 * i));
    }
    sx_loudness(p, c, f);
    bool bad = (spoiled || !same) && checked;
    c->stats[0]++;
    c->stats[1] += bad;
    c->done = SX_DATA;
    sx_raise(c, SX_RX_DONE | (bad ? SX_CRC_ERROR : 0));
    if (c->single) {
        sx_fall_back(p, c);
    } else {
        sx_forget(c);
        c->since = nh_now(p);
    }
}
static void sx_header(nh_part *p, sx_chip *c) {
    const lora_frame *f = &c->ear.in[c->follows];
    c->header = NH_NEVER;
    if (c->set.implicit) {
        c->window = NH_NEVER;
        return;
    }
    if (f->has_header && !c->ear.spoiled[c->follows] && f->size <= c->set.size) {
        c->window = NH_NEVER;
        sx_raise(c, SX_HEADER_VALID);
        return;
    }
    c->stats[2]++;
    sx_raise(c, SX_HEADER_ERROR);
    nh_time window = c->window;
    if (c->single && window == NH_NEVER) {
        sx_fall_back(p, c);
        return;
    }
    sx_forget(c);
    c->window = window;
    c->since = nh_now(p);
}

/* ------------------------------------------------------------------ commands */

static uint32_t sx_number(const uint8_t *b, int n) {
    uint32_t v = 0;
    while (n--)
        v = v << 8 | *b++;
    return v;
}
static void sx_unable(nh_part *p, sx_chip *c, const char *why) {
    nh_fault(p, "command 0x%02x: %s", c->opcode, why);
    c->done = SX_FAILED;
}
/* Before it can send or listen it has to know how. */
static bool sx_ready(nh_part *p, sx_chip *c) {
    if (!c->set.chosen || !c->set.lora || c->set.hertz < 1) {
        sx_unable(p, c,
                  !c->set.chosen ? "SetPacketType has to come first"
                  : !c->set.lora ? "the model knows LoRa only"
                                 : "no frequency was set");
        return false;
    }
    return true;
}
/* Bytes of parameters, or -1 for what the sheet does not know, -2 for what the model does not. */
static int sx_wants(uint8_t opcode) {
    switch (opcode) {
    case 0xc1:
    case 0xc5:
        return 0;
    case 0x84:
    case 0x80:
    case 0x9f:
    case 0x96:
    case 0x89:
    case 0x93:
    case 0x9d:
    case 0x8a:
    case 0xa0:
    case 0x07:
        return 1;
    case 0x98:
    case 0x02:
    case 0x8e:
    case 0x8f:
        return 2;
    case 0x83:
    case 0x82:
        return 3;
    case 0x95:
    case 0x97:
    case 0x86:
    case 0x8b:
        return 4;
    case 0x8c:
    case 0x00:
        return 6;
    case 0x88:
        return 7;
    case 0x08:
        return 8;
    case 0x94:
    case 0xd1:
    case 0xd2:
        return -2;
    default:
        return -1;
    }
}
static bool sx_reads(uint8_t opcode) {
    return opcode == 0x1d || opcode == 0x1e || opcode == 0xc0 || (opcode >= 0x10 && opcode <= 0x17 && opcode != 0x16);
}

static void sx_configure(nh_part *p, sx_chip *c) {
    sx_settings *s = &c->set;
    const uint8_t *a = c->arg;
    switch (c->opcode) {
    case 0x86:
        s->hertz = sx_number(a, 4) * 32e6 / 33554432;
        break;
    case 0x8a:
        s->chosen = true;
        s->lora = a[0] == 1;
        break;
    case 0x8b:
        if (a[0] < 5 || a[0] > 12 || !SX_BANDWIDTH[a[1] & 15] || a[2] < 1 || a[2] > 4) {
            sx_unable(p, c, "a spreading factor, bandwidth or coding rate that does not exist");
            break;
        }
        s->sf = a[0];
        s->bandwidth = a[1] & 15;
        s->cr = a[2];
        s->slow = a[3] & 1;
        break;
    case 0x8c:
        s->preamble = (uint16_t)sx_number(a, 2);
        s->implicit = a[2] & 1;
        s->size = a[3];
        s->crc = a[4] & 1;
        s->inverted = a[5] & 1;
        break;
    case 0x8e:
        s->dbm = (int8_t)a[0];
        s->ramp = a[1];
        if (s->dbm < (s->small ? -17 : -9) || s->dbm > (s->small ? 14 : 22))
            sx_unable(p, c, "the power is out of the range of this amplifier");
        s->dbm = (int8_t)(s->dbm > 22 ? 22 : s->dbm < -17 ? -17 : s->dbm);
        break;
    case 0x95:
        s->duty = a[0];
        s->most = a[1];
        s->small = a[2] & 1;
        s->table = a[3];
        if (!s->small)
            s->reg[0x08e7 - SX_FIRST_REGISTER] = 0x38;
        if (!s->small && (a[0] > 4 || a[1] > 7))
            sx_unable(p, c, "more than 4 for paDutyCycle or 7 for hpMax may damage the chip");
        break;
    case 0x8f:
        s->tx_base = a[0];
        s->rx_base = a[1];
        break;
    case 0x08:
        s->mask = (uint16_t)sx_number(a, 2);
        for (int i = 0; i < 3; i++)
            s->to[i] = (uint16_t)sx_number(a + 2 + 2 * i, 2);
        break;
    case 0x88:
        s->cad_symbols = a[0];
        s->cad_exit = a[3];
        s->cad_timeout = sx_number(a + 4, 3);
        break;
    case 0x9f:
        s->on_preamble = a[0] & 1;
        break;
    case 0xa0:
        s->symbols = a[0];
        break;
    case 0x93:
        s->fallback = a[0];
        break;
    case 0x9d:
        s->switches = a[0] & 1;
        break;
    case 0x96:
        s->dcdc = a[0] & 1;
        break;
    case 0x02:
        c->irq &= (uint16_t)~sx_number(a, 2);
        break;
    case 0x07:
        c->errors = 0;
        break;
    case 0x00:
        memset(c->stats, 0, sizeof c->stats);
        break;
    default:
        break;
    }
}

/* NSS has gone up behind a whole command. */
static void sx_execute(nh_part *p, sx_chip *c) {
    int wants = sx_wants(c->opcode), got = c->got - 1;
    if (sx_reads(c->opcode))
        return;
    if (c->opcode == 0x0d || c->opcode == 0x0e) {
        sx_busy(p, c, 5);
        return;
    }
    c->done = SX_NONE;
    if (wants == -2) {
        sx_unable(p, c, "the model does not know it");
        return;
    }
    if (wants < 0 || got < wants) {
        nh_fault(p, wants < 0 ? "0x%02x is no command" : "command 0x%02x came with too few parameters", c->opcode);
        c->done = SX_UNKNOWN;
        return;
    }
    const uint8_t *a = c->arg;
    bool standby = c->mode == SX_RC || c->mode == SX_XOSC;
    switch (c->opcode) {
    case 0x84:
        if (!standby) {
            sx_unable(p, c, "it goes to sleep from standby only");
            break;
        }
        if (a[0] & 1)
            nh_fault(p, "the model does not wake up by the chip's own clock");
        if (!(a[0] & 4))
            c->set.chosen = false;
        c->next = a[0] & 4 ? 1 : 0; /* what it remembers */
        memset(c->buffer, 0, sizeof c->buffer);
        c->mode = SX_SLEEP;
        c->busy = NH_NEVER;
        c->unwilling = nh_now(p) + 500 * NH_US;
        break;
    case 0x80:
        sx_enter(p, c, a[0] & 1 ? SX_XOSC : SX_RC);
        break;
    case 0xc1:
        sx_enter(p, c, SX_FS);
        break;
    case 0x83:
        if (sx_ready(p, c)) {
            c->timeout = sx_number(a, 3);
            sx_enter(p, c, SX_TX);
        }
        break;
    case 0x82:
        if (sx_ready(p, c)) {
            c->timeout = sx_number(a, 3);
            c->single = c->timeout != SX_NEVER_ENDS;
            c->rx_next = c->set.rx_base;
            sx_enter(p, c, SX_RX);
        }
        break;
    case 0xc5:
        if (sx_ready(p, c))
            sx_enter(p, c, SX_CAD);
        break;
    case 0x89:
        if (c->mode != SX_RC)
            sx_unable(p, c, "it calibrates in STDBY_RC only");
        sx_busy(p, c, 3500);
        break;
    case 0x98:
        /* No time is given for this block alone. */
        sx_busy(p, c, 3500);
        break;
    case 0x97:
        /* From now on it waits for a clock that DIO3 feeds, and there is none: these modules have a crystal. */
        sx_unable(p, c, "the module has a crystal, no TCXO at DIO3");
        c->errors |= 0x20;
        break;
    default:
        sx_configure(p, c);
        sx_busy(p, c, 5);
        break;
    }
}

static uint8_t sx_status(const sx_chip *c) {
    static const uint8_t MODE[] = {[SX_RC] = 2, [SX_XOSC] = 3, [SX_FS] = 4, [SX_RX] = 5, [SX_TX] = 6, [SX_CAD] = 5};
    return (uint8_t)(c->mode > SX_START ? MODE[c->mode] << 4 | c->done << 1 : 0);
}
static int sx_loudest(nh_part *p, const sx_chip *c) {
    double most = lora_noise(SX_BANDWIDTH[c->set.bandwidth]);
    for (int i = 0; i < LORA_AT_ONCE; i++)
        if (c->ear.there[i] && lora_ends(&c->ear.in[i]) > nh_now(p) &&
            fabs(c->ear.in[i].hertz - c->set.hertz) < c->ear.in[i].bandwidth)
            most = fmax(most, lora_rssi(&c->ear.in[i], LORA_BESIDE));
    return (int)fmin(fmax(-2 * most, 0), 255);
}
/* The byte that goes out as number `n`, 0 being the opcode's. */
static uint8_t sx_answer(nh_part *p, sx_chip *c, int n) {
    uint32_t at = sx_number(c->arg, 2);
    switch (c->opcode) {
    case 0x1d:
        if (n < 4)
            break;
        at = (at + (uint32_t)n - 4) & 0xffff;
        return at - SX_FIRST_REGISTER < SX_REGISTERS ? c->set.reg[at - SX_FIRST_REGISTER] : 0;
    case 0x1e:
        return n < 3 ? sx_status(c) : c->buffer[(c->arg[0] + n - 3) & 0xff];
    case 0x11:
        return n == 2 ? c->set.lora : sx_status(c);
    case 0x12:
        return n == 2 ? c->irq >> 8 : n == 3 ? c->irq & 0xff : sx_status(c);
    case 0x13:
        return n == 2 ? c->rx_size : n == 3 ? c->rx_start : sx_status(c);
    case 0x14:
        return n == 2 ? c->rssi : n == 3 ? (uint8_t)c->snr : n == 4 ? c->signal : sx_status(c);
    case 0x15:
        return n == 2 ? (uint8_t)sx_loudest(p, c) : sx_status(c);
    case 0x17:
        return n == 2 ? c->errors >> 8 : n == 3 ? c->errors & 0xff : sx_status(c);
    case 0x10:
        if (n >= 2 && n < 8)
            return (uint8_t)(c->stats[n / 2 - 1] >> (n & 1 ? 0 : 8));
        break;
    default:
        break;
    }
    return sx_status(c);
}

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    sx_chip *c = state;
    if (!bits) {
        c->got = 0;
        c->waking = c->mode == SX_SLEEP;
        c->deaf = c->waking || c->busy != NH_NEVER;
        if (c->mode == SX_SLEEP) {
            if (nh_now(p) < c->unwilling)
                nh_fault(p, "NSS falls %.0f us after SetSleep; it needs 500 us to go to sleep",
                         500 - (double)(c->unwilling - nh_now(p)) / (double)NH_US);
            sx_start(p, c, c->next == 0);
            sx_tell(p, c);
        }
        return c->deaf ? 0 : sx_status(c);
    }
    /* Whoever woke it may wait for BUSY and go on. */
    if (c->waking && c->busy == NH_NEVER)
        c->waking = c->deaf = false;
    if (c->deaf) {
        if (!c->waking)
            nh_fault(p, "0x%02x comes while BUSY is high", (unsigned)in);
        c->got = 0;
        return 0;
    }
    int n = c->got++;
    if (n == 0)
        c->opcode = (uint8_t)in;
    else if (n <= (int)sizeof c->arg)
        c->arg[n - 1] = (uint8_t)in;
    if (c->opcode == 0x0d && n >= 3) {
        uint32_t at = (sx_number(c->arg, 2) + (uint32_t)n - 3) & 0xffff;
        if (at - SX_FIRST_REGISTER < SX_REGISTERS)
            c->set.reg[at - SX_FIRST_REGISTER] = (uint8_t)in;
    }
    if (c->opcode == 0x0e && n >= 2)
        c->buffer[(c->arg[0] + n - 2) & 0xff] = (uint8_t)in;
    return sx_reads(c->opcode) ? sx_answer(p, c, n + 1) : sx_status(c);
}
static void spi_over(nh_part *p, void *state, bool whole) {
    sx_chip *c = state;
    bool deaf = c->deaf || c->got == 0;
    c->deaf = c->waking = false;
    if (deaf)
        return;
    if (!whole)
        nh_fault(p, "NSS rises within a byte of command 0x%02x", c->opcode);
    else
        sx_execute(p, c);
    c->got = 0;
    sx_tell(p, c);
}

/* ------------------------------------------------------------------ time */

static void sx_ready_now(nh_part *p, sx_chip *c) {
    c->busy = NH_NEVER;
    nh_time now = nh_now(p);
    switch (c->mode) {
    case SX_START:
        c->mode = c->next;
        break;
    case SX_TX:
        if (!c->on_air)
            sx_send(p, c);
        break;
    case SX_RX:
        if (c->since != NH_NEVER)
            break;
        c->since = now;
        if (c->timeout && c->timeout != SX_NEVER_ENDS)
            c->window = now + sx_steps(c->timeout);
        if (c->set.symbols) {
            lora_frame as = sx_as(c);
            nh_time end = now + (nh_time)c->set.symbols * lora_symbol(&as);
            c->window = end < c->window ? end : c->window;
        }
        sx_listen(p, c);
        break;
    case SX_CAD: {
        if (c->since != NH_NEVER)
            break;
        /* Page 42: the symbols, and half of one to think about them. */
        lora_frame as = sx_as(c);
        c->since = now;
        c->ends = now + (nh_time)(2 * (1 << (c->set.cad_symbols & 7)) + 1) * lora_symbol(&as) / 2;
        break;
    }
    default:
        break;
    }
}
static void sx_cad_over(nh_part *p, sx_chip *c) {
    lora_frame as = sx_as(c);
    bool found = false;
    for (int i = 0; i < LORA_AT_ONCE; i++) {
        const lora_frame *f = &c->ear.in[i];
        found |= c->ear.there[i] && f->sf == as.sf && f->bandwidth == as.bandwidth &&
                 fabs(f->hertz - as.hertz) <= 0.25 * f->bandwidth && lora_rssi(f, LORA_BESIDE) >= sx_least(p, c) &&
                 f->begins <= c->since && lora_ends(f) >= nh_now(p);
    }
    sx_raise(c, SX_CAD_DONE | (found ? SX_CAD_DETECTED : 0));
    if (!found || c->set.cad_exit != 1) {
        sx_enter(p, c, SX_RC);
        return;
    }
    nh_time since = c->since;
    sx_enter(p, c, SX_RX);
    c->busy = NH_NEVER;
    c->since = since;
    c->single = true;
    c->rx_next = c->set.rx_base;
    c->window = nh_now(p) + sx_steps(c->set.cad_timeout);
    sx_listen(p, c);
}
static void sx_wake(nh_part *p, void *state) {
    sx_chip *c = state;
    nh_time now = nh_now(p);
    if (c->busy <= now)
        sx_ready_now(p, c);
    if (c->preamble <= now) {
        c->preamble = NH_NEVER;
        sx_raise(c, SX_PREAMBLE);
        if (c->set.on_preamble || c->set.symbols)
            c->window = NH_NEVER;
    }
    if (c->header <= now)
        sx_header(p, c);
    if (c->ends <= now) {
        c->ends = NH_NEVER;
        if (c->mode == SX_TX) {
            c->on_air = false;
            c->done = SX_SENT;
            sx_raise(c, SX_TX_DONE);
            sx_fall_back(p, c);
        } else if (c->mode == SX_RX) {
            sx_received(p, c);
        } else if (c->mode == SX_CAD) {
            sx_cad_over(p, c);
        }
    }
    if (c->window <= now) {
        sx_raise(c, SX_TIMEOUT);
        sx_enter(p, c, SX_RC);
    }
    sx_tell(p, c);
}

/* ------------------------------------------------------------------ callbacks */

static void sx_power(nh_part *p, void *state, bool on) {
    sx_chip *c = state;
    if (!on)
        return;
    c->low = c->busy = NH_NEVER;
    sx_forget(c);
    nh_pull(p, SX_NRESET, NH_HIGH);
    sx_reset(p, c);
    sx_tell(p, c);
}
static void sx_edge(nh_part *p, void *state, int pin, bool high) {
    sx_chip *c = state;
    if (pin == SX_NRESET) {
        if (!high) {
            c->low = nh_now(p);
            return;
        }
        nh_time low = c->low == NH_NEVER ? 0 : nh_now(p) - c->low;
        c->low = NH_NEVER;
        if (low >= 50 * NH_US)
            sx_reset(p, c);
        else if (low)
            nh_note(p, "NRESET was low for %.0f us; it needs 50 us", (double)low / (double)NH_US);
        sx_tell(p, c);
        return;
    }
    if (c->low == NH_NEVER)
        spi_edge(p, state, &c->wire, pin, high);
}
static uint32_t sx_spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    sx_chip *c = state;
    return c->low == NH_NEVER ? spi_asked(p, state, &c->wire, port, in, bits) : 0xff;
}
static void sx_radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    sx_chip *c = state;
    if (lora_comes(&c->ear, nh_now(p), bytes, length) < 0)
        return;
    sx_listen(p, c);
    sx_plan(p, c);
}

#define SX126X_MODEL(symbol)                                                                                           \
    const nh_model symbol = {                                                                                          \
        .name = #symbol,                                                                                               \
        .state_size = sizeof(sx_chip),                                                                                 \
        .power = sx_power,                                                                                             \
        .wake = sx_wake,                                                                                               \
        .edge = sx_edge,                                                                                               \
        .spi = sx_spi,                                                                                                 \
        .radio = sx_radio,                                                                                             \
    }

#endif
