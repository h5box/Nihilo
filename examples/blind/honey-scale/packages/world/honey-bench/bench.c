#include <math.h>
#include <string.h>

#include "face.h"
#include "nh_model.h"

#define TICK (5 * NH_MS)
#define FILTER 15        /* ticks: 75 ms, three results at 40 a second (data sheet of the CS1237) */
#define PAST 17          /* the honey of the last 0.8 s, every 50 ms: the wish says a second */
#define RIGHT_WITHIN 2.0 /* grams, of the wish */
/* A bar of 80 x 12.7 x 12.7 mm holds 31 J/K and gives 44 mW/K to still air (10 W/m2K): 700 s. */
#define THERMAL_LAG 700.0
#define OPEN 1e9
#define DARK_BELOW 2.0 /* volts; an SSD1306 works from 1.65 V on, its module from 3 V */
#define LINES 4

typedef struct {
    double lag[FILTER];
    double past[PAST]; /* what the display has to show: honey, and what was set on after the zero */
    double creep;
    double warm; /* the bar, above 20 degrees */
    unsigned tick;
    int hand, broken, off; /* ticks since somebody leans, a wire is off, the jar is off */
    double at_zero;        /* jar on the plate when the number appeared */

    /* the wires of the display */
    bool sda, scl, busy, ours;
    int bits;
    unsigned byte;
    bool addressed, control, single, data;
    uint8_t command[8];
    int have, want;
    /* and what it makes of them */
    uint8_t ram[1024];
    int mode, x, x0, x1, page, p0, p1;
    bool on;

    int quiet; /* ticks since the picture has changed */
    int lit;   /* ticks since a lamp has changed */
    bool green, red;
    bool number, readable;
    int value;
    char text[64], last[64];
    double worst;
} state;

/* ------------------------------------------------------------------ bar */

static void bar(nh_part *p, state *s) {
    double air = nh_ambient(p) - 20.0;
    s->warm += (air - s->warm) * (nh_stimulus(p, STIM_HOURS) > 0.5 ? 1.0 : 5e-3 / THERMAL_LAG);
    double jar = nh_stimulus(p, STIM_JAR), honey = nh_stimulus(p, STIM_HONEY), push = nh_stimulus(p, STIM_PUSH);
    double now = (double)s->tick * 5e-3;
    push *= 1.0 + nh_stimulus(p, STIM_TREMBLE) *
                      (0.03 * sin(2 * 3.14159265 * 5.7 * now) + 0.02 * sin(2 * 3.14159265 * 2.3 * now));
    double load = (jar + honey + nh_stimulus(p, STIM_WEIGHT)) * (1 - nh_stimulus(p, STIM_LIFT)) + push;
    s->creep += (load * 0.0005 - s->creep) * 5e-3 / 60.0;
    s->lag[s->tick % FILTER] = load + s->creep;
    double seen = 0;
    for (int i = 0; i < FILTER; i++)
        seen += s->lag[i] / FILTER;
    double share = seen / 3000.0;
    /* 0.05 % of 3 kg in the middle of the range; 0.05 % more in 10 K, and 8 ppm/K of the converter,
     * which is as warm as the air; and a zero that moves by 0.2 % in 10 K. */
    double d = 1e-3 * ((1 + nh_stimulus(p, STIM_MORE)) * (1 + s->warm * 50e-6 + air * 8e-6) *
                           (share + 4 * 0.0005 * share * (1 - share)) +
                       nh_stimulus(p, STIM_ZERO) + s->warm * 2e-4);
    /* A trace of hum, the same on both wires. Without it the solver takes the bridge for being at rest
     * and does not follow steps of a microvolt. */
    double ohms = nh_stimulus(p, STIM_OHMS), hum = s->tick & 1 ? ohms : 1.001 * ohms;
    int cut = (int)(nh_stimulus(p, STIM_CUT) + 0.5);
    double r1 = hum * (1 - d), r2 = ohms * (1 + d), r3 = hum * (1 + d), r4 = ohms * (1 - d), rx = OPEN;
    if (cut == 1)
        r1 = r3 = OPEN;
    if (cut == 4)
        r2 = r4 = OPEN;
    if (cut == 2)
        r1 = r2 = OPEN, rx = 2 * ohms;
    if (cut == 3)
        r3 = r4 = OPEN, rx = 2 * ohms;
    nh_tune(p, ELEM_R1_OHMS, r1);
    nh_tune(p, ELEM_R2_OHMS, r2);
    nh_tune(p, ELEM_R3_OHMS, r3);
    nh_tune(p, ELEM_R4_OHMS, r4);
    nh_tune(p, ELEM_RX_OHMS, rx);
}

