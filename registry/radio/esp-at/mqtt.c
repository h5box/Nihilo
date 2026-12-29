/* mqtt.c - the MQTT client of the firmware: version 3.1.1 over TCP, with real packets.
 *
 * Commands and answers follow the ESP-AT user guide, "MQTT AT Commands", the packets the standard of OASIS, and what
 * the guide leaves open ESP-IDF's component esp-mqtt, which the firmware uses. Quality 2, TLS, WebSocket, sessions that
 * outlast a connection and messages above 1024 bytes end in a fault. The firmware has a connection of its own for this;
 * here it is the only one, so AT+CIPSTART and MQTT exclude each other. */

#define MQTT_AGAIN (10 * NH_S)      /* esp-mqtt, MQTT_RECON_DEFAULT_MS */
#define MQTT_CLEANING (100 * NH_MS) /* estimate; guide: "Other MQTT commands return ERROR until that finishes" */
#define MQTT_ANSWER (10 * NH_S)     /* esp-mqtt, MQTT_NETWORK_TIMEOUT_MS: for CONNACK when it connects by itself */
enum { MQTT_WHOLE = 1024 };         /* guide, AT+MQTTSUB */

enum { CONNECT = 1, CONNACK, PUBLISH, PUBACK, SUBSCRIBE = 8, SUBACK, PINGREQ = 12, PINGRESP, DISCONNECT };

static uint8_t *put_short(uint8_t *to, size_t v) {
    *to++ = (uint8_t)(v >> 8);
    *to++ = (uint8_t)v;
    return to;
}
static uint8_t *put_text(uint8_t *to, const char *text) {
    size_t n = strlen(text);
    to = put_short(to, n);
    memcpy(to, text, n);
    return to + n;
}

/* `first`: kind of the packet and its flags; `body` ends at `end`. */
static void mqtt_say(nh_part *p, modem *m, uint8_t first, const uint8_t *body, const uint8_t *end) {
    nh_packet packet = {.kind = NH_NET_DATA};
    size_t n = (size_t)(end - body), left = n;
    packet.data[packet.length++] = first;
    do {
        packet.data[packet.length++] = (uint8_t)(left % 128 | (left > 127 ? 128 : 0));
        left /= 128;
    } while (left);
    memcpy(packet.data + packet.length, body, n);
    packet.length += (uint16_t)n;
    transmit(p, m, &packet);
    m->mqtt.pings = nh_now(p) + m->mqtt.keepalive * NH_S / 2;
}

/* The job of a command is over. */
static void mqtt_done(nh_part *p, modem *m, bool fine) {
    if (m->doing != MQTT_CONNECTING && m->doing != MQTT_WAITING)
        return;
    m->doing = FREE;
    if (m->mqtt.raw)
        say(p, m, "\r\n+MQTTPUB:%s\r\n", fine ? "OK" : "FAIL");
    else if (fine)
        good(p, m);
    else
        bad(p, m);
    m->mqtt.raw = false;
}

static void mqtt_seek(nh_part *p, modem *m) {
    mqtt_client *q = &m->mqtt;
    nh_packet packet = {.kind = NH_NET_OPEN, .port = q->port, .address = address(q->host)};
    if (!packet.address)
        strcpy(packet.name, q->host);
    q->line = REACHES;
    q->retries = NH_NEVER;
    q->gives_up = nh_now(p) + MQTT_ANSWER;
    transmit(p, m, &packet);
}

/* The connection has ended or did not come about. */
static void mqtt_over(nh_part *p, modem *m, int refusal) {
    mqtt_client *q = &m->mqtt;
    bool was = q->line == TALKS, asked = m->doing == MQTT_CONNECTING;
    if (q->line == CUT)
        return;
    q->line = CUT;
    q->pings = q->gives_up = NH_NEVER;
    m->got = 0;
    m->owes = false;
    if (was)
        say(p, m, "+MQTTDISCONNECTED:0\r\n");
    else if (refusal)
        say(p, m, "+MQTTERR:0,2,0x%x,0x0,0x0,0x0,0x0\r\n", (unsigned)refusal);
    else /* 0x8004: ESP_ERR_ESP_TLS_FAILED_CONNECT_TO_HOST of ESP-IDF */
        say(p, m, "+MQTTERR:0,1,0x0,0x8004,0x0,0x0,0x0\r\n");
    mqtt_done(p, m, false);
    /* A command that has failed is not tried again behind its back. The guide does not say whether AT+MQTTCONN may
     * follow at once then; here AT+MQTTCLEAN has to come first, which is right in both cases. */
    q->reconnect &= !asked;
    q->retries = q->reconnect ? nh_now(p) + MQTT_AGAIN : NH_NEVER;
}

