/* Waveshare's 4.2 inch electronic paper, version 2: an SSD1683 behind its glass, after "4.2inch e-Paper V2 User
 * Manual". Page and what stands there: 8 currents and the time of a picture, 9 SPI, 13 the rows, 17 sleep, the order of
 * the bytes and the reset, 20 what a picture goes through, 32 the circuit around it, 34 the commands in their order.
 *
 * Its converter works here with the coil, the transistor and the three diodes that stand around it: they have to bring
 * VGH to 20 V and VGL to -20 V before a picture comes, and the model says so if they do not. After that the voltages
 * are held and the converter rests, for 3 s of its pulses would be most of the work of a simulation.
 *
 * Estimates: how long the transistor conducts (1 us) and how long it does not (2.6 us), for how long it may take
 * (120 ms: three times the longest phase of command 0x0c), how long the resets keep it busy, and that a picture that
 * is interrupted stays as it was.
 *
 * Left out: the flicker of a new picture and the shadow of the old one; pictures in part and in a hurry, which count
 * as a full one; waveforms of a program's own; the temperature sensor; reading. */
#include "nh_model.h"

#include <string.h>

#define SPI_SCK PIN_SCL
#define SPI_MOSI PIN_SDA
#define SPI_MISO PIN_SDA /* never driven */
#include "model/spi/spi.h"

enum { DRIVER_OUTPUT = 0x01, DEEP_SLEEP = 0x10, ENTRY = 0x11, SOFT_RESET = 0x12, ACTIVATE = 0x20 };
enum { UPDATE_2 = 0x22, WRITE = 0x24, WRITE_RED = 0x26, WAVEFORM = 0x32 };
enum { X_RANGE = 0x44, Y_RANGE = 0x45, X_AT = 0x4e, Y_AT = 0x4f };

#define COLUMNS 400
#define ROWS 300
#define ROW_BYTES 50

#define SHOWS (3 * NH_S)
#define RESETS (2 * NH_MS)
#define NO_RESET (10 * NH_US)
#define PUMP_ON (1 * NH_US)
#define PUMP_OFF (2600 * NH_NS)
#define PUMPS_AT_MOST (120 * NH_MS)
#define DRAINS (10 * NH_MS)
#define VGH_IS 19.5
#define VGL_IS -18.0
#define ASLEEP_AMPS 2e-6 /* typical; 5 uA at the most, see `worst` */
#define WORST_AMPS 5e-6
#define AWAKE_AMPS 50e-6 /* an estimate: the document leaves its sleep with memory open */
#define SHOWS_AMPS 5.6e-3

typedef enum { IDLE, RESETTING, PUMPING, SHOWING, DRAINING, ASLEEP } doing;

typedef struct paper {
    spi_wire wire;
    doing doing;
    uint8_t command;
    uint8_t arg[4];
    int args;      /* bytes since the command */
    nh_time fell;  /* RES, or NH_NEVER while it is high */
    nh_time began; /* the converter */
    bool on;       /* its transistor */
    bool carries;  /* a current has come through the resistor at RESE */
    uint8_t entry, stages;
    int gates;
    int first[2], last[2], at[2]; /* bytes in a row, and rows */
    bool told;
    uint8_t ram[ROWS][ROW_BYTES]; /* 1 is white */
    uint8_t glass[ROWS][ROW_BYTES];
} paper;

static void held(nh_part *p, double high, double low, double source, bool on) {
    nh_tune(p, ELEM_GH_VOLTS, high);
    nh_tune(p, ELEM_GL_VOLTS, low);
    nh_tune(p, ELEM_SH_VOLTS, source);
    nh_tune(p, ELEM_SL_VOLTS, source);
    nh_tune(p, ELEM_ON_GH_CLOSED, on);
    nh_tune(p, ELEM_ON_GL_CLOSED, on);
    nh_tune(p, ELEM_ON_SH_CLOSED, on);
    nh_tune(p, ELEM_ON_SL_CLOSED, on);
}

