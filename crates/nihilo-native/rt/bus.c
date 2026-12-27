/* bus.c - I2C targets, bit by bit.
 *
 * SDA is sampled when SCL rises. What a byte means is decided when SCL falls
 * after its last bit, and what the target puts on SDA for the time until the
 * next fall appears there after the hold time. START and STOP count whenever
 * they come, in the middle of a byte as well. */
#include "core.h"

#include <stdio.h>
#include <string.h>

#define HOLD (100 * NH_NS)

static const nh_model *model_of(int port) {
    return nh_parts[nh_ports[port].part].model;
}

/* Lets the target act on SDA once the hold time is over. An alarm is set as long as
 * `low` and `next_low` differ. */
static void pull_later(nh_device *d, int port, nh_bus *b, bool low) {
    if (low != b->low || low != b->next_low) {
        b->next_low = low;
        nh_bus_alarm(d, port, low != b->low ? d->now + HOLD : NH_NEVER);
    }
}

void nh_bus_hold_over(nh_device *d, int port) {
    nh_bus *b = nh_bus_at(d, port);
    b->low = b->next_low;
    nh_put(d, nh_ports[port].sda, b->low ? NH_LOW : NH_Z);
}

/* ------------------------------------------------------------ the model */

/* Everything a callback needs. */
typedef struct talk {
    const nh_model *m;
    nh_part *p;
    void *state;
    int part, port;
} talk;

static talk begin_talk(nh_device *d, int port, nh_saw what, int detail) {
    static const char *const names[] = {"i2c_start()", "i2c_write()", "i2c_read()", "i2c_stop()"};
    int part = nh_ports[port].part;
    nh_saw_it(d, NH_CIRCUIT, what, part, detail);
    nh_enter(part, what == NH_SAW_GENERAL ? "i2c_general()" : names[what - NH_SAW_START]);
    return (talk){model_of(port), nh_part_at(d, part), nh_state_at(d, part), part, nh_ports[port].port};
}

static bool ask_start(nh_device *d, int port, bool read) {
    talk t = begin_talk(d, port, NH_SAW_START, read);
    bool yes = t.m->i2c_start && t.m->i2c_start(t.p, t.state, t.port, read);
    nh_core_settle(d, t.part);
    return yes;
}

static bool ask_write(nh_device *d, int port, uint8_t byte) {
    talk t = begin_talk(d, port, NH_SAW_WRITE, byte);
    bool yes = t.m->i2c_write && t.m->i2c_write(t.p, t.state, t.port, byte);
    nh_core_settle(d, t.part);
    return yes;
}

static bool ask_general(nh_device *d, int port, uint8_t byte) {
    talk t = begin_talk(d, port, NH_SAW_GENERAL, byte);
    bool yes = t.m->i2c_general(t.p, t.state, t.port, byte);
    nh_core_settle(d, t.part);
    return yes;
}

/* At an address that is not that of its port. */
static bool answers_too(nh_device *d, int port, uint8_t address) {
    const nh_model *m = model_of(port);
    int part = nh_ports[port].part;
    return m->i2c_also && m->i2c_also(nh_part_at(d, part), nh_state_at(d, part), nh_ports[port].port, address);
}

static uint8_t ask_read(nh_device *d, int port) {
    talk t = begin_talk(d, port, NH_SAW_READ, 0);
    uint8_t byte = t.m->i2c_read ? t.m->i2c_read(t.p, t.state, t.port) : 0xff;
    nh_core_settle(d, t.part);
    return byte;
}

static void tell_stop(nh_device *d, int port) {
    talk t = begin_talk(d, port, NH_SAW_STOP, 0);
    if (t.m->i2c_stop) {
        t.m->i2c_stop(t.p, t.state, t.port);
    }
    nh_core_settle(d, t.part);
}

/* ------------------------------------------------------------- the wires */

static void check_speed(nh_device *d, int port) {
    static const char format[] = "SCL runs at %.0f kHz; this part takes no more than %.0f kHz";
    const nh_port_info *info = &nh_ports[port];
    double period = (double)nh_bus_at(d, port)->shortest * 1e-12;
    if (info->max_hertz > 0 && period < 0.95 / info->max_hertz && nh_first_time(d, info->part, format)) {
        char text[120];
        snprintf(text, sizeof text, format, 1e-3 / period, info->max_hertz * 1e-3);
        nh_write_line(d, d->now, info->part, true, text, strlen(text));
    }
}

