/* Display module HS96L03W2C03: 128 x 64 white pixels and an SSD1315, or, with the
 * knob `ssd1306`, the older controller. After the datasheets of the module, of the
 * SSD1306 (revisions 1.1 and 1.5) and of the SSD1315 (revision 1.1 with its
 * appendix of commands). A glass with fewer rows includes this file after saying what
 * is different there, as display/oled-091 does.
 *
 * The controller shows its memory frame by frame. What moves by itself moves in
 * whole frames, and the current follows a new picture with the next frame. */
#include "font8x8.h"
#include "nh_model.h"

#include <math.h>

enum { COLUMNS = 128, ROWS = 64, PAGES = 8 };

/* Rows of the glass; the memory has ROWS of them. */
#ifndef GLASS_ROWS
#define GLASS_ROWS ROWS
#endif

/* Resistor and capacitor of the module hold the controller in reset. */
#define RESET_TIME (7600 * NH_US)
/* From "display on" to the picture. */
#define SWITCH_ON_TIME (100 * NH_MS)

#define OFF_AMPS 3e-6
/* On and black; and what all pixels add at a contrast of 207. In between it goes
 * with the contrast, and by assumption with the number of lit pixels. */
#define BLACK_AMPS 0.18e-3
#ifndef WHITE_AMPS
#define WHITE_AMPS 25.6e-3
#define WHITE_CONTRAST 207
#endif

/* The datasheets show how a picture fades, but not in how many steps. */
#define FADE_STEPS 16

typedef enum { HORIZONTAL, VERTICAL, BY_PAGE } mode;
typedef enum { CONTROL, COMMANDS, ONE_COMMAND, DATA, ONE_DATA } expected;

/* One step of scrolling. Columns count as for writing, so to the right is towards
 * higher ones (SSD1315, figure 1-11). */
typedef struct motion {
    int8_t columns;
    uint8_t rows;
    uint8_t first_page, last_page, first_column, last_column;
    uint16_t frames; /* from step to step, 0: never set up */
} motion;

/* Commands whose parameters can be invalid. */
enum { CHECKED = 7 };
static const struct {
    uint8_t code;
    const char *rule;
} RULES[CHECKED] = {
    {0x20, "there is no addressing mode 3"},        {0x21, "the window ends before it begins"},
    {0x22, "the window ends before it begins"},     {0xa3, "the display does not have that many rows"},
    {0xa8, "a display has 16 rows at least"},       {0xd9, "neither phase may last 0 clocks"},
    {0xda, "only 0x02, 0x12, 0x22 and 0x32 exist"},
};

typedef struct controller {
    bool is_1306;
    uint64_t memory[COLUMNS]; /* one word per segment, one bit per row */

    expected next;                     /* byte of the transfer */
    uint8_t code, needs, has, args[7]; /* command that waits for parameters, also beyond a stop */

    mode mode;                         /* 20 */
    uint8_t column, page;              /* 00..1f, b0..b7, and every byte of data */
    uint8_t place;                     /* which of them are known, see below */
    uint8_t first_column, last_column; /* 21 */
    uint8_t first_page, last_page;     /* 22 */
    uint8_t fade;                      /* 23 */
    motion scroll;                     /* 26, 27, 29, 2a */
    bool scrolling;                    /* 2e, 2f */
    uint8_t start_line;                /* 40..7f */
    uint8_t contrast;                  /* 81 */
    uint8_t pump;                      /* 8d */
    bool mirrored;                     /* a0, a1 */
    uint8_t fixed_rows, scrolled_rows; /* a3 */
    bool all_lit, inverted;            /* a4..a7 */
    uint8_t rows;                      /* a8 */
    bool on;                           /* ae, af */
    bool from_below;                   /* c0, c8 */
    uint8_t offset, clock, precharge;  /* d3, d5, d9 */
    bool zoomed;                       /* d6 */
    uint8_t com_pins;                  /* da */

    uint8_t invalid;           /* a bit for each of RULES */
    uint8_t wrong[CHECKED][2]; /* and what was sent */
    nh_time invalid_since;

    bool pump_runs;
    nh_time ready_at, lit_at, moved_at;
    bool frame_due; /* a wake-up is under way */
    uint16_t frames_to_scroll, frames_to_fade;
    uint8_t dimmed; /* steps taken towards black */
    bool brightens;
    uint16_t said;
} controller;

