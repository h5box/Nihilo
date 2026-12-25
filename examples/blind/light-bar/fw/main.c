/* The program of the light bar. Lines of text come in over USB, every one gets one line of answer:
 *
 *     red            all lights red                          ok red 100
 *     green 30       all lights green, 30 % as bright        ok green 30
 *     #ff8000 50     any colour, as on a web page            ok #ff8000 50
 *     3 blue         only light 3; light 1 is at the cable   ok 3 blue 100
 *     1-6 red 40     lights 1 to 6                           ok 1-6 red 40
 *     off            all dark; "3 off" and "1-6 off" too     ok off
 *     version        nothing but the answer                  ok lightbar 0.1.0
 *     purpel         nothing but the answer                  error unknown colour
 *
 * The lights go dark by themselves when no line came for 30 s, and when the laptop sleeps or is gone. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "ws2812b.h"

#define LAMPS 12
#define SILENCE_MS 30000 /* the wish: dark when the program says nothing for that long */
#define GONE_MS 100      /* a laptop that is awake sends a frame every millisecond */
#define RAIL_MS 10       /* TPS2553: on after at most 3 ms, then 132 uF * 4.2 V / 104 mA = 5.4 ms to fill */
#define REFRESH_MS 250   /* a lamp that a spark has upset is right again after that */
#define WATCHDOG_MS 2000
#define REPLUG_MS 3000 /* both: see plug_again() */
#define FRESH_MS 30000
#define LINE_MAX 32
#define BYTES_AT_ONCE 64 /* then the clock is looked at again */

/* Red, green and blue of one lamp together, of 765. All twelve lamps then take 12 * 100 / 255 * 12 mA = 56 mA on
 * average, which is less than the 104 mA at which the switch before them may begin to hold back. */
#define LEVEL_MAX 100

typedef struct {
    uint8_t red, green, blue;
} rgb;

/* The same number makes green look brighter than red and blue. From the brightness of the three at 12 mA in the
 * datasheet of the lamp (300, 800 and 190 mcd) and usual colours of such lamps; nobody has looked at it yet. */
static const rgb WHITE_BALANCE = {255, 200, 120};

static const struct {
    const char *name;
    rgb color;
} NAMES[] = {
    {"red", {255, 0, 0}},      {"orange", {255, 128, 0}}, {"yellow", {255, 230, 0}},
    {"green", {0, 255, 0}},    {"cyan", {0, 255, 255}},   {"blue", {0, 0, 255}},
    {"purple", {160, 0, 255}}, {"pink", {255, 80, 160}},  {"white", {255, 255, 255}},
};

static ws2812b_color colors[LAMPS]; /* the first is next to the cable */
static bool powered, dirty;
static uint32_t powered_at, shown_at;

/* --- lights --------------------------------------------------------------------------------------------------- */

static bool any_light(void) {
    for (int i = 0; i < LAMPS; i++)
        if (colors[i].red || colors[i].green || colors[i].blue)
            return true;
    return false;
}

static void all_dark(void) {
    for (int i = 0; i < LAMPS; i++)
        colors[i] = (ws2812b_color){0, 0, 0};
    dirty = true;
}

/* Without a light the lamps have no supply at all, so nothing that they catch up can light them. */
static void show(uint32_t now) {
    if (!any_light()) {
        if (powered) {
            if (now - powered_at >= RAIL_MS)
                ws2812b_show(BOARD_STRIP, colors, LAMPS, 255);
            hal_pin_write(BOARD_LAMPS_ON, false);
            powered = false;
        }
        dirty = false;
        return;
    }
    if (!powered) {
        hal_pin_write(BOARD_LAMPS_ON, true);
        powered = dirty = true;
        powered_at = now;
    }
    if (now - powered_at < RAIL_MS || (!dirty && now - shown_at < REFRESH_MS))
        return;
    dirty = ws2812b_show(BOARD_STRIP, colors, LAMPS, 255) != HAL_OK; /* then once more in the next round */
    shown_at = now;
}

static uint32_t max3(uint32_t a, uint32_t b, uint32_t c) {
    uint32_t m = a > b ? a : b;
    return m > c ? m : c;
}

