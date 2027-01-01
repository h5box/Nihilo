/* The board of a small 3D printer: reads G-code from USB and answers as Marlin does, so that the usual programs can
 * talk to it. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "printer.h"

enum {
    WATCHDOG_MS = 500,
    DRIVERS_MS = 250,
    BUSY_MS = 2000,      /* so often it says that it is still at it */
    SILENCE_MS = 600000, /* a computer that says nothing for so long, and nothing moves: the heaters go off */
    LONGEST = 96,
};

/* How far the carriages go; the switches are at 0. */
static const float FAR[3] = {120, 120, 120};
static const float SEEK[3] = {40, 40, 6};
static const float COLDEST = 170; /* C, below which the filament does not move */

static char text[LONGEST + 1];
static size_t length;
static bool too_long;
static float place[AXES], feed = 25;
static bool relative, relative_e, homed[3], rests = true;
static uint32_t lines, heard, told, looked;
static const char *reason;
static volatile bool waits;

/* ---------------------------------------------------------------- what it says */

static void say(const char *s) {
    hal_usb_puts(BOARD_COMPUTER, s);
}

static void number(float x, int places) {
    char out[16];
    int n = sizeof out;
    bool minus = x < 0;
    float scale = 1;
    for (int i = 0; i < places; i++)
        scale *= 10;
    uint32_t v = (uint32_t)((minus ? -x : x) * scale + 0.5f);
    out[--n] = 0;
    for (int i = 0; i < places; i++, v /= 10)
        out[--n] = (char)('0' + v % 10);
    if (places)
        out[--n] = '.';
    do {
        out[--n] = (char)('0' + v % 10);
        v /= 10;
    } while (v);
    if (minus)
        out[--n] = '-';
    say(out + n);
}

static void temperatures(void) {
    say("T:");
    number(heat_is(NOZZLE), 1);
    say(" /");
    number(heat_wanted(NOZZLE), 1);
    say(" B:");
    number(heat_is(BED), 1);
    say(" /");
    number(heat_wanted(BED), 1);
}

/* ---------------------------------------------------------------- what goes on all the time */

static void rest(bool on) {
    rests = on;
    hal_pin_write(BOARD_REST, on);
    if (on)
        homed[X] = homed[Y] = homed[Z] = false;
}

bool failed(void) {
    return reason != NULL;
}

void fail(const char *why) {
    if (reason)
        return;
    reason = why;
    heat_end();
    motion_abort();
    rest(true);
    hal_pwm_set(BOARD_BLOWING, 20000, 1000);
    say("Error:");
    say(why);
    say("\nError:Printer halted. kill() called!\n");
}

void serve(void) {
    if (waits)
        hal_idle();
    hal_watchdog_feed();
    uint32_t now = hal_millis();
    hal_pin_write(BOARD_ALIVE, reason ? now / 125 % 2 : now / 1000 % 2);
    if (reason)
        return;
    const char *why = heat_serve();
    if (!why && now - looked >= DRIVERS_MS) {
        looked = now;
        why = drivers_look();
    }
    if (why) {
        fail(why);
        return;
    }
    if (motion_moves())
        heard = now;
    if (now - heard > SILENCE_MS && (heat_wanted(NOZZLE) > 0 || heat_wanted(BED) > 0)) {
        heat_want(NOZZLE, 0);
        heat_want(BED, 0);
        say("echo:nobody has said anything for ten minutes: heaters off\n");
    }
    if (waits && now - told >= BUSY_MS) {
        told = now;
        say("echo:busy: processing ");
        temperatures();
        say("\n");
    }
}

/* ---------------------------------------------------------------- what it is told */

/* The number behind `letter`. */
static bool has(const char *s, char letter, float *value) {
    for (; *s; s++) {
        if (*s != letter)
            continue;
        s++;
        bool minus = *s == '-', any = false;
        if (*s == '-' || *s == '+')
            s++;
        float v = 0, part = 1;
        for (; *s >= '0' && *s <= '9'; s++, any = true)
            v = v * 10 + (float)(*s - '0');
        if (*s == '.')
            for (s++; *s >= '0' && *s <= '9'; s++, any = true)
                v += (float)(*s - '0') * (part /= 10);
        if (!any)
            return false;
        *value = minus ? -v : v;
        return true;
    }
    return false;
}