enum { LOW_COLUMN = 1, HIGH_COLUMN = 2, PAGE = 4, WHOLE_PLACE = 7 };

/* Notes that are worth reading once. */
enum {
    TOO_EARLY = 1,
    WAS_READ = 2,
    NO_PLACE = 4,
    OTHER_MODE = 8,
    NO_PUMP = 16,
    PUMP_LATE = 32,
    LOW_SUPPLY = 64,
    ODD_VALUE = 128,
    TOO_SOON = 256
};

static bool first(controller *s, uint16_t what) {
    bool is = !(s->said & what);
    s->said |= what;
    return is;
}

/* --------------------------------------------------------------- the picture */

static int segment(const controller *s, int column) {
    return s->mirrored ? COLUMNS - 1 - column : column;
}

/* The COM output at which row y of the glass hangs. Odd rows of a glass with 64 are
 * wired to one half of the COM pins and even ones to the other; one with 32 has the
 * first half alone. So a wrong `da` tears the picture apart. */
static int com_of(const controller *s, int y) {
    bool alternate = s->com_pins & 0x10;
    int swapped = s->com_pins >> 5 & 1;
    if (GLASS_ROWS <= ROWS / 2) {
        int pin = GLASS_ROWS - 1 - y;
        return alternate ? 2 * pin + swapped : pin + ROWS / 2 * swapped;
    }
    int side = (y & 1) ^ swapped;
    return ROWS - 1 - (alternate ? (y & ~1) + side : y / 2 + ROWS / 2 * side);
}

/* The row of the memory that row y of the glass shows, -1 if nothing drives it. */
static int row_shown(const controller *s, int y) {
    int com = com_of(s, y);
    int row = ((s->from_below ? s->rows - 1 - com : com) + s->offset) & (ROWS - 1);
    if (row >= s->rows)
        return -1;
    return ((s->zoomed ? row / 2 : row) + s->start_line) & (ROWS - 1);
}

/* A bit for each row of the memory. Segment 127 is at the left edge. */
static uint64_t lit_rows(const controller *s, int x) {
    uint64_t rows = s->memory[COLUMNS - 1 - x];
    return s->all_lit ? UINT64_MAX : s->inverted ? ~rows : rows;
}

/* 0 to 1. */
static double brightness(nh_part *p, const controller *s) {
    if (!s->on || !s->pump_runs || nh_now(p) < s->lit_at)
        return 0;
    return s->contrast / 255.0 * (FADE_STEPS - s->dimmed) / FADE_STEPS;
}

static void frame(nh_part *p, const void *state, nh_frame *out) {
    const controller *s = state;
    /* The eye, and a screen, take a quarter of the light for half as bright. */
    uint8_t grey = (uint8_t)(255 * sqrt(brightness(p, s)) + 0.5);
    uint8_t lit[PAGES][COLUMNS]; /* a bit for each row of the page */
    for (int x = 0; x < COLUMNS; x++)
        for (int page = 0; page < PAGES; page++)
            lit[page][x] = (uint8_t)(lit_rows(s, x) >> 8 * page);
    out->width = COLUMNS;
    out->height = GLASS_ROWS;
    out->rgb = false;
    uint8_t *pixels = out->pixels;
    for (int y = 0; y < GLASS_ROWS; y++, pixels += COLUMNS) {
        int row = row_shown(s, y), bit = row < 0 ? 0 : 1 << row % 8;
        const uint8_t *page = lit[row < 0 ? 0 : row / 8];
        for (int x = 0; x < COLUMNS; x++)
            pixels[x] = page[x] & bit ? grey : 0;
    }
}

static int count_lit(const controller *s) {
    int n = 0;
    for (int y = 0; y < GLASS_ROWS; y++) {
        int row = row_shown(s, y);
        for (int x = 0; row >= 0 && x < COLUMNS; x++)
            n += lit_rows(s, x) >> row & 1;
    }
    return n;
}

static void set_load(nh_part *p, const controller *s) {
    double light = brightness(p, s) * 255 / WHITE_CONTRAST;
    if (light > 0)
        light *= (double)count_lit(s) / (COLUMNS * GLASS_ROWS);
    nh_load(p, PIN_VCC, s->on ? BLACK_AMPS + WHITE_AMPS * light : OFF_AMPS);
}

