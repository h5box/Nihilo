/* Awinic AW9523B, after V1.1.1. An LED at a pin is a current source to ground, an element of the part.
 *
 * INTN goes low 8 us after an input has changed, and high when the port it belongs to is read. The time from
 * RSTN going low to the reset is the 20 us that the maker asks for; shorter ones do nothing. */
#include "nh_model.h"
#include <string.h>

#define SETTLING (8 * NH_US)
#define RESETTING (20 * NH_US)
#define FULL_SCALE 37e-3
enum { INPUT = 0, OUTPUT = 2, CONFIG = 4, QUIET = 6, ID = 0x10, CTL, MODE, DIM = 0x20, RESET = 0x7f };
enum { PUSH_PULL = 0x10 };

static const int pins[16] = {PIN_P0_0, PIN_P0_1, PIN_P0_2, PIN_P0_3, PIN_P0_4, PIN_P0_5, PIN_P0_6, PIN_P0_7,
                             PIN_P1_0, PIN_P1_1, PIN_P1_2, PIN_P1_3, PIN_P1_4, PIN_P1_5, PIN_P1_6, PIN_P1_7};
static const int sinks[16] = {ELEM_LED00_AMPS, ELEM_LED01_AMPS, ELEM_LED02_AMPS, ELEM_LED03_AMPS,
                              ELEM_LED04_AMPS, ELEM_LED05_AMPS, ELEM_LED06_AMPS, ELEM_LED07_AMPS,
                              ELEM_LED10_AMPS, ELEM_LED11_AMPS, ELEM_LED12_AMPS, ELEM_LED13_AMPS,
                              ELEM_LED14_AMPS, ELEM_LED15_AMPS, ELEM_LED16_AMPS, ELEM_LED17_AMPS};
/* The dimmers begin with P1_0 to P1_3, then come P0_0 to P0_7 and P1_4 to P1_7. */
static const uint8_t dimmer[16] = {4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 12, 13, 14, 15};

typedef struct chip {
    uint8_t reg[256], seen[2];
    uint8_t at;
    bool commanded, asleep, told, rings[2];
    nh_time settled, reset; /* or NH_NEVER */
} chip;

static bool bit(const chip *c, int first, int pin) {
    return c->reg[first + pin / 8] >> pin % 8 & 1;
}

static uint8_t inputs(nh_part *p, int port) {
    uint8_t bits = 0;
    for (int i = 0; i < 8; i++)
        bits |= (uint8_t)(nh_level(p, pins[8 * port + i]) << i);
    return bits;
}

static void show(nh_part *p, const chip *c) {
    for (int i = 0; i < 16; i++) {
        bool led = !bit(c, MODE, i);
        nh_out high = i >= 8 || c->reg[CTL] & PUSH_PULL ? NH_HIGH : NH_Z;
        nh_drive(p, pins[i], led || bit(c, CONFIG, i) ? NH_Z : bit(c, OUTPUT, i) ? high : NH_LOW);
        double share = (4 - (c->reg[CTL] & 3)) / 4.0 * c->reg[DIM + dimmer[i]] / 255;
        nh_tune(p, sinks[i], led ? FULL_SCALE * share : 0);
    }
    nh_drive(p, PIN_INTN, c->rings[0] || c->rings[1] ? NH_LOW : NH_Z);
}

static void ask(nh_part *p, const chip *c) {
    nh_wake_at(p, c->settled < c->reset ? c->settled : c->reset);
}

/* Table 1: AD0 for the lower halves of both ports, AD1 for the upper ones. */
static void reset(nh_part *p, chip *c) {
    memset(c, 0, sizeof *c);
    c->reg[OUTPUT] = c->reg[OUTPUT + 1] =
        (uint8_t)((nh_level(p, PIN_AD0) ? 0x0f : 0) | (nh_level(p, PIN_AD1) ? 0xf0 : 0));
    c->reg[MODE] = c->reg[MODE + 1] = 0xff;
    c->reg[ID] = 0x23;
    c->settled = c->reset = NH_NEVER;
    c->seen[0] = inputs(p, 0);
    c->seen[1] = inputs(p, 1);
    c->asleep = !nh_level(p, PIN_RSTN);
    show(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    if (!nh_level(p, PIN_AD0) || !nh_level(p, PIN_AD1))
        nh_fault(p, "AD0 or AD1 is low: this part is described with the address 0x5b, both high");
    nh_load(p, PIN_VCC, 0.1e-6);
    reset(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_RSTN) {
        c->reset = high ? NH_NEVER : nh_now(p) + RESETTING;
        if (high)
            c->asleep = false;
    } else if (pin != PIN_SCL && pin != PIN_SDA && pin != PIN_AD0 && pin != PIN_AD1 && !c->asleep) {
        c->settled = nh_now(p) + SETTLING;
    }
    ask(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->reset <= nh_now(p)) {
        reset(p, c);
        return;
    }
    if (c->settled <= nh_now(p)) {
        c->settled = NH_NEVER;
        for (int port = 0; port < 2; port++) {
            uint8_t now = inputs(p, port);
            if ((now ^ c->seen[port]) & c->reg[CONFIG + port] & ~c->reg[QUIET + port] & c->reg[MODE + port])
                c->rings[port] = true;
            c->seen[port] = now;
        }
        show(p, c);
    }
    ask(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port, (void)read;
    c->commanded = false;
    return !c->asleep;
}

static bool known(uint8_t at) {
    return at < 8 || (at >= ID && at <= MODE + 1) || (at >= DIM && at < DIM + 16) || at == RESET;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->commanded) {
        c->at = byte;
        c->commanded = true;
        if (!known(byte) && !c->told) {
            nh_note(p, "register 0x%02x is reserved: the maker forbids to use it", byte);
            c->told = true;
        }
        return true;
    }
    uint8_t at = c->at++;
    if (at == RESET && !byte) {
        reset(p, c);
        return true;
    }
    if (at == CTL && byte & 0xec && !c->told) {
        nh_note(p, "CTL is set to 0x%02x, but only the bits 0x13 are for use", byte);
        c->told = true;
    }
    if (known(at) && at >= OUTPUT && at != ID)
        c->reg[at] = byte;
    show(p, c);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    uint8_t at = c->at++;
    (void)port;
    if (at >= OUTPUT)
        return at >= DIM ? 0 : c->reg[at];
    c->rings[at] = false;
    c->seen[at] = inputs(p, at);
    show(p, c);
    return c->seen[at];
}

const nh_model aw9523b = {
    .name = "aw9523b",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
