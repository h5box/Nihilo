/* st77xx.h - a colour screen with an ST7735S or ST7789V behind four wires, for the model of one screen.
 *
 * "ST7735S", version 2.1 of Sitronix, and "ST7789V", version 1.3. The commands that draw are the same in both.
 * Whoever includes this says what is particular to the glass:
 *
 *     TFT               name of the model
 *     COLUMNS, ROWS     what can be seen
 *     RAM_COLUMNS, RAM_ROWS   what the controller has memory for
 *     LEFT, TOP         where in it the glass begins
 *     BLUE_FIRST        1 if the filters of the glass stand in the order blue, green, red
 *     NEGATIVE          1 if the glass shows the negative until INVON
 *     WAKES             how long it wants to be left alone after SLPOUT
 *     AWAKE_AMPS        at VDD, of the whole module
 *
 * What it does not do: read anything back over SDA, scroll, show part of its rows, idle with 8 colours,
 * change its voltages or its gamma. Those commands are taken, their parameters are skipped. */
#include "display/oled-096/font8x8.h"
#include "nh_model.h"

#include <math.h>
#include <string.h>

#define SPI_SCK PIN_SCL
#define SPI_MOSI PIN_SDA
#define SPI_MISO PIN_SDA /* never driven: it is silent */
/* Modes 0 and 3: bits are taken at the rising edge, wherever the clock rests. */
#define SPI_CPOL nh_level(p, SPI_SCK)
#define SPI_CPHA (w->rests)
#include "model/spi/spi.h"

enum {
    SWRESET = 0x01,
    SLPIN = 0x10,
    SLPOUT = 0x11,
    INVOFF = 0x20,
    INVON = 0x21,
    DISPOFF = 0x28,
    DISPON = 0x29,
    CASET = 0x2a,
    RASET = 0x2b,
    RAMWR = 0x2c,
    MADCTL = 0x36,
    COLMOD = 0x3a,
    RAMWRC = 0x3c,
};
enum { MY = 0x80, MX = 0x40, MV = 0x20, BGR = 0x08 };

/* Both sheets, "Reset Timing": 5 ms until it listens, 120 ms until it may be woken; shorter than 5 us is no reset. */
#define LISTENS (5 * NH_MS)
#define MAY_WAKE (120 * NH_MS)
#define NO_RESET (5 * NH_US)
/* Both modules, asleep: VDD and VDDIO together. */
#define ASLEEP_AMPS 20e-6
/* Both modules: the light has its full strength at that. ELEMENT_EYE carries a tenth of it, smoothed. */
#define LIGHT_AMPS 20e-3

typedef struct screen {
    spi_wire wire;
    uint8_t command, madctl, colmod;
    uint8_t arg[4];
    int args; /* bytes since the command */
    bool awake, on, inverted;
    nh_time fell;                      /* RESET, or NH_NEVER while it is high */
    nh_time listens;                   /* from then on it takes commands */
    nh_time may_wake;                  /* from then on SLPOUT */
    uint16_t first[2], last[2], at[2]; /* the window and the place in it: column and row of CASET and RASET */
    uint32_t bits;                     /* of a pixel that has not come whole */
    int have;
    bool lost; /* the log has the pixel beyond the memory */
    uint8_t pixel[ROWS][COLUMNS][3];
} screen;

static void draws(nh_part *p, const screen *s) {
    nh_tune(p, ELEM_SELF_AMPS, s->awake ? AWAKE_AMPS : ASLEEP_AMPS);
}

/* Memory stays as it is. After SWRESET MADCTL and COLMOD do, too. */
static void reset(nh_part *p, screen *s, bool by_pin) {
    s->awake = s->on = s->inverted = false;
    s->command = 0;
    s->args = 0;
    if (by_pin) {
        s->madctl = 0;
        s->colmod = 6;
    }
    s->first[0] = s->first[1] = 0;
    s->last[0] = (s->madctl & MV ? RAM_ROWS : RAM_COLUMNS) - 1;
    s->last[1] = (s->madctl & MV ? RAM_COLUMNS : RAM_ROWS) - 1;
    s->listens = nh_now(p) + LISTENS;
    s->may_wake = nh_now(p) + MAY_WAKE;
    draws(p, s);
}