/* The network is gone, or the client ends it. */
static void mqtt_cut(nh_part *p, modem *m) {
    if (m->mqtt.line != CUT && m->wifi == JOINED)
        tell(p, m, NH_NET_CLOSE);
    mqtt_over(p, m, 0);
}

static void mqtt_opened(nh_part *p, modem *m) {
    mqtt_client *q = &m->mqtt;
    uint8_t body[1024], *to = put_text(body, "MQTT");
    *to++ = 4; /* the level that belongs to 3.1.1 */
    *to++ = (uint8_t)(2 | (q->user[0] ? 0x80 : 0) | (q->password[0] ? 0x40 : 0) |
                      (q->will_topic[0] ? 4 | q->will_quality << 3 | q->will_stays << 5 : 0));
    to = put_short(to, q->keepalive);
    to = put_text(to, q->id);
    if (q->will_topic[0]) {
        to = put_text(to, q->will_topic);
        to = put_text(to, q->will);
    }
    if (q->user[0])
        to = put_text(to, q->user);
    if (q->password[0])
        to = put_text(to, q->password);
    q->line = GREETS;
    m->got = 0;
    mqtt_say(p, m, CONNECT << 4, body, to);
}

static void mqtt_subscribe(nh_part *p, modem *m, const char *topic, uint8_t quality) {
    uint8_t body[256], *to = put_short(body, ++m->mqtt.number);
    to = put_text(to, topic);
    *to++ = quality;
    mqtt_say(p, m, SUBSCRIBE << 4 | 2, body, to);
}

static void mqtt_publish(nh_part *p, modem *m, const uint8_t *data, size_t length) {
    mqtt_client *q = &m->mqtt;
    static_assert(MQTT_LONGEST + 256 < NH_NET_BYTES, "a packet of MQTT in one of the network");
    uint8_t body[MQTT_LONGEST + 256], *to = put_text(body, q->topic);
    if (q->quality)
        to = put_short(to, ++q->number);
    memcpy(to, data, length);
    mqtt_say(p, m, (uint8_t)(PUBLISH << 4 | q->quality << 1 | q->stays), body, to + length);
    q->awaits = PUBACK;
    m->doing = MQTT_WAITING;
    if (!q->quality)
        mqtt_done(p, m, true);
}

/* --------------------------------------------------------- what comes back */

static void mqtt_welcome(nh_part *p, modem *m) {
    mqtt_client *q = &m->mqtt;
    q->line = TALKS;
    q->gives_up = NH_NEVER;
    q->unanswered = false;
    say(p, m, "+MQTTCONNECTED:0,1,\"%s\",\"%d\",\"\",%d\r\n", q->host, q->port, q->reconnect);
    mqtt_done(p, m, true);
    for (int i = 0; i < q->topics; i++)
        mqtt_subscribe(p, m, q->subscribed[i].topic, q->subscribed[i].quality);
}

static void mqtt_message(nh_part *p, modem *m, uint8_t first, const uint8_t *body, size_t n) {
    size_t topic = n < 2 ? n : (size_t)(body[0] << 8 | body[1]), quality = first >> 1 & 3, at = 2 + topic;
    if (at + (quality ? 2 : 0) > n || topic > 128 || quality > 1) {
        nh_fault(p, "the broker sends a message that is broken, of quality 2 or of a topic above 128 bytes");
        return;
    }
    if (quality) {
        mqtt_say(p, m, PUBACK << 4, body + at, body + at + 2);
        at += 2;
    }
    say(p, m, "+MQTTSUBRECV:0,\"%.*s\",%d,", (int)topic, (const char *)body + 2, (int)(n - at));
    put(p, m, body + at, n - at);
    say(p, m, "\r\n");
}