/* The datasheets give the charge pump this much at least. */
static void check_supply(nh_part *p, controller *s) {
    double least = s->pump == 0x95 ? 3.8 : s->pump == 0x94 ? 3.6 : s->is_1306 ? 3.3 : 3.0;
    double volts = nh_volts(p, PIN_VCC);
    if (s->pump_runs && volts < least && first(s, LOW_SUPPLY))
        nh_note(p, "the charge pump set to 0x%02x needs %.1f V, it has %.2f V", s->pump, least, volts);
}

/* --------------------------------------------------------------- frame by frame */

/* Only the middle of the 16 frequencies of the oscillator is published; the
 * others are assumed to be a sixteenth of it apart. */
static nh_time frame_time(const controller *s) {
    double hertz = (s->is_1306 ? 370e3 : 688e3) * (0.5 + (s->clock >> 4) / 16.0);
    int row = (s->precharge & 15) + (s->precharge >> 4) + (s->is_1306 ? 50 : 99);
    return (nh_time)(row * s->rows * ((s->clock & 15) + 1) / hertz * (double)NH_S);
}

/* Something has changed, or will. */
static void expect_frame(nh_part *p, controller *s) {
    if (s->frame_due || !s->on)
        return;
    s->frame_due = true;
    nh_wake_at(p, nh_now(p) + frame_time(s));
}

static void copy_rows(uint64_t *to, uint64_t from, uint64_t rows) {
    *to = (*to & ~rows) | (from & rows);
}

/* What leaves the window at one side comes back at the other. */
static void move_columns(controller *s, const motion *m) {
    uint64_t rows = UINT64_MAX >> (8 * (PAGES - 1 - m->last_page)) & UINT64_MAX << (8 * m->first_page);
    int out = m->columns > 0 ? m->last_column : m->first_column;
    int in = m->columns > 0 ? m->first_column : m->last_column;
    uint64_t leaves = s->memory[segment(s, out)];
    for (int c = out; c != in; c -= m->columns)
        copy_rows(&s->memory[segment(s, c)], s->memory[segment(s, c - m->columns)], rows);
    copy_rows(&s->memory[segment(s, in)], leaves, rows);
}

/* The last row of the area shifts to its first. */
static void move_rows(controller *s, int by) {
    int top = s->fixed_rows, n = s->scrolled_rows;
    uint64_t area = UINT64_MAX >> (ROWS - n) << top;
    for (int i = 0; i < COLUMNS; i++) {
        uint64_t rows = (s->memory[i] & area) >> top;
        copy_rows(&s->memory[i], (rows << by | rows >> (n - by)) << top, area);
    }
}

static void move(controller *s, const motion *m) {
    if (m->columns)
        move_columns(s, m);
    if (m->rows)
        move_rows(s, m->rows);
}

static bool fades(const controller *s) {
    return s->fade & 0x20;
}
static uint16_t fade_frames(const controller *s) {
    return (uint16_t)(8 * ((s->fade & 15) + 1));
}

/* Fading out ends in black, blinking goes on for ever. */
static void fade(controller *s) {
    bool blinks = s->fade & 0x10;
    if (s->dimmed == FADE_STEPS)
        s->brightens = blinks;
    if (s->dimmed == 0)
        s->brightens = false;
    if (s->brightens)
        s->dimmed--;
    else if (s->dimmed < FADE_STEPS)
        s->dimmed++;
}

/* An invalid value does harm when a frame is shown with it. Until then a valid one
 * may follow: the processor was reset in the middle of a command, and the program
 * starts with bytes that complete it, whatever it was. */
static bool accept(nh_part *p, controller *s, bool valid) {
    int i = 0;
    while (RULES[i].code != s->code)
        i++;
    s->invalid &= (uint8_t) ~(1 << i);
    if (!valid) {
        s->invalid |= (uint8_t)(1 << i);
        s->wrong[i][0] = s->args[0];
        s->wrong[i][1] = s->args[1];
        s->invalid_since = nh_now(p);
    }
    return valid;
}

static void judge(nh_part *p, controller *s) {
    if (nh_now(p) < s->invalid_since + frame_time(s))
        return;
    for (int i = 0; i < CHECKED; i++)
        if (s->invalid >> i & 1)
            nh_fault(p, "command 0x%02x with 0x%02x, 0x%02x: %s", RULES[i].code, s->wrong[i][0], s->wrong[i][1],
                     RULES[i].rule);
    s->invalid = 0;
}