/* The square stands for the 2.2 of screens, so that colours look as on a web page. Percent count light. */
static ws2812b_color mix(rgb c, uint32_t percent) {
    uint32_t r = (uint32_t)c.red * c.red / 255, g = (uint32_t)c.green * c.green / 255;
    uint32_t b = (uint32_t)c.blue * c.blue / 255;
    uint32_t strength = max3(r, g, b);
    r = r * WHITE_BALANCE.red / 255;
    g = g * WHITE_BALANCE.green / 255;
    b = b * WHITE_BALANCE.blue / 255;
    uint32_t most = max3(r, g, b), sum = r + g + b;
    if (sum == 0 || percent == 0)
        return (ws2812b_color){0, 0, 0};
    uint32_t times = LEVEL_MAX * strength * percent, by = sum * 255 * 100; /* at most 2.6e6 and 1.5e7 */
    uint32_t out[3] = {(r * times + by / 2) / by, (g * times + by / 2) / by, (b * times + by / 2) / by};
    if (most * times + by / 2 < by) { /* so dim that all three round to nothing: the strongest stays */
        out[0] = r == most;
        out[1] = r != most && g == most;
        out[2] = r != most && g != most;
    }
    return (ws2812b_color){(uint8_t)out[0], (uint8_t)out[1], (uint8_t)out[2]};
}

/* --- text ------------------------------------------------------------------------------------------------------ */

static char reply[64];
static size_t reply_len;
static bool torn; /* the end of the last answer was not fetched */

static void say(const char *text) {
    while (*text && reply_len < sizeof reply - 2)
        reply[reply_len++] = *text++;
}

static void say_number(uint32_t n) {
    char digits[11];
    int i = 10;
    digits[i] = 0;
    do
        digits[--i] = (char)('0' + n % 10);
    while (n /= 10);
    say(digits + i);
}

static void send_reply(void) {
    reply[reply_len++] = '\r';
    reply[reply_len++] = '\n';
    if (torn)
        hal_usb_puts(BOARD_LAPTOP, "\r\n");
    torn = hal_usb_write(BOARD_LAPTOP, reply, reply_len) != HAL_OK;
    reply_len = 0;
}