static void mqtt_packet(nh_part *p, modem *m, uint8_t first, const uint8_t *body, size_t n) {
    mqtt_client *q = &m->mqtt;
    int kind = first >> 4;
    bool ours = n >= 2 && (body[0] << 8 | body[1]) == q->number;
    if (q->line == GREETS && kind == CONNACK && n == 2) {
        if (body[1])
            mqtt_over(p, m, body[1]);
        else
            mqtt_welcome(p, m);
    } else if (q->line == TALKS && kind == PUBLISH) {
        mqtt_message(p, m, first, body, n);
    } else if (q->line == TALKS && kind == PINGRESP) {
        q->unanswered = false;
    } else if (q->line == TALKS && (kind == PUBACK || kind == SUBACK)) {
        /* One for a topic of before, subscribed again by the firmware itself, interests nobody. */
        if (m->doing != MQTT_WAITING || q->awaits != kind || !ours)
            return;
        bool fine = kind == PUBACK || (n == 3 && body[2] < 3);
        if (kind == SUBACK && fine && q->topics < MQTT_TOPICS) {
            strcpy(q->subscribed[q->topics].topic, q->topic);
            q->subscribed[q->topics++].quality = q->quality;
        }
        mqtt_done(p, m, fine);
    } else {
        nh_note(p, "the broker sends a packet of kind %d that nobody expects, so the connection ends", kind);
        mqtt_cut(p, m);
    }
}

/* What has come so far lies in m->window. */
static void mqtt_read(nh_part *p, modem *m) {
    while (m->got >= 2 && (m->mqtt.line == GREETS || m->mqtt.line == TALKS)) {
        size_t n = 0, at = 1, by = 1;
        do {
            if (at == m->got)
                return;
            n += (m->window[at] & 127) * by;
            by *= 128;
        } while (m->window[at++] & 128 && at < 5);
        if (at + n > MQTT_WHOLE) {
            nh_fault(p,
                     "a message of %u bytes: the firmware hands more than %d out in pieces, which this does not model",
                     (unsigned)n, MQTT_WHOLE);
            mqtt_cut(p, m);
            return;
        }
        if (at + n > m->got)
            return;
        uint8_t whole[MQTT_WHOLE];
        memcpy(whole, m->window, at + n);
        take(m, (uint16_t)(at + n));
        mqtt_packet(p, m, whole[0], whole + at, n);
    }
}

/* ------------------------------------------------------------------- time */

static nh_time mqtt_next(const modem *m) {
    const mqtt_client *q = &m->mqtt;
    nh_time t = q->line == TALKS ? q->pings : NH_NEVER;
    const nh_time all[] = {q->retries, q->gives_up,
                           m->doing == MQTT_CONNECTING || m->doing == MQTT_WAITING ? m->gives_up : NH_NEVER};
    for (size_t i = 0; i < sizeof all / sizeof *all; i++)
        t = all[i] < t ? all[i] : t;
    return t;
}

static void mqtt_wake(nh_part *p, modem *m) {
    mqtt_client *q = &m->mqtt;
    nh_time now = nh_now(p);
    if (m->doing == MQTT_CONNECTING && m->gives_up <= now)
        mqtt_cut(p, m);
    if (m->doing == MQTT_WAITING && m->gives_up <= now)
        mqtt_done(p, m, false);
    if (q->gives_up <= now)
        mqtt_cut(p, m);
    if (q->line == TALKS && q->pings <= now) {
        /* esp-mqtt: nothing has come back since the last one, half of the time ago. */
        if (q->unanswered) {
            mqtt_cut(p, m);
        } else {
            q->unanswered = true;
            mqtt_say(p, m, PINGREQ << 4, m->window, m->window);
        }
    }
    if (q->retries <= now) {
        if (m->wifi == JOINED)
            mqtt_seek(p, m);
        else
            q->retries = now + MQTT_AGAIN;
    }
}

