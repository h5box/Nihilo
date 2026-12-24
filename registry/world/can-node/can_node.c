/* A CAN node that writes and reads frames as text, see package.nhl. */
#include "nh_model.h"
#include <stdio.h>
#include <string.h>

typedef struct node {
    char line[2 * 64 + 16];
    uint16_t used;
    bool long_line;
} node;

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}

static int digit(char c) {
    return c >= '0' && c <= '9'   ? c - '0'
           : c >= 'A' && c <= 'F' ? c - 'A' + 10
           : c >= 'a' && c <= 'f' ? c - 'a' + 10
                                  : -1;
}

static nh_msg rates(nh_part *p) {
    double fast = nh_param(p, PARAM_FAST);
    nh_msg m = {.bit_ps = (uint32_t)(1e12 / nh_param(p, PARAM_RATE) + 0.5)};
    m.fast_ps = fast > 0 ? (uint32_t)(1e12 / fast + 0.5) : 0;
    return m;
}

static bool is_length(int n, bool fd) {
    return n <= 8 || (fd && (n == 12 || n == 16 || n == 20 || n == 24 || n == 32 || n == 48 || n == 64));
}

/* False if this is no frame, or none that this node can send. */
static bool read_frame(const char *s, nh_msg *m) {
    int digits = 0;
    while (digit(*s) >= 0 && digits < 8) {
        m->id = m->id << 4 | (uint32_t)digit(*s++);
        digits++;
    }
    if ((digits != 3 && digits != 8) || *s++ != '#')
        return false;
    if (m->id > (digits == 3 ? 0x7ffu : 0x1fffffffu))
        return false;
    m->flags = digits == 8 ? NH_EXTENDED : 0;
    bool fd = *s == '#';
    if (fd) {
        int flags = digit(s[1]);
        if (flags < 0 || flags > 1 || !m->fast_ps)
            return false;
        m->flags |= NH_FD;
        s += 2;
        if (!flags)
            m->fast_ps = 0;
    } else {
        m->fast_ps = 0;
        if (*s == 'R') {
            m->flags |= NH_REMOTE;
            m->length = s[1] ? (uint8_t)digit(s[1]) : 0;
            return m->length <= 8 && (!s[1] || !s[2]);
        }
    }
    int n = 0;
    for (; s[0]; s += 2) {
        if (digit(s[0]) < 0 || digit(s[1]) < 0 || n == 64)
            return false;
        m->data[n++] = (uint8_t)(digit(s[0]) << 4 | digit(s[1]));
    }
    m->length = (uint8_t)n;
    return is_length(n, fd);
}

static void power(nh_part *p, void *state, bool on) {
    memset(state, 0, sizeof(node));
    if (!on)
        return;
#ifdef PIN_TX
    nh_drive(p, PIN_TX, NH_HIGH);
#endif
    nh_msg as = rates(p);
    as.flags = as.fast_ps ? NH_FD : 0;
    nh_listen(p, PORT_BUS, &as);
#ifdef PORT_WIRES
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 0, true);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 0, true);
#endif
}

static void typed(nh_part *p, void *state, uint8_t byte) {
    node *n = state;
    if (byte != '\n' && byte != '\r') {
        if (n->used < sizeof n->line - 1)
            n->line[n->used++] = (char)byte;
        else
            n->long_line = true;
        return;
    }
    if (!n->used)
        return;
    n->line[n->used] = 0;
    nh_msg m = rates(p);
    bool good = !n->long_line && read_frame(n->line, &m);
    n->used = 0;
    n->long_line = false;
    if (!good)
        nh_fault(p, "\"%.40s\" is no frame that this node can send", n->line);
    else if (!nh_can_send(p, PORT_BUS))
        nh_fault(p, "\"%.40s\" comes too early: two frames are still waiting", n->line);
    else
        nh_send(p, PORT_BUS, &m);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)state, (void)port;
    if (!good)
        say(p, m->flags & NH_BAD ? "error\n" : "alone\n");
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)state, (void)port;
    char text[2 * 64 + 48];
    size_t n = 0;
    if (m->flags & NH_BAD) {
        n += (size_t)snprintf(text, sizeof text, "error");
    } else {
        n += (size_t)snprintf(text, sizeof text, m->flags & NH_EXTENDED ? "%08X#" : "%03X#", (unsigned)m->id);
        if (m->flags & NH_REMOTE)
            n += (size_t)snprintf(text + n, sizeof text - n, "R%d", m->length);
        else if (m->flags & NH_FD)
            n += (size_t)snprintf(text + n, sizeof text - n, "#%d", m->fast_ps != 0);
        for (int i = 0; i < m->length && !(m->flags & NH_REMOTE); i++)
            n += (size_t)snprintf(text + n, sizeof text - n, "%02X", m->data[i]);
    }
    if (nh_param(p, PARAM_STAMP) > 0)
        n += (size_t)snprintf(text + n, sizeof text - n, " @%.0f", (double)(nh_now(p) % NH_MS) / NH_NS);
    snprintf(text + n, sizeof text - n, "\n");
    say(p, text);
}

const nh_model can_node = {
    .name = "can node",
    .state_size = sizeof(node),
    .power = power,
    .console = typed,
    .sent = sent,
    .heard = heard,
};
