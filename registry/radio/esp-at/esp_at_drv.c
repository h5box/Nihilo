#include "esp_at_drv.h"

/* What the module says, between lines that nobody has asked for. */
typedef enum { NOTHING, READY, GOOD, BAD, PROMPT, SENT, UNSENT, NO_NETWORK, WRONG_WORD, BYTES } word;

/* So short that a module that still waits for the rest of one is through with it soon, see restart(). */
#define PIECE 256

static const char header[] = "+CIPRECVDATA:";
static const char message[] = "+MQTTSUBRECV:0,\"";
/* What of it comes next */
enum { NO_MESSAGE, TOPIC, COUNT, TEXT };

static bool begins(const esp_at *m, const char *with) {
    const char *at = m->line;
    while (*with && *at == *with)
        at++, with++;
    return !*with;
}

/* `0,CONNECT`: the digit of the connection stands first if the module may have several. */
static bool is_of_link(esp_at *m, const char *what) {
    if (!m->serves || m->line[0] < '0' || m->line[0] > '4' || m->line[1] != ',')
        return false;
    for (int i = 0; what[i] || m->line[2 + i]; i++)
        if (what[i] != m->line[2 + i])
            return false;
    return true;
}

static word meaning(esp_at *m) {
    if (is_of_link(m, "CONNECT")) {
        m->link = m->line[0];
        m->open = true;
        m->waits = false;
        return NOTHING;
    }
    if (is_of_link(m, "CLOSED")) {
        if (m->line[0] == m->link)
            m->open = false;
        return NOTHING;
    }
    if (begins(m, "OK"))
        return GOOD;
    if (begins(m, "ERROR"))
        return BAD;
    if (begins(m, "SEND OK"))
        return SENT;
    if (begins(m, "SEND FAIL"))
        return UNSENT;
    if (begins(m, "ready")) {
        /* Not always because of esp_at_start(): a dip of the supply may have hit the module alone. */
        m->joined = m->open = m->waits = m->online = m->serves = false;
        return READY;
    }
    if (begins(m, "+MQTTPUB:OK"))
        return SENT;
    if (begins(m, "+MQTTPUB:FAIL"))
        return UNSENT;
    if (begins(m, "+CWJAP:2"))
        return WRONG_WORD;
    if (begins(m, "+CWJAP:3"))
        return NO_NETWORK;
    if (begins(m, "+IPD,"))
        m->waits = true;
    else if (begins(m, "WIFI GOT IP"))
        m->joined = true;
    else if (begins(m, "WIFI DISCONNECT"))
        m->joined = m->open = false;
    else if (begins(m, "CLOSED"))
        m->open = false;
    else if (begins(m, "+MQTTCONNECTED"))
        m->online = true;
    else if (begins(m, "+MQTTDISCONNECTED"))
        m->online = false;
    return NOTHING;
}

static void keep(esp_at *m, char c) {
    if (m->at < m->room)
        m->inbox[m->at] = c;
    m->at = m->at < m->room ? m->at + 1 : m->room + 1; /* too long, and stays so */
}

/* +MQTTSUBRECV:0,"topic",4,test: a topic ends with `",`. The byte before is in `line`, for the inbox may be too small.
 */
static void take_message(esp_at *m, char c) {
    if (m->part == TOPIC) {
        if (c == ',' && m->line[0] == '"') {
            if (m->at <= m->room)
                m->inbox[m->at - 1] = 0;
            m->part = COUNT;
        } else {
            keep(m, c);
        }
        m->line[0] = c;
        return;
    }
    if (m->part == COUNT) {
        if (c != ',') {
            m->rest = (uint16_t)(m->rest * 10 + (uint8_t)(c - '0'));
            return;
        }
        m->part = TEXT;
        m->length = 0;
    } else {
        keep(m, c);
        m->rest--;
    }
    if (m->rest)
        return;
    m->part = NO_MESSAGE;
    uint16_t end = m->at;
    keep(m, 0);
    if (m->at > m->room) {
        m->lost++;
        return;
    }
    const char *text = m->inbox;
    while (*text++) {
    }
    m->heard(m->inbox, text, (size_t)(m->inbox + end - text));
}