/* --------------------------------------------------------------- commands */

static bool mqtt_link(const args *a) {
    return whole(a, 0, 0, 0, -1) == 0;
}

/* The patience for a command, from argument `i` on. False: it is no such number. */
static bool mqtt_patience(nh_part *p, modem *m, const args *a, int i) {
    long long ms = whole(a, i, 3000, 60000, 15000);
    m->gives_up = nh_now(p) + (ms < 0 ? 0 : ms) * NH_MS;
    return ms >= 0;
}

static bool mqtt_user(nh_part *p, modem *m, const args *a) {
    mqtt_client *q = &m->mqtt;
    long long scheme = whole(a, 1, 1, 10, -1);
    if (q->phase != NO_CLIENT || a->count != 8 || !mqtt_link(a) || scheme < 0 || !is_text(a, 2, 256) ||
        !is_text(a, 3, 64) || !is_text(a, 4, 64) || whole(a, 5, 0, 0, -1) || whole(a, 6, 0, 0, -1) ||
        !is_text(a, 7, 32))
        return false;
    if (scheme != 1) {
        nh_fault(p, "AT+MQTTUSERCFG with scheme %lld: this model knows MQTT over TCP only, which is 1", scheme);
        return false;
    }
    if (!a->text[2][0]) {
        nh_fault(p, "AT+MQTTUSERCFG without a client ID: nobody says what the firmware does then");
        return false;
    }
    strcpy(q->id, a->text[2]);
    strcpy(q->user, a->text[3]);
    strcpy(q->password, a->text[4]);
    q->keepalive = 120;
    q->phase = KNOWS_USER;
    good(p, m);
    return true;
}

static bool mqtt_connection(nh_part *p, modem *m, const args *a) {
    mqtt_client *q = &m->mqtt;
    long long keepalive = whole(a, 1, 0, 7200, -1), keeps = whole(a, 2, 0, 1, -1), quality = whole(a, 5, 0, 2, -1),
              stays = whole(a, 6, 0, 1, -1);
    if (q->phase != KNOWS_USER || a->count != 7 || !mqtt_link(a) || keepalive < 0 || keeps < 0 || !is_text(a, 3, 128) ||
        !is_text(a, 4, 128) || quality < 0 || stays < 0)
        return false;
    if (keeps || quality > 1) {
        nh_fault(p, "AT+MQTTCONNCFG with a session that is kept or quality 2: this model has neither");
        return false;
    }
    q->keepalive = keepalive ? (uint16_t)keepalive : 120;
    strcpy(q->will_topic, a->text[3]);
    strcpy(q->will, a->text[4]);
    q->will_quality = (uint8_t)quality;
    q->will_stays = stays;
    good(p, m);
    return true;
}

static bool mqtt_connect(nh_part *p, modem *m, const args *a) {
    mqtt_client *q = &m->mqtt;
    long long port = whole(a, 2, 1, 65535, -1), again = whole(a, 3, 0, 1, -1);
    if (q->phase != KNOWS_USER || !mqtt_link(a) || !is_text(a, 1, 64) || !a->text[1][0] || port < 0 || again < 0 ||
        a->count > 5 || !mqtt_patience(p, m, a, 4) || m->wifi != JOINED)
        return false;
    if (m->open || m->serves || m->ended) {
        nh_fault(p,
                 "AT+MQTTCONN while a connection of AT+CIPSTART or AT+CIPSERVER is there: this model has one for both");
        return false;
    }
    strcpy(q->host, a->text[1]);
    q->port = (uint16_t)port;
    q->reconnect = again;
    q->phase = HAS_CONNECTED;
    m->doing = MQTT_CONNECTING;
    mqtt_seek(p, m);
    return true;
}

