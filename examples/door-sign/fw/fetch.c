#include "fetch.h"

#include "board.h"
#include "esp_at_drv.h"
#include "words.h"

enum { ANSWER_MS = 6000, SHORTEST_S = 60, LONGEST_S = 86400, USUAL_S = 3600 };

static esp_at radio;

static void off(void) {
    hal_pin_write(BOARD_RADIO_ON, false);
    /* A serial line rests high. Into a module without a supply that is one: it crept to 2.7 V. */
    hal_pin_mode(BOARD_NET.tx.pin, HAL_IN_PULLDOWN);
    hal_pin_mode(BOARD_NET.rx.pin, HAL_IN_PULLDOWN);
}

void fetch_init(void) {
    hal_pin_mode(BOARD_RADIO_ON, HAL_OUT);
    off();
}

/* One line of the answer. True: it was the last. A word that is not known belongs to a later server. */
static bool understand(char *line, page *p, uint32_t *wait_s) {
    char *rest = words_find(line, ' ');
    if (rest)
        *rest++ = 0;
    else
        rest = line + words_length(line);
    const struct {
        const char *word;
        char *to;
        size_t room;
    } texts[] = {{"room", p->room, sizeof p->room},    {"title", p->title, sizeof p->title},
                 {"below", p->below, sizeof p->below}, {"next", p->next, sizeof p->next},
                 {"left", p->left, sizeof p->left},    {"right", p->right, sizeof p->right}};
    for (size_t i = 0; i < sizeof texts / sizeof *texts; i++)
        if (words_same(line, texts[i].word))
            words_copy(texts[i].to, texts[i].room, rest);
    if (words_same(line, "busy"))
        p->busy = true;
    if (words_same(line, "wait")) {
        uint32_t s = 0;
        for (; *rest >= '0' && *rest <= '9' && s <= LONGEST_S; rest++)
            s = s * 10 + (uint32_t)(*rest - '0');
        *wait_s = s < SHORTEST_S ? SHORTEST_S : s > LONGEST_S ? LONGEST_S : s;
    }
    return words_same(line, "end");
}

static const char *listen(page *to, uint32_t *wait_s) {
    static page fresh;
    static char line[100], part[64];
    uint32_t wait = USUAL_S, since = hal_millis();
    size_t length = 0;
    memset(&fresh, 0, sizeof fresh);
    while (hal_millis() - since < ANSWER_MS) {
        int n = esp_at_receive(&radio, part, sizeof part);
        if (n < 0)
            return "the server broke off";
        if (!n)
            hal_sleep_ms(5);
        for (int i = 0; i < n; i++) {
            if (part[i] == '\n') {
                line[length] = 0;
                length = 0;
                if (understand(line, &fresh, &wait)) {
                    *to = fresh;
                    *wait_s = wait;
                    return NULL;
                }
            } else if (part[i] != '\r' && length < sizeof line - 1) {
                line[length++] = part[i];
            }
        }
    }
    return "the server does not answer";
}

static const char *visit(const settings *s, const char *button, uint32_t cell_mv, page *to, uint32_t *wait_s) {
    char question[48];
    if (esp_at_start(&radio, BOARD_NET))
        return "the radio does not answer";
    hal_watchdog_feed();
    switch (esp_at_join(&radio, s->network, s->password)) {
    case 0:
        break;
    case ESP_AT_EWORD:
        return "the network refuses the password";
    case ESP_AT_ENETWORK:
        return "the network is not there";
    default:
        return "the network does not let it in";
    }
    hal_watchdog_feed();
    if (esp_at_open(&radio, s->server, s->port))
        return "the server cannot be reached";
    hal_watchdog_feed();
    char *end = words_add_number(words_add(question, "sign "), s->sign);
    end = words_add(end, " ");
    end = words_add_number(end, cell_mv);
    end = words_add(end, "mV");
    if (button[0])
        end = words_add(words_add(end, " "), button);
    end = words_add(end, "\n");
    if (esp_at_send(&radio, question, (size_t)(end - question)))
        return "the server broke off";
    const char *trouble = listen(to, wait_s);
    hal_watchdog_feed();
    if (!trouble)
        esp_at_close(&radio);
    return trouble;
}

const char *fetch(const settings *s, const char *button, uint32_t cell_mv, page *to, uint32_t *wait_s) {
    hal_watchdog_feed();
    hal_pin_write(BOARD_RADIO_ON, true);
    hal_uart_init(BOARD_NET, 115200);
    const char *trouble = visit(s, button, cell_mv, to, wait_s);
    off();
    hal_watchdog_feed();
    return trouble;
}