/* Takes one byte of the module. Two answers do not end with a line: `>`, and the header in front of bytes. */
static word take(esp_at *m, char c) {
    if (m->part) {
        take_message(m, c);
        return NOTHING;
    }
    if (c == '\r')
        return NOTHING;
    if (c != '\n') {
        if (m->length < sizeof m->line - 1)
            m->line[m->length++] = c;
        m->line[m->length] = 0;
        if (m->length == sizeof message - 1 && begins(m, message)) {
            m->part = TOPIC;
            m->line[0] = 0;
            m->at = m->rest = 0;
            m->length = 0;
            return NOTHING;
        }
        bool bytes = c == ',' && begins(m, header);
        if (!bytes && !(m->length == 1 && c == '>'))
            return NOTHING;
        m->length = 0;
        return bytes ? BYTES : PROMPT;
    }
    m->line[m->length] = 0;
    m->length = 0;
    return meaning(m);
}

/* The next answer, or NOTHING after so many milliseconds. */
static word answer(esp_at *m, uint32_t ms) {
    uint32_t from = hal_millis();
    do {
        int c = hal_uart_get(m->port);
        word w = c < 0 ? NOTHING : take(m, (char)c);
        if (w != NOTHING)
            return w;
    } while (hal_millis() - from <= ms);
    return NOTHING;
}

/* 0 when `wanted` comes. */
static int expect(esp_at *m, word wanted, uint32_t ms) {
    int why = ESP_AT_EREFUSED;
    for (;;) {
        word w = answer(m, ms);
        if (w == wanted)
            return 0;
        if (w == NOTHING)
            return ESP_AT_ESILENT;
        if (w == NO_NETWORK)
            why = ESP_AT_ENETWORK;
        if (w == WRONG_WORD)
            why = ESP_AT_EWORD;
        if (w == BAD || w == UNSENT)
            return why;
    }
}

static int command(esp_at *m, const char *text, uint32_t ms) {
    hal_uart_puts(m->port, text);
    hal_uart_puts(m->port, "\r\n");
    return expect(m, GOOD, ms);
}

static void put_number(esp_at *m, uint32_t n) {
    char text[11];
    char *at = text + sizeof text - 1;
    *at = 0;
    do {
        *--at = (char)('0' + n % 10);
    } while (n /= 10);
    hal_uart_puts(m->port, at);
}

/* Which connection, in front of what else a command wants to know. */
static void put_link(esp_at *m) {
    if (m->serves) {
        hal_uart_write(m->port, &m->link, 1);
        hal_uart_puts(m->port, ",");
    }
}

static void put_quoted(esp_at *m, const char *text) {
    hal_uart_puts(m->port, "\"");
    for (; *text; text++) {
        if (*text == ',' || *text == '"' || *text == '\\')
            hal_uart_puts(m->port, "\\");
        hal_uart_write(m->port, text, 1);
    }
    hal_uart_puts(m->port, "\"");
}

/* The module may be starting, or in the middle of a command or of the bytes of one: these commands fill that up. An OK
 * may belong to what was before, so only the second one counts. */
static int restart(esp_at *m) {
    uint32_t from = hal_millis();
    while (hal_millis() - from < 3000)
        if (command(m, "AT", 20) == 0 && command(m, "AT+RST", 100) == 0)
            return expect(m, READY, 2000);
    return ESP_AT_ESILENT;
}