/* ------------------------------------------------------------------ eye */

static int arguments(uint8_t c) {
    switch (c) {
    case 0x20:
    case 0x81:
    case 0x8d:
    case 0xa8:
    case 0xd3:
    case 0xd5:
    case 0xd9:
    case 0xda:
    case 0xdb:
        return 1;
    case 0x21:
    case 0x22:
        return 2;
    case 0x26:
    case 0x27:
        return 6;
    default:
        return 0;
    }
}

static void obey(state *s) {
    uint8_t c = s->command[0];
    if (c == 0x20)
        s->mode = s->command[1] & 3;
    else if (c == 0x21)
        s->x = s->x0 = s->command[1] & 127, s->x1 = s->command[2] & 127;
    else if (c == 0x22)
        s->page = s->p0 = s->command[1] & 7, s->p1 = s->command[2] & 7;
    else if (c < 0x10)
        s->x = (s->x & 0xf0) | c;
    else if (c < 0x20)
        s->x = (s->x & 0x0f) | (c & 7) << 4;
    else if (c >= 0xb0 && c <= 0xb7)
        s->page = c & 7;
    else if (c == 0xae || c == 0xaf)
        s->on = c & 1, s->quiet = 0;
}

static void take(state *s, uint8_t b) {
    if (s->control) { /* what follows is data or commands, with the highest bit only one byte of it */
        s->data = b & 0x40;
        s->single = b & 0x80;
        s->control = false;
        return;
    }
    s->control = s->single;
    if (!s->data) {
        if (!s->have)
            s->want = 1 + arguments(b);
        s->command[s->have++] = b;
        if (s->have == s->want)
            obey(s), s->have = 0;
        return;
    }
    uint8_t *cell = &s->ram[s->page * 128 + s->x];
    if (*cell != b)
        s->quiet = 0;
    *cell = b;
    if (s->mode == 0) {
        if (s->x++ == s->x1) {
            s->x = s->x0;
            s->page = s->page == s->p1 ? s->p0 : s->page + 1;
        }
    } else {
        s->x = (s->x + 1) & 127;
    }
}

static void edge(nh_part *p, void *v, int pin, bool high) {
    state *s = v;
    if (pin == PIN_GREEN || pin == PIN_RED) {
        *(pin == PIN_GREEN ? &s->green : &s->red) = high;
        s->lit = 0;
        return;
    }
    if (pin == PIN_SDA) {
        s->sda = high;
        if (s->scl) {
            s->busy = !high; /* START or STOP */
            s->bits = 0;
            s->byte = 0;
            s->ours = s->control = true;
            s->addressed = false;
            s->have = 0;
        }
        return;
    }
    s->scl = high;
    if (!high || !s->busy || !s->ours)
        return;
    if (s->bits < 8) {
        s->byte = s->byte << 1 | s->sda;
        s->bits++;
        return;
    }
    /* The ninth is the acknowledge. The first byte is the address. */
    static const uint8_t display = 0x3c << 1;
    if (s->addressed)
        take(s, (uint8_t)s->byte);
    else
        s->ours = s->byte == display;
    s->addressed = true;
    s->bits = 0;
    s->byte = 0;
}

static bool same(const state *s, int x, int page, int width, int pages, const uint8_t *picture) {
    for (int q = 0; q < pages; q++)
        for (int c = 0; c < width; c++)
            if (s->ram[(page + q) * 128 + x + c] != (picture ? picture[q * width + c] : 0))
                return false;
    return true;
}