static void becomes(nh_part *p, paper *s, doing next) {
    double asleep = ASLEEP_AMPS + (WORST_AMPS - ASLEEP_AMPS) * nh_stimulus(p, STIM_LEAKY);
    s->doing = next;
    nh_time t = nh_now(p);
    nh_wake_at(p, next == RESETTING  ? t + RESETS
                  : next == PUMPING  ? t
                  : next == SHOWING  ? t + SHOWS
                  : next == DRAINING ? t + DRAINS
                                     : NH_NEVER);
    nh_load(p, PIN_VCI, next == SHOWING ? SHOWS_AMPS : next == ASLEEP ? asleep : AWAKE_AMPS);
    nh_drive(p, PIN_BUSY, next == IDLE ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_GDR, NH_LOW);
    nh_tune(p, ELEM_CORE_VOLTS, next == ASLEEP ? 0 : 1.8);
    if (next == SHOWING)
        held(p, 20, 20, 15, true);
    else if (next == DRAINING) /* VGH goes no lower than the coil lets it */
        held(p, nh_volts(p, PIN_VCI), 0, 0, true);
    else
        held(p, 0, 0, 0, false);
}

static void defaults(paper *s) {
    s->command = 0;
    s->args = 0;
    s->entry = 3;
    s->stages = 0xff;
    s->gates = ROWS;
    s->first[0] = s->first[1] = s->at[0] = s->at[1] = 0;
    s->last[0] = ROW_BYTES - 1;
    s->last[1] = ROWS - 1;
}

static void forgets(paper *s) {
    uint32_t noise = 1;
    for (size_t i = 0; i < sizeof s->ram; i++) {
        noise = noise * 1664525u + 1013904223u;
        ((uint8_t *)s->ram)[i] = (uint8_t)(noise >> 24);
    }
}

/* The byte goes there, and the place moves on within the window. */
static void put(nh_part *p, paper *s, uint8_t byte) {
    int x = s->at[0], y = s->at[1];
    if (x < ROW_BYTES && y < ROWS)
        s->ram[y][x] = byte;
    else if (!s->told) {
        nh_note(p, "a byte at %d in row %d is beyond the %d x %d of the glass", x, y, ROW_BYTES, ROWS);
        s->told = true;
    }
    int fast = s->entry & 4 ? 1 : 0;
    for (int n = 0; n < 2; n++) {
        int axis = n ? !fast : fast;
        bool over = s->at[axis] == s->last[axis];
        s->at[axis] = over ? s->first[axis] : s->at[axis] + (s->entry >> axis & 1 ? 1 : -1);
        if (!over)
            break;
    }
}

static void show(nh_part *p, paper *s) {
    if (!(s->stages & 0x04)) /* only clock, voltages, temperature or waveform */
        return;
    if (s->stages & 0x08)
        nh_note(p, "a picture in the second mode: here it takes as long as a full one, and all of it is new");
    if (s->gates < ROWS)
        nh_note(p, "0x01 drives %d rows of %d", s->gates, ROWS);
    s->began = nh_now(p);
    s->on = s->carries = false;
    becomes(p, s, PUMPING);
}

static void command(nh_part *p, paper *s, uint8_t c) {
    s->command = c;
    s->args = 0;
    if (c == SOFT_RESET) {
        defaults(s);
        becomes(p, s, RESETTING);
    } else if (c == ACTIVATE) {
        show(p, s);
    } else if (c == WAVEFORM) {
        nh_note(p, "a waveform of the program's own: here the picture comes as with the one of the maker");
    }
}

static void data(nh_part *p, paper *s, uint8_t byte) {
    if (s->command == WRITE) {
        put(p, s, byte);
        return;
    }
    if (s->args >= 4)
        return;
    s->arg[s->args++] = byte;
    const uint8_t *a = s->arg;
    int n = s->args;
    if (s->command == DRIVER_OUTPUT && n == 2)
        s->gates = (a[0] | (a[1] & 1) << 8) + 1;
    else if (s->command == DRIVER_OUTPUT && n == 3 && a[2] & 7)
        nh_note(p, "0x01 asks for another order of the rows, which this model does not follow");
    else if (s->command == DEEP_SLEEP && a[0] & 3) {
        if (a[0] & 2)
            forgets(s);
        becomes(p, s, ASLEEP);
    } else if (s->command == ENTRY)
        s->entry = byte & 7;
    else if (s->command == UPDATE_2)
        s->stages = byte;
    else if (s->command == X_RANGE && n == 2) {
        s->first[0] = a[0] & 0x3f;
        s->last[0] = a[1] & 0x3f;
    } else if (s->command == Y_RANGE && n == 4) {
        s->first[1] = a[0] | (a[1] & 1) << 8;
        s->last[1] = a[2] | (a[3] & 1) << 8;
    } else if (s->command == X_AT)
        s->at[0] = byte & 0x3f;
    else if (s->command == Y_AT && n == 2)
        s->at[1] = a[0] | (a[1] & 1) << 8;
}