static void wake(nh_part *p, void *state) {
    controller *s = state;
    s->frame_due = false;
    if (!s->on)
        return;
    if (s->scrolling && --s->frames_to_scroll == 0) {
        s->frames_to_scroll = s->scroll.frames;
        move(s, &s->scroll);
    }
    if (fades(s) && --s->frames_to_fade == 0) {
        s->frames_to_fade = fade_frames(s);
        fade(s);
    }
    judge(p, s);
    check_supply(p, s);
    set_load(p, s);
    if (s->scrolling || fades(s) || s->invalid || nh_now(p) < s->lit_at)
        expect_frame(p, s);
}

/* -------------------------------------------------------------------- memory */

static void advance_column(controller *s) {
    s->column = s->column == s->last_column ? s->first_column : (s->column + 1) % COLUMNS;
}
static void advance_page(controller *s) {
    s->page = s->page == s->last_page ? s->first_page : (s->page + 1) % PAGES;
}

static void advance(controller *s) {
    if (s->mode == HORIZONTAL) {
        if (s->column == s->last_column)
            advance_page(s);
        advance_column(s);
    } else if (s->mode == VERTICAL) {
        if (s->page == s->last_page)
            advance_column(s);
        advance_page(s);
    } else {
        s->column = (s->column + 1) % COLUMNS;
        if (s->column == 0) /* "reset to the start address", but to which? */
            s->place &= PAGE;
    }
}

/* 0x2c and 0x2d take 2 frames, says the program in the datasheet. */
static void check_moved(nh_part *p, controller *s) {
    if (s->moved_at && nh_now(p) < s->moved_at + 2 * frame_time(s) && first(s, TOO_SOON))
        nh_note(p, "less than 2 frames after the display was told to move its memory by a column");
}

static void store(nh_part *p, controller *s, uint8_t byte) {
    if (s->scrolling)
        nh_fault(p, "display memory written while the picture scrolls: prohibited between 0x2f and 0x2e");
    if (s->place != WHOLE_PLACE && first(s, NO_PLACE))
        nh_note(p, "data without setting column and page first: after power-up, command 0x20 or the last column "
                   "no datasheet says where they go");
    check_moved(p, s);
    int shift = 8 * s->page;
    copy_rows(&s->memory[segment(s, s->column)], (uint64_t)byte << shift, (uint64_t)0xff << shift);
    advance(s);
}

/* ------------------------------------------------------------------ commands */

/* How many parameters follow, -1 if the command is prohibited. */
static int parameters(const controller *s, uint8_t code) {
    switch (code) {
    case 0x26:
    case 0x27:
        return 6;
    case 0x29:
    case 0x2a:
        return s->is_1306 ? 5 : 7;
    case 0x2c:
    case 0x2d:
        return s->is_1306 ? -1 : 6;
    case 0x21:
    case 0x22:
    case 0xa3:
        return 2;
    case 0xad:
        return s->is_1306 ? -1 : 1;
    case 0x20:
    case 0x23:
    case 0x81:
    case 0x8d:
    case 0xa8:
    case 0xd3:
    case 0xd5:
    case 0xd6:
    case 0xd9:
    case 0xda:
    case 0xdb:
        return 1;
    case 0x2e:
    case 0x2f:
    case 0xa0:
    case 0xa1:
    case 0xae:
    case 0xaf:
    case 0xc0:
    case 0xc8:
    case 0xe3:
        return 0;
    }
    bool known = code <= (s->is_1306 ? 0x1f : 0x17) || (code >= 0x40 && code <= 0x7f) ||
                 (code >= 0xa4 && code <= 0xa7) || (code >= 0xb0 && code <= 0xb7);
    return known ? 0 : -1;
}

static void odd_value(nh_part *p, controller *s, const char *why) {
    if (first(s, ODD_VALUE))
        nh_note(p, "command 0x%02x 0x%02x: %s", s->code, s->args[0], why);
}

static void set_mode(nh_part *p, controller *s) {
    mode wanted = s->args[0] & 3;
    if (!accept(p, s, wanted <= BY_PAGE))
        return;
    if (wanted != s->mode)
        s->place = 0;
    s->mode = wanted;
}