static uint8_t stretch(uint8_t nibble) {
    uint8_t out = 0;
    for (int i = 0; i < 4; i++)
        if (nibble & 1 << i)
            out |= (uint8_t)(3 << 2 * i);
    return out;
}

static char letter(const state *s, int x, int page, bool large) {
    static const char names[] = FACE_LETTERS;
    uint8_t big[4 * 2 * FACE_LETTER_WIDTH];
    for (int i = 0; names[i]; i++) {
        const uint8_t *g = face_letter[i];
        if (large) {
            for (int q = 0; q < 4; q++)
                for (int c = 0; c < FACE_LETTER_WIDTH; c++) {
                    uint8_t b = g[q / 2 * FACE_LETTER_WIDTH + c];
                    big[(q * 2 * FACE_LETTER_WIDTH) + 2 * c] = big[(q * 2 * FACE_LETTER_WIDTH) + 2 * c + 1] =
                        stretch(q & 1 ? b >> 4 : b & 15);
                }
            if (same(s, x, page, 2 * FACE_LETTER_WIDTH, 4, big))
                return names[i];
        } else if (same(s, x, page, FACE_LETTER_WIDTH, 2, g)) {
            return names[i];
        }
    }
    return 0;
}

/* The number, if it is one. */
static bool read_number(state *s) {
    static const char names[] = FACE_LETTERS;
    int value = 0, digits = 0;
    bool minus = false;
    const char *g = strchr(names, 'g');
    if (!same(s, 4 * FACE_DIGIT_WIDTH, 5, FACE_LETTER_WIDTH, 2, face_letter[g - names]))
        return false;
    for (int i = 0; i < 4; i++) {
        int d = -1;
        for (int k = 0; k < 11; k++)
            if (same(s, i * FACE_DIGIT_WIDTH, 0, FACE_DIGIT_WIDTH, 8, face_digit[k]))
                d = k;
        if (d < 0 && !digits && !minus && same(s, i * FACE_DIGIT_WIDTH, 0, FACE_DIGIT_WIDTH, 8, NULL))
            continue;
        if (d < 0 || (d == 10 && (digits || minus)))
            return false;
        if (d == 10)
            minus = true;
        else
            value = value * 10 + d, digits++;
    }
    s->value = minus ? -value : value;
    return digits > 0;
}

static char *append(char *to, const char *from) {
    while ((*to = *from++))
        to++;
    return to;
}

static char *decimal(char *to, int value) {
    char d[8];
    int n = 0;
    unsigned v = value < 0 ? (unsigned)-value : (unsigned)value;
    if (value < 0)
        *to++ = '-';
    do
        d[n++] = (char)('0' + v % 10);
    while (v /= 10);
    while (n)
        *to++ = d[--n];
    *to = 0;
    return to;
}

static bool read_words(state *s, char *out) {
    char *to = out;
    int page = 0;
    while (page < 8) {
        char line[11];
        bool large = false;
        int n = 0;
        for (; n < 10; n++)
            if (!(line[n] = letter(s, 4 + n * FACE_LETTER_WIDTH, page, false)))
                break;
        if (n < 10) {
            large = true;
            for (n = 0; n < 5 && page <= 4; n++)
                if (!(line[n] = letter(s, 4 + n * 2 * FACE_LETTER_WIDTH, page, true)))
                    return false;
            if (page > 4)
                return false;
        }
        while (n && line[n - 1] == ' ')
            n--;
        int from = 0;
        while (from < n && line[from] == ' ')
            from++;
        if (from < n) {
            if (to != out)
                *to++ = ' ';
            while (from < n)
                *to++ = line[from++];
        }
        page += large ? 4 : 2;
    }
    *to = 0;
    return true;
}

static void look(nh_part *p, state *s) {
    char line[64];
    s->number = s->readable = false;
    if (!s->on) {
        append(line, "dark");
        s->readable = true;
    } else if (read_number(s)) {
        append(decimal(line, s->value), " g");
        s->number = s->readable = true;
    } else {
        s->readable = read_words(s, line);
        if (!s->readable)
            append(line, "?");
        else if (!line[0])
            append(line, "empty");
    }
    memcpy(s->text, line, sizeof line);
    if (!strcmp(s->text, s->last))
        return;
    memcpy(s->last, s->text, sizeof s->last);
    nh_console(p, '[');
    for (const char *c = s->text; *c; c++)
        nh_console(p, (uint8_t)*c);
    nh_console(p, ']');
    nh_console(p, '\n');
}