/* Topic, quality and patience; `i`: where the quality stands */
static bool mqtt_topic(nh_part *p, modem *m, const args *a, int i, int patience) {
    mqtt_client *q = &m->mqtt;
    long long quality = whole(a, i, 0, 2, -1);
    if (q->line != TALKS || !mqtt_link(a) || !is_text(a, 1, 128) || !a->text[1][0] || quality < 0 ||
        a->count > patience + 1 || !mqtt_patience(p, m, a, patience))
        return false;
    if (quality == 2) {
        nh_fault(p, "quality 2 of MQTT: this model knows 0 and 1");
        return false;
    }
    strcpy(q->topic, a->text[1]);
    q->quality = (uint8_t)quality;
    return true;
}

static bool mqtt_says(nh_part *p, modem *m, const args *a) {
    long long stays = whole(a, 4, 0, 1, -1);
    if (stays < 0 || a->count < 3 || !a->quoted[2] || !mqtt_topic(p, m, a, 3, 5))
        return false;
    m->mqtt.stays = stays;
    mqtt_publish(p, m, (const uint8_t *)a->text[2], strlen(a->text[2]));
    return true;
}

static bool mqtt_says_raw(nh_part *p, modem *m, const args *a) {
    long long count = whole(a, 2, 1, 0x7fffffff, -1), stays = whole(a, 4, 0, 1, -1);
    if (count < 0 || stays < 0 || !mqtt_topic(p, m, a, 3, 5))
        return false;
    if (count > MQTT_LONGEST) {
        nh_fault(p, "AT+MQTTPUBRAW of %lld bytes: this model takes %d", count, MQTT_LONGEST);
        return false;
    }
    m->mqtt.stays = stays;
    m->mqtt.raw = true;
    m->mqtt.patience = m->gives_up - nh_now(p);
    m->doing = COLLECTING;
    m->wanted = (uint16_t)count;
    m->collected = 0;
    good(p, m);
    say(p, m, "\r\n>");
    return true;
}

/* The bytes that AT+MQTTPUBRAW has asked for are there. */
static void mqtt_collected(nh_part *p, modem *m) {
    m->gives_up = nh_now(p) + m->mqtt.patience;
    m->doing = MQTT_WAITING;
    if (m->mqtt.line == TALKS)
        mqtt_publish(p, m, m->data, m->collected);
    else
        mqtt_done(p, m, false);
}

static bool mqtt_hears(nh_part *p, modem *m, const args *a) {
    if (!mqtt_topic(p, m, a, 2, 3))
        return false;
    mqtt_subscribe(p, m, m->mqtt.topic, m->mqtt.quality);
    m->mqtt.awaits = SUBACK;
    m->doing = MQTT_WAITING;
    return true;
}

static bool mqtt_clean(nh_part *p, modem *m, const args *a) {
    mqtt_client *q = &m->mqtt;
    if (q->phase == NO_CLIENT || !mqtt_link(a) || a->count != 1)
        return false;
    if (q->line == TALKS)
        mqtt_say(p, m, DISCONNECT << 4, m->window, m->window);
    if (q->line != CUT) {
        tell(p, m, NH_NET_CLOSE);
        m->got = 0;
        m->owes = false;
    }
    *q =
        (mqtt_client){.pings = NH_NEVER, .retries = NH_NEVER, .gives_up = NH_NEVER, .clean = nh_now(p) + MQTT_CLEANING};
    good(p, m);
    return true;
}

/* False: it is none of these. `fine`: it did not end in ERROR. */
static bool mqtt_command(nh_part *p, modem *m, const char *name, const args *a, bool *fine) {
    static const struct {
        const char *name;
        bool (*does)(nh_part *p, modem *m, const args *a);
    } all[] = {{"MQTTUSERCFG", mqtt_user}, {"MQTTCONNCFG", mqtt_connection}, {"MQTTCONN", mqtt_connect},
               {"MQTTPUB", mqtt_says},     {"MQTTPUBRAW", mqtt_says_raw},    {"MQTTSUB", mqtt_hears},
               {"MQTTCLEAN", mqtt_clean}};
    for (size_t i = 0; i < sizeof all / sizeof *all; i++)
        if (!strcmp(name, all[i].name)) {
            *fine = nh_now(p) >= m->mqtt.clean && all[i].does(p, m, a);
            return true;
        }
    return false;
}