/* DC counts at the last bit of a byte. */
static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    paper *s = state;
    if (!bits || s->fell != NH_NEVER || s->doing == ASLEEP)
        return SPI_SILENT;
    if (s->doing != IDLE) {
        nh_fault(p, "0x%02x comes while BUSY is high", (unsigned)in);
        s->command = 0;
        return SPI_SILENT;
    }
    if (nh_level(p, PIN_DC))
        data(p, s, (uint8_t)in);
    else
        command(p, s, (uint8_t)in);
    return SPI_SILENT;
}
static void spi_over(nh_part *p, void *state, bool whole) {
    (void)state;
    if (!whole)
        nh_note(p, "CS goes high within a byte, which is lost");
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return spi_asked(p, state, &((paper *)state)->wire, port, in, bits);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    paper *s = state;
    if (pin == PIN_RES && !high) {
        s->fell = nh_now(p);
    } else if (pin == PIN_RES && s->fell != NH_NEVER) {
        nh_time low = nh_now(p) - s->fell;
        s->fell = NH_NEVER;
        if (low < NO_RESET) {
            nh_note(p, "RES was low for less than 10 us");
        } else {
            if (s->doing == SHOWING || s->doing == PUMPING)
                nh_note(p, "a reset ends the picture before it is there");
            defaults(s);
            becomes(p, s, RESETTING);
        }
    }
    spi_edge(p, state, &s->wire, pin, high);
}

/* One beat of the converter: the transistor goes off after its time and on again after the other. */
static void pumps(nh_part *p, paper *s) {
    if (s->on) {
        s->carries = s->carries || nh_volts(p, PIN_RESE) > 0.05;
        s->on = false;
        nh_drive(p, PIN_GDR, NH_LOW);
        nh_wake_at(p, nh_now(p) + PUMP_OFF);
        return;
    }
    double high = nh_volts(p, PIN_VGH), low = nh_volts(p, PIN_VGL);
    if (high >= VGH_IS && low <= VGL_IS) {
        becomes(p, s, SHOWING);
        return;
    }
    if (nh_now(p) - s->began > PUMPS_AT_MOST) {
        nh_fault(p, "no voltage for a picture: VGH has %.1f V and wants 20, VGL has %.1f and wants -20, %s", high, low,
                 s->carries ? "though current flows through RESE" : "and no current comes through RESE");
        becomes(p, s, IDLE);
        return;
    }
    /* Above its voltage it waits for the other one. */
    s->on = high < 21;
    nh_drive(p, PIN_GDR, s->on ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + PUMP_ON);
}

static void wake(nh_part *p, void *state) {
    paper *s = state;
    if (s->doing == PUMPING) {
        pumps(p, s);
    } else if (s->doing == SHOWING) {
        for (int y = 0; y < ROWS && y < s->gates; y++)
            memcpy(s->glass[y], s->ram[y], ROW_BYTES);
        becomes(p, s, DRAINING);
    } else if (s->doing == RESETTING || s->doing == DRAINING) {
        becomes(p, s, IDLE);
    }
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    paper *s = state;
    (void)value;
    if (index == STIM_LEAKY && s->doing == ASLEEP)
        becomes(p, s, ASLEEP);
}

static void power(nh_part *p, void *state, bool on) {
    paper *s = state;
    if (!on)
        return;
    forgets(s);
    defaults(s);
    /* White, as the maker clears it. */
    memset(s->glass, 0xff, sizeof s->glass);
    s->fell = nh_level(p, PIN_RES) ? NH_NEVER : nh_now(p);
    becomes(p, s, RESETTING);
}

static void frame(nh_part *p, const void *state, nh_frame *out) {
    const paper *s = state;
    (void)p;
    out->width = COLUMNS;
    out->height = ROWS;
    out->rgb = false;
    for (int y = 0; y < ROWS; y++)
        for (int x = 0; x < COLUMNS; x++)
            out->pixels[y * COLUMNS + x] = s->glass[y][x / 8] >> (7 - x % 8) & 1 ? 255 : 0;
}

const nh_model ssd1683 = {
    .name = "SSD1683",
    .state_size = sizeof(paper),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
    .frame = frame,
};