static bool same(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

/* A number of at most three digits up to `end`, or -1. */
static int number(const char *s, char end) {
    int n = 0, digits = 0;
    for (; *s >= '0' && *s <= '9'; s++, digits++)
        n = n * 10 + (*s - '0');
    return digits >= 1 && digits <= 3 && *s == end ? n : -1;
}

static int hex_digit(char c) {
    if (c >= '0' && c <= '9')
        return c - '0';
    return c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
}

static bool find_color(const char *word, rgb *out) {
    for (size_t i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++)
        if (same(word, NAMES[i].name)) {
            *out = NAMES[i].color;
            return true;
        }
    if (*word != '#')
        return false;
    uint32_t value = 0;
    for (int i = 1; i <= 6; i++) {
        int d = hex_digit(word[i]);
        if (d < 0)
            return false;
        value = value << 4 | (uint32_t)d;
    }
    *out = (rgb){(uint8_t)(value >> 16), (uint8_t)(value >> 8), (uint8_t)value};
    return word[7] == 0;
}

/* Which lights: "3" or "1-6". */
static bool find_lights(char *word, int *first, int *last) {
    char *dash = word;
    while (*dash && *dash != '-')
        dash++;
    *first = number(word, *dash);
    *last = *dash ? number(dash + 1, 0) : *first;
    return *first >= 1 && *first <= *last && *last <= LAMPS;
}

/* Does what the line says and returns NULL, or changes nothing and returns what is wrong with it. */
static const char *obey(char *line) {
    char *word[4];
    int words = 0;
    for (char *p = line; *p;) {
        while (*p == ' ' || *p == '\t')
            *p++ = 0;
        if (!*p)
            break;
        if (words == 4)
            return "too many words";
        word[words++] = p;
        while (*p && *p != ' ' && *p != '\t') {
            if (*p >= 'A' && *p <= 'Z')
                *p += 'a' - 'A';
            p++;
        }
    }
    if (words == 0)
        return "empty line";
    if (words == 1 && same(word[0], "version")) {
        say("ok " BOARD_NAME " " BOARD_VERSION);
        return NULL;
    }
    int at = 0, first = 1, last = LAMPS;
    if (*word[0] >= '0' && *word[0] <= '9') {
        if (!find_lights(word[0], &first, &last))
            return "lights are 1 to 12, one like 3 or some like 1-6";
        at = 1;
    }
    if (words == at)
        return "no colour";
    rgb color = {0, 0, 0};
    int percent = 100;
    bool off = same(word[at], "off");
    if (!off && !find_color(word[at], &color))
        return "unknown colour";
    if (words > at + (off ? 1 : 2))
        return "too many words";
    if (words == at + 2) {
        percent = number(word[at + 1], 0);
        if (percent < 0 || percent > 100)
            return "brightness is 0 to 100";
    }
    ws2812b_color mixed = mix(color, (uint32_t)percent);
    for (int n = first; n <= last; n++)
        colors[n - 1] = mixed;
    dirty = true;
    say("ok ");
    if (at) {
        say_number((uint32_t)first);
        if (last > first) {
            say("-");
            say_number((uint32_t)last);
        }
        say(" ");
    }
    say(word[at]);
    if (!off) {
        say(" ");
        say_number((uint32_t)percent);
    }
    return NULL;
}

/* --- the line --------------------------------------------------------------------------------------------------- */

static char line[LINE_MAX + 1];
static size_t line_len; /* LINE_MAX + 1: longer than that */
static bool after_cr;

static void forget_line(void) {
    line_len = 0;
    after_cr = false;
}

/* True when the byte has ended a line, which then is answered. CR, LF and CR LF all end one. */
static bool take(char c) {
    if (c == '\n' && after_cr) {
        after_cr = false;
        return false;
    }
    after_cr = c == '\r';
    if (c != '\r' && c != '\n') {
        if (line_len < LINE_MAX)
            line[line_len] = c ? c : '?'; /* a zero would end the text early */
        if (line_len <= LINE_MAX)
            line_len++;
        return false;
    }
    const char *wrong = "line too long";
    if (line_len <= LINE_MAX) {
        line[line_len] = 0;
        wrong = obey(line);
    }
    line_len = 0;
    if (wrong) {
        say("error ");
        say(wrong);
    }
    send_reply();
    return true;
}

/* A computer that got no answer a few times, because a contact bounced, leaves the device alone until it is plugged in
 * again. This does it for the user, but only while the cable is fresh in its socket. Later on, a laptop that went to
 * sleep looks the same from here, and some wake up when something comes and goes at a socket. */
static void plug_again(uint32_t now, bool here) {
    static uint32_t since;
    static bool fresh = true;
    if (now >= FRESH_MS)
        fresh = false;
    if (here)
        since = now;
    if (!fresh || now - since < REPLUG_MS)
        return;
    since = now;
    hal_usb_replug(BOARD_LAPTOP);
}

int main(void) {
    hal_pin_write(BOARD_LAMPS_ON, false);
    hal_pin_mode(BOARD_LAMPS_ON, HAL_OUT);
    hal_watchdog_start(WATCHDOG_MS);
    hal_usb_init(BOARD_LAPTOP);
    uint32_t heard_at = 0, here_at = 0;
    for (;;) {
        hal_watchdog_feed();
        bool here = hal_usb_connected(BOARD_LAPTOP);
        uint32_t now = hal_millis();
        if (here)
            here_at = now;
        plug_again(now, here);
        for (int i = 0; i < BYTES_AT_ONCE; i++) {
            int c = hal_usb_get(BOARD_LAPTOP);
            if (c < 0)
                break;
            if (take((char)c))
                heard_at = now;
        }
        if (now - here_at >= GONE_MS) {
            forget_line();
            all_dark();
        } else if (now - heard_at >= SILENCE_MS) {
            all_dark();
        }
        show(now);
        hal_idle();
    }
}