static void move(const char *s) {
    static const char NAMES[AXES] = {'X', 'Y', 'Z', 'E'};
    float v, to[AXES];
    if (has(s, 'F', &v) && v > 0)
        feed = v / 60;
    for (int i = 0; i < AXES; i++) {
        to[i] = place[i];
        if (has(s, NAMES[i], &v))
            to[i] = (i == E ? relative_e : relative) ? place[i] + v : v;
        /* Between the switch and the far end, as soon as it knows where that is. */
        if (i != E && homed[i])
            to[i] = to[i] < 0 ? 0 : to[i] > FAR[i] ? FAR[i] : to[i];
    }
    if (to[E] != place[E] && heat_is(NOZZLE) < COLDEST) {
        say("echo: cold extrusion prevented\n");
        motion_set(E, to[E]);
        place[E] = to[E];
    }
    if (rests)
        rest(false);
    motion_line(to, feed);
    for (int i = 0; i < AXES; i++)
        place[i] = to[i];
}

static void home(const char *s) {
    bool any = false, wanted[3] = {false, false, false};
    for (const char *c = s; *c; c++)
        if (*c >= 'X' && *c <= 'Z')
            any = wanted[*c - 'X'] = true;
    static const char *const LOST[3] = {"homing X failed: its switch does not close",
                                        "homing Y failed: its switch does not close",
                                        "homing Z failed: its switch does not close"};
    if (rests)
        rest(false);
    for (int i = 0; i < 3; i++) {
        if (any && !wanted[i])
            continue;
        /* Quickly until it clicks, back, and slowly once more. */
        if (!motion_seek(i, -1.1f * FAR[i], SEEK[i])) {
            fail(LOST[i]);
            return;
        }
        float to[AXES];
        for (int k = 0; k < AXES; k++)
            to[k] = motion_where(k);
        to[i] += 2;
        motion_line(to, SEEK[i]);
        motion_finish();
        if (!motion_seek(i, -4, SEEK[i] / 8)) {
            fail(LOST[i]);
            return;
        }
        motion_set(i, 0);
        place[i] = 0;
        homed[i] = true;
    }
}

static void until_warm(heater which) {
    while (!heat_reached(which) && !failed())
        serve();
}

static void letter_g(int code, const char *s) {
    float v;
    switch (code) {
    case 0:
    case 1:
        move(s);
        break;
    case 4: {
        uint32_t ms = has(s, 'P', &v) ? (uint32_t)v : has(s, 'S', &v) ? (uint32_t)(v * 1000) : 0;
        motion_finish();
        for (uint32_t since = hal_millis(); hal_millis() - since < ms && !failed();)
            serve();
        break;
    }
    case 21:
        break; /* millimetres: always */
    case 28:
        home(s);
        break;
    case 90:
        relative = relative_e = false;
        break;
    case 91:
        relative = relative_e = true;
        break;
    case 92:
        if (has(s, 'E', &v)) {
            motion_set(E, v);
            place[E] = v;
        }
        break;
    default:
        say("echo:Unknown command\n");
    }
}

static void letter_m(int code, const char *s) {
    float v;
    switch (code) {
    case 17:
        rest(false);
        break;
    case 18:
    case 84:
        motion_finish();
        rest(true);
        break;
    case 82:
        relative_e = false;
        break;
    case 83:
        relative_e = true;
        break;
    case 104:
    case 109:
        if (has(s, 'S', &v) || has(s, 'R', &v))
            heat_want(NOZZLE, v);
        if (code == 109)
            until_warm(NOZZLE);
        break;
    case 140:
    case 190:
        if (has(s, 'S', &v) || has(s, 'R', &v))
            heat_want(BED, v);
        if (code == 190)
            until_warm(BED);
        break;
    case 105:
        say("ok ");
        temperatures();
        say("\n");
        return;
    case 106:
        hal_pwm_set(BOARD_BLOWING, 20000, has(s, 'S', &v) ? (uint32_t)(v * 1000 / 255) : 1000);
        break;
    case 107:
        hal_pwm_set(BOARD_BLOWING, 20000, 0);
        break;
    case 110:
        break; /* main() has the number */
    case 112:
        fail("stopped by M112");
        return;
    case 114:
        motion_finish();
        say("X:");
        number(motion_where(X), 2);
        say(" Y:");
        number(motion_where(Y), 2);
        say(" Z:");
        number(motion_where(Z), 2);
        say(" E:");
        number(motion_where(E), 2);
        say("\n");
        break;
    case 115:
        say("FIRMWARE_NAME:Nihilo printer board PROTOCOL_VERSION:1.0 EXTRUDER_COUNT:1\n");
        break;
    case 400:
        motion_finish();
        break;
    default:
        say("echo:Unknown command\n");
    }
}

