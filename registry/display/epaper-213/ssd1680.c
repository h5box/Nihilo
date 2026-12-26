/* Waveshare's 2.13 inch electronic paper, version 4: an SSD1680, after "SSD1680", Rev 0.14 of Solomon Systech, its
 * glass, and the board with its switch on RST. How long a picture takes and what it draws: "2.13inch e-Paper V4
 * Specification", page 9. SPI is that of its pages 10 and 12, whose clock is low before the first bit and after the
 * last: mode 0.
 *
 * Estimates: how long the resets keep it busy, how long RST may be low until the board has lost its supply, and that a
 * picture that is interrupted stays as it was.
 *
 * Left out: the flicker of a new picture and the shadow of the old one; the waveforms for fast and for partial
 * pictures, and those that a program brings along, which count as a full one; the second colour; the temperature
 * sensor; reading. And with its supply off the display is black here, while the real one keeps its picture. */
#include "display/oled-096/font8x8.h"
#include "nh_model.h"

#include <string.h>

#define SPI_SCK PIN_CLK
#define SPI_MOSI PIN_DIN
#define SPI_MISO PIN_DIN /* never driven: the board has no way back */
#include "model/spi/spi.h"

enum { DRIVER_OUTPUT = 0x01, DEEP_SLEEP = 0x10, ENTRY = 0x11, SOFT_RESET = 0x12, ACTIVATE = 0x20, UPDATE_1 = 0x21 };
enum { UPDATE_2 = 0x22, WRITE = 0x24, WRITE_RED = 0x26, WAVEFORM = 0x32 };
enum { X_RANGE = 0x44, Y_RANGE = 0x45, X_AT = 0x4e, Y_AT = 0x4f };

#define COLUMNS 122
#define ROWS 250
#define RAM_BYTES 22 /* of a row: 176 sources */
#define RAM_ROWS 296
#define GLASS_BYTES 16

#define SHOWS (3 * NH_S)
#define RESETS (2 * NH_MS)
#define NO_RESET (10 * NH_US)
#define SWITCHES_OFF (10 * NH_MS)
/* The regulator of the board takes some 90 uA whatever the glass does, an estimate; the rest is the most of the
 * controller. */
#define REGULATOR 90e-6
#define ASLEEP_AMPS (REGULATOR + 5e-6)
#define AWAKE_AMPS (REGULATOR + 35e-6)
#define SHOWS_AMPS 8e-3 /* 26.4 mW at 3.3 V, says the page of the shop */
#define OFF_AMPS 10e-9  /* "standby", says the same */

typedef enum { IDLE, RESETTING, SHOWING, ASLEEP, OFF } doing;

typedef struct paper {
    spi_wire wire;
    doing doing;
    uint8_t command;
    uint8_t arg[4];
    int args;     /* bytes since the command */
    nh_time fell; /* RST, or NH_NEVER while it is high */
    nh_time done; /* with what it does, or NH_NEVER */
    uint8_t entry, stages, sources;
    int gates;
    int first[2], last[2], at[2]; /* bytes in a row, and rows */
    bool told;
    uint8_t ram[RAM_ROWS][RAM_BYTES]; /* 1 is white */
    uint8_t glass[ROWS][GLASS_BYTES];
} paper;

static void plan(nh_part *p, const paper *s) {
    nh_time off = s->fell != NH_NEVER && s->doing != OFF ? s->fell + SWITCHES_OFF : NH_NEVER;
    nh_wake_at(p, off < s->done ? off : s->done);
}

static void becomes(nh_part *p, paper *s, doing next) {
    static const double AMPS[] = {[IDLE] = AWAKE_AMPS,
                                  [RESETTING] = AWAKE_AMPS,
                                  [SHOWING] = SHOWS_AMPS,
                                  [ASLEEP] = ASLEEP_AMPS,
                                  [OFF] = OFF_AMPS};
    s->doing = next;
    s->done = next == RESETTING ? nh_now(p) + RESETS : next == SHOWING ? nh_now(p) + SHOWS : NH_NEVER;
    nh_load(p, PIN_VCC, AMPS[next]);
    nh_drive(p, PIN_BUSY, next == OFF ? NH_Z : next == IDLE ? NH_LOW : NH_HIGH);
    plan(p, s);
}

static void defaults(paper *s) {
    s->command = 0;
    s->args = 0;
    s->entry = 3;
    s->stages = 0xff;
    s->sources = 0;
    s->gates = RAM_ROWS;
    s->first[0] = s->first[1] = s->at[0] = s->at[1] = 0;
    s->last[0] = RAM_BYTES - 1;
    s->last[1] = RAM_ROWS - 1;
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
    if (x < RAM_BYTES && y < RAM_ROWS)
        s->ram[y][x] = byte;
    else if (!s->told)
        nh_note(p, "a byte at %d in row %d is beyond the %d x %d that it has memory for", x, y, RAM_BYTES, RAM_ROWS);
    s->told = s->told || x >= RAM_BYTES || y >= RAM_ROWS;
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
        nh_note(p, "a partial picture: here it takes as long as a whole one, and all of it is new");
    if (!s->sources)
        nh_fault(p,
                 "the glass begins at the 8th source: 0x21 wants 0x80 as its second byte, or the picture is shifted");
    if (s->gates < ROWS)
        nh_note(p, "0x01 drives %d rows of %d", s->gates, ROWS);
    becomes(p, s, SHOWING);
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
    else if (s->command == UPDATE_1 && n == 2)
        s->sources = byte >> 7;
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

static void reset(nh_part *p, paper *s) {
    nh_time low = nh_now(p) - s->fell;
    s->fell = NH_NEVER;
    if (low < NO_RESET) {
        nh_note(p, "RST was low for less than 10 us");
        plan(p, s);
        return;
    }
    if (s->doing == SHOWING)
        nh_note(p, "a reset ends the picture before it is there");
    defaults(s);
    becomes(p, s, RESETTING);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    paper *s = state;
    if (pin == PIN_RST && !high) {
        s->fell = nh_now(p);
        plan(p, s);
    } else if (pin == PIN_RST && s->fell != NH_NEVER)
        reset(p, s);
    spi_edge(p, state, &s->wire, pin, high);
}

static void wake(nh_part *p, void *state) {
    paper *s = state;
    if (s->fell != NH_NEVER && s->doing != OFF && nh_now(p) >= s->fell + SWITCHES_OFF) {
        if (s->doing == SHOWING)
            nh_fault(p, "RST is low while a picture comes, and its board switches it off");
        forgets(s);
        becomes(p, s, OFF);
        return;
    }
    if (s->doing == SHOWING)
        for (int y = 0; y < ROWS && y < s->gates; y++)
            memcpy(s->glass[y], s->ram[y], GLASS_BYTES);
    if (s->doing == SHOWING || s->doing == RESETTING)
        becomes(p, s, IDLE);
}

static void power(nh_part *p, void *state, bool on) {
    paper *s = state;
    if (!on)
        return;
    forgets(s);
    defaults(s);
    /* White, as the maker clears it. */
    memset(s->glass, 0xff, sizeof s->glass);
    s->fell = nh_level(p, PIN_RST) ? NH_NEVER : nh_now(p);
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

/* Those of epaper.c, whose dots just become larger. */
static const nh_font LETTERS = {FONT, .smooth = false};

const nh_model ssd1680 = {
    .name = "SSD1680",
    .state_size = sizeof(paper),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .frame = frame,
    .font = &LETTERS,
};
