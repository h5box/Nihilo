#include "settings.h"

#include "board.h"
#include "hal_store.h"
#include "words.h"

static char line[96];
static uint8_t length;
static bool too_long;
static bool returned; /* the line has ended with \r, and \n may follow */

static const char HELP[] = "This sign fetches its page over WLAN. Tell it:\r\n"
                           "  network NAME\r\n"
                           "  password WORDS     (nothing behind it: an open network)\r\n"
                           "  server HOST [PORT] (8023 without a port)\r\n"
                           "  sign NUMBER        (1 to 65535, by which the server knows it)\r\n"
                           "  show               what it knows, but not the password\r\n"
                           "  now                fetch the page\r\n"
                           "Every setting is kept at once.\r\n";

bool settings_load(settings *s) {
    if (!hal_store_read(s, sizeof *s))
        return true;
    memset(s, 0, sizeof *s);
    s->port = SETTINGS_PORT;
    s->sign = 1;
    return false;
}

bool settings_complete(const settings *s) {
    return s->network[0] && s->server[0];
}

void settings_restart(void) {
    length = 0;
    too_long = false;
}

void settings_say(const char *what, const char *more) {
    hal_uart_puts(BOARD_USB, what);
    hal_uart_puts(BOARD_USB, more);
    hal_uart_puts(BOARD_USB, "\r\n");
}

/* 1 to 65535, or 0. */
static uint16_t number(const char *digits) {
    uint32_t n = 0;
    if (!*digits)
        return 0;
    for (; *digits; digits++) {
        if (*digits < '0' || *digits > '9')
            return 0;
        n = n * 10 + (uint32_t)(*digits - '0');
        if (n > 65535)
            return 0;
    }
    return (uint16_t)n;
}

static void show(const settings *s) {
    char n[6];
    settings_say("network ", s->network[0] ? s->network : "(none yet)");
    settings_say("password ", s->password[0] ? "(set)" : "(none)");
    hal_uart_puts(BOARD_USB, "server ");
    hal_uart_puts(BOARD_USB, s->server[0] ? s->server : "(none yet)");
    words_add_number(n, s->port);
    settings_say(" ", n);
    words_add_number(n, s->sign);
    settings_say("sign ", n);
}

/* What stands behind `word` and a blank, "" if nothing does, NULL if the line says something else. */
static const char *behind(const char *word) {
    size_t n = words_length(word);
    if (memcmp(line, word, n))
        return NULL;
    return line[n] == ' ' ? line + n + 1 : line[n] ? NULL : "";
}

static bool take(char *to, size_t room, const char *from) {
    if (words_length(from) >= room)
        return false;
    words_copy(to, room, from);
    return true;
}

static heard obey(settings *s) {
    settings was = *s;
    const char *rest;
    bool good = true;
    if (!line[0]) {
        settings_say("Door sign. Type help", "");
        return HEARD_SOMETHING;
    }
    if (behind("help")) {
        hal_uart_puts(BOARD_USB, HELP);
        return HEARD_SOMETHING;
    }
    if (behind("show")) {
        show(s);
        return HEARD_SOMETHING;
    }
    if (behind("now")) {
        if (settings_complete(s))
            return HEARD_NOW;
        settings_say("It needs a network and a server first: type help", "");
        return HEARD_SOMETHING;
    }
    if ((rest = behind("network"))) {
        good = *rest && take(s->network, sizeof s->network, rest);
    } else if ((rest = behind("password"))) {
        /* WPA2: 8 to 63 characters, or 64 digits */
        good = (!*rest || words_length(rest) >= 8) && take(s->password, sizeof s->password, rest);
    } else if ((rest = behind("server"))) {
        char *port = words_find(line + 7, ' ');
        uint16_t n = SETTINGS_PORT;
        if (*rest && port) {
            *port = 0;
            n = number(port + 1);
        }
        good = *rest && n && take(s->server, sizeof s->server, rest);
        if (good)
            s->port = n;
    } else if ((rest = behind("sign"))) {
        good = number(rest);
        if (good)
            s->sign = number(rest);
    } else {
        settings_say("Not understood. Type help", "");
        return HEARD_SOMETHING;
    }
    if (!good) {
        *s = was;
        settings_say("That cannot be one, nothing has changed. Type help", "");
    } else if (memcmp(&was, s, sizeof was) && hal_store_write(s, sizeof *s)) {
        *s = was;
        settings_say("The flash did not take it, nothing has changed", "");
    } else {
        settings_say("Kept", settings_complete(s) ? ". Type now to fetch the page" : "");
    }
    return HEARD_SOMETHING;
}

heard settings_listen(settings *s) {
    heard what = HEARD_NOTHING;
    int c;
    while (what != HEARD_NOW && (c = hal_uart_get(BOARD_USB)) >= 0) {
        what = HEARD_SOMETHING;
        if (c == '\r' || c == '\n') {
            /* A terminal shows what it has sent only if it comes back. */
            hal_uart_puts(BOARD_USB, "\r\n");
            line[length] = 0;
            if (too_long)
                settings_say("That line is too long", "");
            else if (length || c == '\r' || !returned)
                what = obey(s);
            returned = c == '\r';
            settings_restart();
            continue;
        }
        returned = false;
        if (c == 8 || c == 127) {
            if (length) {
                length--;
                hal_uart_puts(BOARD_USB, "\b \b");
            }
        } else if (c >= ' ') {
            if (length < sizeof line - 1) {
                char echo = (char)c;
                line[length++] = echo;
                hal_uart_write(BOARD_USB, &echo, 1);
            } else {
                too_long = true;
            }
        }
    }
    return what;
}