/* One line: "N12 G1 X3*57", with or without number and sum. */
static void obey(char *s) {
    float v;
    uint8_t sum = 0;
    char *star = s;
    while (*star && *star != '*')
        sum ^= (uint8_t)*star++;
    bool summed = *star == '*';
    *star = 0;
    if (*s == 'N') {
        uint32_t n = has(s, 'N', &v) ? (uint32_t)v : 0;
        bool fresh = has(s, 'M', &v) && v == 110;
        uint32_t given = 0;
        for (const char *c = star + 1; summed && *c >= '0' && *c <= '9'; c++)
            given = given * 10 + (uint32_t)(*c - '0');
        if (!summed || given != sum || (!fresh && n != lines + 1)) {
            say("Error:line number or checksum wrong\nResend: ");
            number((float)(lines + 1), 0);
            say("\nok\n");
            return;
        }
        lines = n;
        while (*s && *s != ' ')
            s++;
    }
    while (*s == ' ')
        s++;
    if (!*s || *s == ';')
        return;
    for (char *c = s; *c; c++)
        if (*c == ';')
            *c = 0;
    if (reason) {
        say("Error:");
        say(reason);
        say("\n");
        return;
    }
    char letter = *s;
    if (!has(s, letter, &v)) {
        say("echo:Unknown command\nok\n");
        return;
    }
    waits = true;
    told = hal_millis();
    if (letter == 'G')
        letter_g((int)v, s);
    else if (letter == 'M')
        letter_m((int)v, s);
    else
        say("echo:Unknown command\n");
    waits = false;
    if (!reason && !(letter == 'M' && v == 105))
        say("ok\n");
}

int main(void) {
    hal_init();
    hal_pin_write(BOARD_REST, true);
    static const hal_pin OUT[] = {BOARD_REST, BOARD_ALIVE, BOARD_COOLING, BOARD_MELT, BOARD_WARM, BOARD_BEAT};
    for (size_t i = 0; i < sizeof OUT / sizeof *OUT; i++)
        hal_pin_mode(OUT[i], HAL_OUT);
    hal_watchdog_start(WATCHDOG_MS);
    hal_pwm_set(BOARD_BLOWING, 20000, 0);
    motion_init();
    hal_usb_init(BOARD_COMPUTER);
    for (uint32_t since = hal_millis(); hal_millis() - since < 100;)
        hal_idle();
    hal_watchdog_feed();
    /* Then nothing is switched on, the guard neither. */
    const char *why = NULL;
    if (hal_reset_reason() == HAL_RESET_WATCHDOG)
        why = "the program has stood still, and was started again";
    if (!why)
        why = heat_init();
    hal_watchdog_feed();
    if (!why)
        why = drivers_init();
    if (why)
        fail(why);
    bool greeted = false;
    for (;;) {
        serve();
        if (!greeted && hal_usb_connected(BOARD_COMPUTER)) {
            greeted = true;
            say("start\n");
            if (reason) {
                say("Error:");
                say(reason);
                say("\n");
            }
        }
        int c = hal_usb_get(BOARD_COMPUTER);
        if (c < 0) {
            hal_idle();
            continue;
        }
        heard = hal_millis();
        if (c != '\n' && c != '\r') {
            if (length < LONGEST)
                text[length++] = (char)c;
            else
                too_long = true;
            continue;
        }
        text[length] = 0;
        if (length && !too_long)
            obey(text);
        length = 0;
        too_long = false;
    }
}