int esp_at_start(esp_at *m, hal_uart port) {
    static const char *const settings[] = {"ATE0", "AT+SYSSTORE=0", "AT+CWMODE=1", "AT+CIPRECVTYPE=1"};
    *m = (esp_at){.port = port};
    int e = restart(m);
    for (size_t i = 0; e == 0 && i < sizeof settings / sizeof *settings; i++)
        e = command(m, settings[i], 500);
    m->joined = m->open = m->waits = m->online = false;
    return e;
}

int esp_at_join(esp_at *m, const char *name, const char *password) {
    m->joined = m->open = m->waits = m->online = false;
    hal_uart_puts(m->port, "AT+CWJAP=");
    put_quoted(m, name);
    hal_uart_puts(m->port, ",");
    put_quoted(m, password);
    hal_uart_puts(m->port, "\r\n");
    /* The firmware itself gives up after 15 s. */
    return expect(m, GOOD, 20000);
}

int esp_at_open(esp_at *m, const char *host, uint16_t port) {
    if (m->open || m->waits)
        esp_at_close(m);
    hal_uart_puts(m->port, "AT+CIPSTART=\"TCP\",");
    put_quoted(m, host);
    hal_uart_puts(m->port, ",");
    put_number(m, port);
    hal_uart_puts(m->port, ",,,10000\r\n");
    int e = expect(m, GOOD, 12000);
    m->open = e == 0;
    return e;
}

int esp_at_send(esp_at *m, const void *data, size_t n) {
    const uint8_t *from = data;
    while (n) {
        size_t some = n < PIECE ? n : PIECE;
        if (!m->open)
            return ESP_AT_ECLOSED;
        hal_uart_puts(m->port, "AT+CIPSEND=");
        put_link(m);
        put_number(m, some);
        hal_uart_puts(m->port, "\r\n");
        int e = expect(m, PROMPT, 1000);
        if (e == 0) {
            hal_uart_write(m->port, from, some);
            e = expect(m, SENT, 10000);
        }
        if (e)
            return m->open ? e : ESP_AT_ECLOSED;
        from += some;
        n -= some;
    }
    return 0;
}

static int bytes(esp_at *m, uint8_t *to, size_t room) {
    int e = expect(m, BYTES, 1000);
    if (e == ESP_AT_EREFUSED)
        return 0; /* what was announced has been fetched already */
    if (e)
        return e;
    size_t count = 0;
    for (const char *digit = m->line + sizeof header - 1; *digit >= '0' && *digit <= '9'; digit++)
        count = count * 10 + (size_t)(*digit - '0');
    if (count > room)
        return HAL_EDATA;
    uint32_t from = hal_millis();
    for (size_t i = 0; i < count;) {
        int c = hal_uart_get(m->port);
        if (c >= 0) {
            to[i++] = (uint8_t)c;
            from = hal_millis();
        } else if (hal_millis() - from > 100) {
            return HAL_EDATA;
        }
    }
    e = expect(m, GOOD, 1000);
    return e ? e : (int)count;
}

int esp_at_receive(esp_at *m, void *data, size_t room) {
    esp_at_poll(m);
    if (!room)
        return 0;
    if (!m->waits)
        return m->open ? 0 : ESP_AT_ECLOSED;
    /* What comes while the module answers is announced again, so this is not cleared afterwards. */
    m->waits = false;
    hal_uart_puts(m->port, "AT+CIPRECVDATA=");
    put_link(m);
    put_number(m, room);
    hal_uart_puts(m->port, "\r\n");
    int count = bytes(m, data, room);
    if (count == (int)room)
        m->waits = true;
    return count;
}

int esp_at_serve(esp_at *m, uint16_t port) {
    static const char *const settings[] = {"AT+CIPMUX=1", "AT+CIPRECVTYPE=5,1", "AT+CIPSERVERMAXCONN=1"};
    if (m->open || m->waits)
        esp_at_close(m);
    int e = 0;
    for (size_t i = 0; e == 0 && i < sizeof settings / sizeof *settings; i++)
        e = command(m, settings[i], 1000);
    if (e)
        return e;
    /* Somebody may come before the module has said OK. */
    m->serves = true;
    m->link = '0';
    hal_uart_puts(m->port, "AT+CIPSERVER=1,");
    put_number(m, port);
    e = command(m, "", 1000);
    if (e)
        m->serves = false;
    return e;
}