/* 0x21 and 0x22 are for the modes that have a window, and so is what they do. */
static void set_window(nh_part *p, controller *s) {
    bool columns = s->code == 0x21;
    uint8_t from = s->args[0] & (columns ? COLUMNS - 1 : PAGES - 1);
    uint8_t to = s->args[1] & (columns ? COLUMNS - 1 : PAGES - 1);
    if (s->mode == BY_PAGE) {
        if (first(s, OTHER_MODE))
            nh_note(p, "command 0x%02x does nothing in page addressing mode, send 0x20 0x00 first", s->code);
        return;
    }
    accept(p, s, from <= to);
    if (columns)
        s->first_column = s->column = from, s->last_column = to;
    else
        s->first_page = s->page = from, s->last_page = to;
    s->place |= columns ? LOW_COLUMN | HIGH_COLUMN : PAGE;
}

/* 0x00..0x1f and 0xb0..0xb7. They are described for page addressing mode only,
 * but the widespread driver u8g2 uses them in another. */
static void set_place(nh_part *p, controller *s) {
    if (s->mode != BY_PAGE && first(s, OTHER_MODE))
        nh_note(p, "command 0x%02x is only described for page addressing mode, 0x20 0x02", s->code);
    if (s->code >= 0xb0) {
        s->page = s->code & 7;
        s->place |= PAGE;
    } else if (s->code >= 0x10) {
        s->column = (uint8_t)((s->code & 7) << 4 | (s->column & 15));
        s->place |= HIGH_COLUMN;
    } else {
        s->column = (s->column & 0x70) | s->code;
        s->place |= LOW_COLUMN;
    }
}

/* 0x26, 0x27, 0x29, 0x2a and 0x2c, 0x2d have the same five parameters in front,
 * but for one: the first two have no rows. */
static motion read_motion(const controller *s) {
    static const uint16_t frames[2][8] = {{6, 32, 64, 128, 3, 4, 5, 2}, {5, 64, 128, 256, 3, 4, 25, 2}};
    bool diagonal = s->code == 0x29 || s->code == 0x2a;
    bool left = s->code == 0x27 || s->code == 0x2a || s->code == 0x2d;
    const uint8_t *a = s->args, *columns = a + (diagonal ? 5 : 4);
    motion m = {.columns = left ? -1 : 1,
                .first_page = a[1] & 7,
                .last_page = a[3] & 7,
                .frames = frames[s->is_1306][a[2] & 7],
                .last_column = COLUMNS - 1};
    if (diagonal)
        m.rows = a[4] & 63;
    if (!s->is_1306) {
        m.first_column = columns[0] & 127;
        m.last_column = columns[1] & 127;
        if (diagonal && !(a[0] & 1))
            m.columns = 0;
    }
    return m;
}

static bool is_window(const motion *m) {
    return m->first_page <= m->last_page && m->first_column <= m->last_column;
}

static void set_scroll(nh_part *p, controller *s) {
    if (s->scrolling)
        nh_fault(p, "command 0x%02x while the picture scrolls: prohibited between 0x2f and 0x2e", s->code);
    else
        s->scroll = read_motion(s);
}

/* 0x2c and 0x2d move the picture themselves, by one column. Only for them does the
 * datasheet want the last column to be larger than the first. */
static void move_once(nh_part *p, controller *s) {
    motion m = read_motion(s);
    check_moved(p, s);
    if (is_window(&m) && m.first_column < m.last_column) {
        move(s, &m);
        s->moved_at = nh_now(p);
    } else {
        odd_value(p, s, "its window needs at least 2 columns and a page");
    }
}

static void set_scroll_area(nh_part *p, controller *s) {
    int fixed = s->args[0] & 63, scrolled = s->args[1] & 127;
    if (s->scrolling) {
        nh_fault(p, "command 0xa3 while the picture scrolls: prohibited between 0x2f and 0x2e");
    } else if (accept(p, s, fixed + scrolled <= s->rows)) {
        s->fixed_rows = (uint8_t)fixed;
        s->scrolled_rows = (uint8_t)scrolled;
    }
}