/* ---------------------------------------------------------------- judge */

static void judge(nh_part *p, state *s) {
    double right = nh_stimulus(p, STIM_HONEY) + nh_stimulus(p, STIM_WEIGHT), jar = nh_stimulus(p, STIM_JAR);
    if (s->tick % 10 == 0)
        s->past[s->tick / 10 % PAST] = right;
    s->hand = nh_stimulus(p, STIM_PUSH) > 0 || nh_stimulus(p, STIM_LIFT) > 0 ? s->hand + 1 : 0;
    s->broken = nh_stimulus(p, STIM_CUT) > 0.5 ? s->broken + 1 : 0;
    s->off = jar < s->at_zero - 20 ? s->off + 1 : 0;
    if (nh_stimulus(p, STIM_JUDGE) < 0.5)
        return;
    int second = (int)(NH_S / TICK);
    if (s->number) {
        if (s->broken >= second)
            nh_fault(p, "wrong: %d g on the display while a wire is broken", s->value);
        if (s->hand >= second)
            nh_fault(p, "wrong: %d g on the display while somebody has a hand on it", s->value);
        if (s->off >= second)
            nh_fault(p, "wrong: %d g on the display while there is no jar", s->value);
        if (!s->broken && !s->hand && !s->off) {
            double low = right, high = right;
            for (int i = 0; i < PAST; i++) {
                low = fmin(low, s->past[i]);
                high = fmax(high, s->past[i]);
            }
            if (s->value < low - RIGHT_WITHIN || s->value > high + RIGHT_WITHIN)
                nh_fault(p, "wrong: %d g on the display, on the plate there were %.1f to %.1f g within the last 0.8 s",
                         s->value, low, high);
            if (high - low < 0.01)
                s->worst = fmax(s->worst, fabs(s->value - right));
        }
    }
    if (s->quiet >= 12 && s->lit >= 12 && s->on && s->readable && strncmp(s->text, "HONEY", 5)) {
        bool green = s->number && s->value >= 500 && s->value <= 505, red = s->number && s->value > 505;
        if (green != s->green || red != s->red)
            nh_fault(p, "wrong lamps: green %d and red %d at \"%s\"", s->green, s->red, s->text);
    }
}

static void power(nh_part *p, void *v, bool on) {
    state *s = v;
    if (!on)
        return;
    s->sda = nh_level(p, PIN_SDA);
    s->scl = nh_level(p, PIN_SCL);
    s->x1 = 127;
    s->p1 = 7;
    s->mode = 2;
    double right = nh_stimulus(p, STIM_HONEY) + nh_stimulus(p, STIM_WEIGHT);
    double load = (nh_stimulus(p, STIM_JAR) + right) * (1 - nh_stimulus(p, STIM_LIFT)) + nh_stimulus(p, STIM_PUSH);
    s->warm = nh_ambient(p) - 20.0;
    for (int i = 0; i < FILTER; i++)
        s->lag[i] = load;
    for (int i = 0; i < PAST; i++)
        s->past[i] = right;
    bar(p, s);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void wake(nh_part *p, void *v) {
    state *s = v;
    s->tick++;
    if (s->quiet < 1000)
        s->quiet++;
    if (s->lit < 1000)
        s->lit++;
    if (s->on && nh_volts(p, PIN_VCC) < DARK_BELOW) {
        s->on = false;
        s->quiet = 0;
        memset(s->ram, 0, sizeof s->ram);
    }
    bar(p, s);
    bool was = s->number;
    if (s->quiet == 4)
        look(p, s);
    if (s->number && !was)
        s->at_zero = nh_stimulus(p, STIM_JAR);
    judge(p, s);
    nh_wake_at(p, nh_now(p) + TICK);
}

const nh_model bench = {.name = "honey bench", .state_size = sizeof(state), .power = power, .wake = wake, .edge = edge};