/* One pixel, red first, and the place moves on. */
static void put(nh_part *p, screen *s, uint8_t red, uint8_t green, uint8_t blue) {
    int column = s->at[s->madctl & MV ? 1 : 0], row = s->at[s->madctl & MV ? 0 : 1];
    if (column >= RAM_COLUMNS || row >= RAM_ROWS) {
        if (!s->lost)
            nh_note(p, "a pixel at %d, %d is beyond the %d x %d that it has memory for", s->at[0], s->at[1],
                    RAM_COLUMNS, RAM_ROWS);
        s->lost = true;
    } else {
        column = (s->madctl & MX ? RAM_COLUMNS - 1 - column : column) - LEFT;
        row = (s->madctl & MY ? RAM_ROWS - 1 - row : row) - TOP;
        if (column >= 0 && column < COLUMNS && row >= 0 && row < ROWS)
            memcpy(s->pixel[row][column], (uint8_t[3]){red, green, blue}, 3);
    }
    if (s->at[0]++ < s->last[0])
        return;
    s->at[0] = s->first[0];
    if (s->at[1]++ >= s->last[1])
        s->at[1] = s->first[1];
}

/* A channel of `bits` bits, spread over 0 to 255. */
static uint8_t channel(uint32_t v, int bits) {
    uint32_t most = (1u << bits) - 1;
    return (uint8_t)(((v & most) * 255 + most / 2) / most);
}

static void picture(nh_part *p, screen *s, uint8_t byte) {
    int format = s->colmod & 7, whole = format == 3 ? 12 : format == 5 ? 16 : 24;
    s->bits = s->bits << 8 | byte;
    s->have += 8;
    if (s->have < whole)
        return;
    s->have -= whole;
    uint32_t v = s->bits >> s->have;
    if (format == 3)
        put(p, s, channel(v >> 8, 4), channel(v >> 4, 4), channel(v, 4));
    else if (format == 5)
        put(p, s, channel(v >> 11, 5), channel(v >> 5, 6), channel(v, 5));
    else
        put(p, s, channel(v >> 18, 6), channel(v >> 10, 6), channel(v >> 2, 6));
}

static void command(nh_part *p, screen *s, uint8_t c) {
    nh_time now = nh_now(p);
    if (now < s->listens) {
        nh_fault(p, "command 0x%02x comes %.1f ms too early: it wants to be left alone after a reset and after SLPOUT",
                 c, (double)(s->listens - now) / (double)NH_MS);
        s->command = 0;
        return;
    }
    s->command = c;
    s->args = 0;
    if (c == SWRESET) {
        reset(p, s, false);
    } else if (c == SLPIN && s->awake) {
        if (now < s->may_wake)
            nh_fault(p, "SLPIN comes less than 120 ms after SLPOUT");
        s->awake = false;
        s->listens = now + LISTENS;
        s->may_wake = now + MAY_WAKE;
    } else if (c == SLPOUT && !s->awake) {
        if (now < s->may_wake)
            nh_fault(p, "SLPOUT comes less than 120 ms after a reset or SLPIN");
        s->awake = true;
        s->listens = now + WAKES;
        s->may_wake = now + MAY_WAKE;
    } else if (c == INVOFF || c == INVON) {
        s->inverted = c == INVON;
    } else if (c == DISPOFF || c == DISPON) {
        s->on = c == DISPON;
    } else if (c == RAMWR) {
        memcpy(s->at, s->first, sizeof s->at);
        s->have = 0;
    }
    draws(p, s);
}