static void begin_byte(nh_bus *b, nh_bus_phase phase) {
    b->phase = phase;
    b->bits = 0;
    b->byte = 0;
}

static void started(nh_device *d, int port, nh_bus *b) {
    begin_byte(b, NH_BUS_ADDRESS);
    b->addressed = b->general = false;
    b->rise = 0;
    b->period = b->shortest = NH_NEVER;
    pull_later(d, port, b, b->low);
}

static void stopped(nh_device *d, int port, nh_bus *b) {
    bool addressed = b->addressed;
    begin_byte(b, NH_BUS_IDLE);
    b->addressed = b->general = false;
    pull_later(d, port, b, false);
    if (addressed) {
        tell_stop(d, port);
    }
}

static void clock_rises(nh_device *d, int port, nh_bus *b) {
    b->scl = true;
    if (b->phase == NH_BUS_IDLE) {
        return;
    }
    nh_time now = d->now;
    bool faster = false;
    if (b->rise) {
        /* One short period may be a wire that trembles while a supply comes back. */
        nh_time period = now - b->rise, longer = period > b->period ? period : b->period;
        faster = longer < b->shortest;
        b->period = period;
        b->shortest = faster ? longer : b->shortest;
    }
    b->rise = now;
    if (b->bits < 8) {
        b->byte = b->phase == NH_BUS_READ ? b->byte : (uint8_t)(b->byte << 1 | b->sda);
    } else if (b->phase == NH_BUS_READ) {
        b->agreed = !b->sda;
    }
    b->bits++;
    if (faster && (b->addressed || b->general)) {
        check_speed(d, port);
    }
}

/* Eight bits are complete; true to acknowledge them. When it was the target that
 * sent them, that is up to the controller. */
static bool received(nh_device *d, int port, nh_bus *b) {
    uint8_t byte = b->byte;
    if (b->phase == NH_BUS_WRITE) {
        return b->general ? ask_general(d, port, byte) : ask_write(d, port, byte);
    }
    if (b->phase == NH_BUS_ADDRESS && !byte && model_of(port)->i2c_general) {
        check_speed(d, port);
        return b->general = true;
    }
    if (b->phase == NH_BUS_READ || !(byte >> 1) ||
        (byte >> 1 != nh_ports[port].address && !answers_too(d, port, byte >> 1))) {
        return false;
    }
    check_speed(d, port);
    b->addressed = ask_start(d, port, byte & 1);
    return b->addressed;
}

/* The bit for the acknowledge is over. Without one the target waits for the next
 * START, or for the STOP that it is told if it was addressed. */
static void next_byte(nh_device *d, int port, nh_bus *b) {
    bool reads = b->phase == NH_BUS_READ || (b->phase == NH_BUS_ADDRESS && b->byte & 1);
    if (!b->agreed) {
        begin_byte(b, NH_BUS_IDLE);
    } else {
        begin_byte(b, reads ? NH_BUS_READ : NH_BUS_WRITE);
        if (reads) {
            b->byte = ask_read(d, port);
        }
    }
}

static void clock_falls(nh_device *d, int port, nh_bus *b) {
    bool low = false;
    b->scl = false;
    if (b->bits == 8) {
        b->agreed = low = received(d, port, b);
    } else if (b->bits == 9) {
        next_byte(d, port, b);
    }
    if (b->phase == NH_BUS_READ && b->bits < 8) {
        low = !(b->byte & 0x80 >> b->bits);
    }
    pull_later(d, port, b, low);
}

/* SDA has changed while SCL is high. */
static void framed(nh_device *d, int port, nh_bus *b, bool high) {
    b->sda = high;
    if (high) {
        stopped(d, port, b);
    } else {
        started(d, port, b);
    }
}

void nh_bus_hears(nh_device *d, nh_bus *b, int port, bool clock, bool high) {
    if (!clock) {
        framed(d, port, b, high);
    } else if (high) {
        clock_rises(d, port, b);
    } else {
        clock_falls(d, port, b);
    }
}

void nh_bus_edge(nh_device *d, int port, int pin, bool high) {
    nh_bus *b = nh_bus_at(d, port);
    if (pin == nh_ports[port].scl && !nh_bus_notes(b, true, high)) {
        nh_bus_hears(d, b, port, true, high);
    }
    if (pin == nh_ports[port].sda && !nh_bus_notes(b, false, high)) {
        nh_bus_hears(d, b, port, false, high);
    }
}