static void start_scrolling(nh_part *p, controller *s) {
    const motion *m = &s->scroll;
    if (!m->frames) {
        nh_fault(p, "scrolling started with 0x2f, but never set up");
    } else if (!is_window(m)) {
        nh_fault(p, "scrolling started in the pages %d to %d, columns %d to %d", m->first_page, m->last_page,
                 m->first_column, m->last_column);
    } else if (m->rows && (m->rows >= s->scrolled_rows || s->start_line >= s->scrolled_rows)) {
        nh_fault(p, "scrolling by %d rows from line %d on: both must be less than the %d rows of the area", m->rows,
                 s->start_line, s->scrolled_rows);
    } else {
        s->scrolling = true;
        s->frames_to_scroll = m->frames;
    }
}

static void set_fade(nh_part *p, controller *s) {
    s->fade = s->args[0] & 0x3f;
    if ((s->fade & 0x30) == 0x10)
        odd_value(p, s, "neither off, 0x2., nor 0x3.");
    s->frames_to_fade = fade_frames(s);
    if (!fades(s))
        s->dimmed = 0;
}

/* The pump runs while the display is on, and starts with it. */
static void set_pump(nh_part *p, controller *s) {
    uint8_t v = s->args[0];
    bool known = v == 0x10 || v == 0x14 || (!s->is_1306 && (v == 0x94 || v == 0x95));
    if (!known)
        odd_value(p, s, "no setting of the charge pump");
    s->pump = v;
    if (!(v & 4))
        s->pump_runs = false;
    else if (s->on && !s->pump_runs && first(s, PUMP_LATE))
        nh_note(p, "charge pump enabled while the display is on: it starts with the next 0xaf");
}

static void switch_on(nh_part *p, controller *s) {
    if (!(s->pump & 4) && first(s, NO_PUMP))
        nh_note(p, "display on without its charge pump: it stays dark, send 0x8d 0x14 before 0xaf");
    if (!s->on || (s->pump & 4 && !s->pump_runs))
        s->lit_at = nh_now(p) + SWITCH_ON_TIME;
    s->on = true;
    s->pump_runs = s->pump & 4;
    set_load(p, s);
}

static void switch_off(nh_part *p, controller *s) {
    s->on = false;
    set_load(p, s);
}

static void set_rows(nh_part *p, controller *s) {
    uint8_t rows = (s->args[0] & 63) + 1;
    if (accept(p, s, rows >= 16))
        s->rows = rows;
}

static void set_com_pins(nh_part *p, controller *s) {
    if (accept(p, s, (s->args[0] & 0xcf) == 0x02))
        s->com_pins = s->args[0];
}

static void set_precharge(nh_part *p, controller *s) {
    if (accept(p, s, s->args[0] & 15 && s->args[0] >> 4))
        s->precharge = s->args[0];
}

static void set_zoom(nh_part *p, controller *s) {
    s->zoomed = s->args[0] & 1;
    if (s->zoomed && !(s->com_pins & 0x10))
        odd_value(p, s, "zoom needs the alternative COM pins, 0xda 0x12");
}

/* What the display shows, but not how its memory is written. */
static void set_display(nh_part *p, controller *s) {
    uint8_t v = s->args[0];
    switch (s->code) {
    case 0x23:
        set_fade(p, s);
        break;
    case 0x81:
        s->contrast = v;
        if (v == 0 && !s->is_1306)
            odd_value(p, s, "the contrast of an SSD1315 starts at 1");
        break;
    case 0x8d:
        set_pump(p, s);
        break;
    case 0xa8:
        set_rows(p, s);
        break;
    case 0xad:
        if (v)
            odd_value(p, s, "this module has a resistor for its reference current");
        break;
    case 0xd3:
        s->offset = v & 63;
        break;
    case 0xd5:
        s->clock = v;
        break;
    case 0xd6:
        set_zoom(p, s);
        break;
    case 0xd9:
        set_precharge(p, s);
        break;
    case 0xda:
        set_com_pins(p, s);
        break;
    case 0xdb: /* only changes how black the black is */
        if (v & 0x8f || v > 0x30 || (v == 0x10 && s->is_1306))
            odd_value(p, s, "a level that the datasheet does not have");
        break;
    }
}