static void window(nh_part *p, screen *s, int axis) {
    uint16_t first = (uint16_t)(s->arg[0] << 8 | s->arg[1]), last = (uint16_t)(s->arg[2] << 8 | s->arg[3]);
    if (first > last)
        nh_fault(p, "%s ends at %d, before it begins at %d", axis ? "RASET" : "CASET", last, first);
    s->first[axis] = first;
    s->last[axis] = last;
}

static void data(nh_part *p, screen *s, uint8_t byte) {
    int n = s->args;
    if (s->command == RAMWR || s->command == RAMWRC) {
        picture(p, s, byte);
        return;
    }
    if (n >= 4)
        return;
    s->arg[s->args++] = byte;
    if (s->command == MADCTL && n == 0)
        s->madctl = byte;
    if (s->command == COLMOD && n == 0) {
        int format = byte & 7;
        if (format != 3 && format != 5 && format != 6)
            nh_fault(p, "COLMOD 0x%02x is no format of a pixel", byte);
        else
            s->colmod = byte;
    }
    if ((s->command == CASET || s->command == RASET) && n == 3)
        window(p, s, s->command == RASET);
}

/* RS counts at the last bit of a byte. */
static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    screen *s = state;
    if (!bits || s->fell != NH_NEVER)
        return SPI_SILENT;
    if (nh_level(p, PIN_RS))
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
    return spi_asked(p, state, &((screen *)state)->wire, port, in, bits);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    screen *s = state;
    if (pin == PIN_RESET && !high) {
        s->fell = nh_now(p);
    } else if (pin == PIN_RESET && s->fell != NH_NEVER) {
        if (nh_now(p) - s->fell >= NO_RESET)
            reset(p, s, true);
        else
            nh_note(p, "RESET was low for less than 5 us, which it takes for a disturbance");
        s->fell = NH_NEVER;
    }
    spi_edge(p, state, &s->wire, pin, high);
}

/* What its memory holds then is not said: "random". Here it is a pattern that nobody takes for a picture. */
static void power(nh_part *p, void *state, bool on) {
    screen *s = state;
    if (!on)
        return;
    uint32_t noise = 1;
    for (size_t i = 0; i < sizeof s->pixel; i++) {
        noise = noise * 1664525u + 1013904223u;
        ((uint8_t *)s->pixel)[i] = (uint8_t)(noise >> 24);
    }
    s->fell = nh_level(p, PIN_RESET) ? NH_NEVER : nh_now(p);
    reset(p, s, true);
}

static void frame(nh_part *p, const void *state, nh_frame *out) {
    const screen *s = state;
    /* The eye, and a screen, take a quarter of the light for half as bright. */
    double light = sqrt(fmin(fmax(nh_amps(p, ELEMENT_EYE) * 10 / LIGHT_AMPS, 0), 1));
    bool shows = s->awake && s->on && s->fell == NH_NEVER, swapped = ((s->madctl & BGR) != 0) != (BLUE_FIRST != 0);
    out->width = COLUMNS;
    out->height = ROWS;
    out->rgb = true;
    if (!shows || light < 1.0 / 255) {
        memset(out->pixels, 0, (size_t)COLUMNS * ROWS * 3);
        return;
    }
    for (int i = 0; i < COLUMNS * ROWS * 3; i++) {
        int c = i % 3, from = swapped ? i - c + 2 - c : i;
        uint8_t v = ((const uint8_t *)s->pixel)[from];
        out->pixels[i] = (uint8_t)lround(light * (s->inverted == (NEGATIVE != 0) ? v : 255 - v));
    }
}

/* Those of tft.c, whose dots just become larger. */
static const nh_font LETTERS = {FONT, .smooth = false};

const nh_model TFT = {
    .name = "tft",
    .state_size = sizeof(screen),
    .power = power,
    .edge = edge,
    .spi = spi,
    .frame = frame,
    .font = &LETTERS,
};