int esp_at_close(esp_at *m) {
    hal_uart_puts(m->port, "AT+CIPCLOSE");
    if (m->serves) {
        hal_uart_puts(m->port, "=");
        hal_uart_write(m->port, &m->link, 1);
    }
    int e = command(m, "", 1000);
    m->open = m->waits = false;
    return e;
}

/* -------------------------------------------------------------------- MQTT */

int esp_at_mqtt_close(esp_at *m) {
    /* ERROR: there was none. */
    int e = command(m, "AT+MQTTCLEAN=0", 1000);
    m->online = false;
    return e == ESP_AT_EREFUSED ? 0 : e;
}

static int describe(esp_at *m, const esp_at_broker *to) {
    hal_uart_puts(m->port, "AT+MQTTUSERCFG=0,1,");
    put_quoted(m, to->id);
    hal_uart_puts(m->port, ",");
    put_quoted(m, to->user);
    hal_uart_puts(m->port, ",");
    put_quoted(m, to->password);
    return command(m, ",0,0,\"\"", 1000);
}

int esp_at_mqtt_connect(esp_at *m, const esp_at_broker *to) {
    int e = esp_at_mqtt_close(m);
    /* The guide: after AT+MQTTCLEAN all of these end in ERROR until the module has cleaned up. */
    uint32_t from = hal_millis();
    if (!e)
        while ((e = describe(m, to)) == ESP_AT_EREFUSED && hal_millis() - from < 2000)
            hal_sleep_ms(50);
    if (e)
        return e;
    hal_uart_puts(m->port, "AT+MQTTCONNCFG=0,");
    put_number(m, to->alive_s);
    hal_uart_puts(m->port, ",0,");
    put_quoted(m, to->will_topic ? to->will_topic : "");
    hal_uart_puts(m->port, ",");
    put_quoted(m, to->will ? to->will : "");
    e = command(m, to->will_topic ? ",1,1" : ",0,0", 1000);
    if (e)
        return e;
    hal_uart_puts(m->port, "AT+MQTTCONN=0,");
    put_quoted(m, to->host);
    hal_uart_puts(m->port, ",");
    put_number(m, to->port);
    /* It gives up after 15 s. */
    e = command(m, ",1", 20000);
    return e;
}

int esp_at_mqtt_publish(esp_at *m, const char *topic, const void *text, size_t n, bool stays) {
    if (!m->online)
        return ESP_AT_ECLOSED;
    /* The bytes on their own and not in the command, so that nothing in them has to be escaped. */
    hal_uart_puts(m->port, "AT+MQTTPUBRAW=0,");
    put_quoted(m, topic);
    hal_uart_puts(m->port, ",");
    put_number(m, n);
    hal_uart_puts(m->port, stays ? ",1,1\r\n" : ",1,0\r\n");
    int e = expect(m, PROMPT, 1000);
    if (e)
        return e;
    hal_uart_write(m->port, text, n);
    return expect(m, SENT, 20000);
}

void esp_at_mqtt_hear(esp_at *m, esp_at_message heard, char *inbox, uint16_t room) {
    m->heard = heard;
    m->inbox = inbox;
    m->room = room;
}

int esp_at_mqtt_subscribe(esp_at *m, const char *topic) {
    if (!m->online)
        return ESP_AT_ECLOSED;
    hal_uart_puts(m->port, "AT+MQTTSUB=0,");
    put_quoted(m, topic);
    return command(m, ",1", 20000);
}

void esp_at_poll(esp_at *m) {
    int c;
    while ((c = hal_uart_get(m->port)) >= 0)
        take(m, (char)c);
}