static void carry_out(nh_part *p, controller *s) {
    uint8_t code = s->code;
    if (code <= 0x1f || (code >= 0xb0 && code <= 0xb7))
        set_place(p, s);
    else if (code >= 0x40 && code <= 0x7f)
        s->start_line = code & 63;
    else if (code == 0x20)
        set_mode(p, s);
    else if (code == 0x21 || code == 0x22)
        set_window(p, s);
    else if (code == 0x26 || code == 0x27 || code == 0x29 || code == 0x2a)
        set_scroll(p, s);
    else if (code == 0x2c || code == 0x2d)
        move_once(p, s);
    else if (code == 0x2e)
        s->scrolling = false;
    else if (code == 0x2f)
        start_scrolling(p, s);
    else if (code == 0xa0 || code == 0xa1)
        s->mirrored = code & 1;
    else if (code == 0xa3)
        set_scroll_area(p, s);
    else if (code == 0xa4 || code == 0xa5)
        s->all_lit = code & 1;
    else if (code == 0xa6 || code == 0xa7)
        s->inverted = code & 1;
    else if (code == 0xae)
        switch_off(p, s);
    else if (code == 0xaf)
        switch_on(p, s);
    else if (code == 0xc0 || code == 0xc8)
        s->from_below = code & 8;
    else
        set_display(p, s);
}

static void take_command(nh_part *p, controller *s, uint8_t byte) {
    if (s->has < s->needs) {
        s->args[s->has++] = byte;
    } else {
        int needs = parameters(s, byte);
        if (needs < 0) {
            nh_fault(p, "0x%02x is not a command of the %s", byte, s->is_1306 ? "SSD1306" : "SSD1315");
            return;
        }
        s->code = byte;
        s->needs = (uint8_t)needs;
        s->has = 0;
    }
    if (s->has == s->needs)
        carry_out(p, s);
}

/* ----------------------------------------------------------------- callbacks */

/* What the memory holds when the supply comes is not published: anything. */
static void fill_memory(controller *s) {
    uint64_t x = 0x9e3779b97f4a7c15;
    for (int i = 0; i < COLUMNS; i++) {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s->memory[i] = x;
    }
}

static void power(nh_part *p, void *state, bool on) {
    controller *s = state;
    if (!on)
        return;
#ifdef STIM_SSD1306
    s->is_1306 = nh_stimulus(p, STIM_SSD1306) >= 0.5;
#else
    s->is_1306 = true;
#endif
    fill_memory(s);
    s->mode = BY_PAGE;
    s->place = LOW_COLUMN | HIGH_COLUMN; /* 0; of the page nothing is said */
    s->last_column = COLUMNS - 1;
    s->last_page = PAGES - 1;
    s->contrast = 0x7f;
    s->pump = 0x10;
    s->scrolled_rows = s->rows = ROWS;
    s->clock = 0x80;
    s->precharge = 0x22;
    s->com_pins = 0x12;
    s->ready_at = nh_now(p) + RESET_TIME;
    set_load(p, s);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    controller *s = state;
    (void)port;
    if (nh_now(p) < s->ready_at) {
        if (first(s, TOO_EARLY))
            nh_note(p, "addressed during its reset, which ends %.1f ms after the supply has come",
                    (double)RESET_TIME / NH_MS);
        return false;
    }
    if (read && first(s, WAS_READ))
        nh_note(p, "read over I2C: neither memory nor status can be read this way");
    s->next = CONTROL;
    return true;
}

static void take_control(nh_part *p, controller *s, uint8_t byte) {
    bool one = byte & 0x80, data = byte & 0x40;
    if (byte & 0x3f)
        nh_fault(p, "0x%02x as control byte: only 0x00, 0x40, 0x80 and 0xc0 exist", byte);
    s->next = data ? (one ? ONE_DATA : DATA) : (one ? ONE_COMMAND : COMMANDS);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    controller *s = state;
    expected is = s->next;
    (void)port;
    if (is == ONE_COMMAND || is == ONE_DATA)
        s->next = CONTROL;
    if (is == CONTROL)
        take_control(p, s, byte);
    else if (is == COMMANDS || is == ONE_COMMAND)
        take_command(p, s, byte);
    else
        store(p, s, byte);
    expect_frame(p, s);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)p, (void)state, (void)port;
    return 0xff;
}

/* That of oled.c. */
static const nh_font LETTERS = {FONT, .smooth = true};

const nh_model ssd1306 = {
    .name = "ssd1306",
    .state_size = sizeof(controller),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .frame = frame,
    .font = &LETTERS,
};
