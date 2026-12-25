#include "bus.h"

#include <stdio.h>
#include <string.h>

enum { TARGET = 7, LINES = 2 };

static struct {
    int pin[LINES];
    nh_time rise[LINES];
    uint32_t pulled[LINES]; /* a bit for each device outside */
    bool low[LINES], rising[LINES];
    uint64_t number[LINES]; /* of the last rise that began */
} bus;

bus_target target;

/* ----------------------------------------------------------------- wires */

static void wires(void);

static void risen(void *arg) {
    int line = (int)((uintptr_t)arg & 1);
    if (!bus.rising[line] || bus.number[line] != (uintptr_t)arg >> 1)
        return;
    bus.rising[line] = bus.low[line] = false;
    bench_wire(b, bus.pin[line], NH_Z);
    wires();
}

/* Follows what the chip and the others do to the lines. */
static void wires(void) {
    for (int line = 0; line < LINES; line++) {
        bool held = bus.pulled[line] || bench_drives(b, bus.pin[line]) == NH_LOW;
        CHECK(bench_drives(b, bus.pin[line]) != NH_HIGH); /* nobody drives it high */
        if (held) {
            bool fell = !bus.low[line];
            bus.rising[line] = false;
            bus.low[line] = true;
            if (fell) {
                bench_wire(b, bus.pin[line], NH_LOW);
                line = -1; /* the chip may have answered at once */
            }
        } else if (bus.low[line] && !bus.rising[line]) {
            bus.rising[line] = true;
            at(bench_now(b) + bus.rise[line], risen, (void *)((uintptr_t)++bus.number[line] << 1 | (uintptr_t)line));
        }
    }
}

void bus_pull(int device, int line, bool low) {
    if (low)
        bus.pulled[line] |= 1u << device;
    else
        bus.pulled[line] &= ~(1u << device);
    wires();
}

bool bus_level(int line) {
    return bench_level(b, bus.pin[line]);
}

/* ---------------------------------------------------------------- target */

static struct {
    enum { SLEEPS, ADDRESSED, TAKES, GIVES } state;
    int bit;
    uint32_t shift;
    bool ack;
} t;

static void target_scl(void *low) {
    bus_pull(TARGET, BUS_SCL, low != NULL);
}
static void target_sda(void *low) {
    if (!target.gone)
        bus_pull(TARGET, BUS_SDA, low != NULL);
}

static void move_sda(bool low) {
    at(bench_now(b) + target.delay, target_sda, low ? &t : NULL);
}

static void byte_over(void) {
    if (t.state == ADDRESSED) {
        t.state = t.shift & 1 ? GIVES : TAKES;
    } else {
        if (t.state == TAKES)
            target.taken[target.count & 255] = (uint8_t)t.shift;
        target.count++;
    }
    if (!t.ack)
        t.state = SLEEPS;
    t.bit = 0;
    if (target.stretch && t.state != SLEEPS) {
        bus_pull(TARGET, BUS_SCL, true);
        at(bench_now(b) + target.stretch, target_scl, NULL);
    }
}

static bool gives_bit(void) {
    return target.gives[target.count & 255] >> (7 - t.bit) & 1;
}

static void target_scl_moves(bool high) {
    if (high) {
        if (t.bit < 8 && t.state != GIVES)
            t.shift = (t.shift << 1 | bus_level(BUS_SDA)) & 0xff;
        if (t.bit == 8 && t.state == GIVES)
            t.ack = !bus_level(BUS_SDA);
        t.bit++;
        return;
    }
    if (t.bit == 9)
        byte_over();
    if (t.state == SLEEPS) {
        move_sda(false);
    } else if (t.bit < 8) {
        move_sda(t.state == GIVES && !gives_bit());
    } else if (t.state != GIVES) {
        bool refuses = target.accepts >= 0 && target.count >= target.accepts;
        t.ack = t.state == ADDRESSED ? t.shift >> 1 == target.address : !refuses;
        move_sda(t.ack);
    } else {
        move_sda(false);
    }
}

static void target_moves(int pin, bool high) {
    if (target.gone)
        return;
    if (pin == bus.pin[BUS_SDA] && bus_level(BUS_SCL)) {
        t.state = high ? SLEEPS : ADDRESSED;
        target.count = high ? target.count : 0;
        t.bit = high ? 0 : -1; /* the fall of SCL that ends the START is no bit */
        t.shift = 0;
    } else if (pin == bus.pin[BUS_SCL] && t.state != SLEEPS) {
        if (!high && t.bit == -1)
            t.bit = 0;
        else if (t.bit >= 0)
            target_scl_moves(high);
    } else if (pin == bus.pin[BUS_SCL] && !high) {
        move_sda(false);
    }
}

void bus_target_at(uint8_t address) {
    target = (bus_target){.address = address, .accepts = -1, .delay = 300 * NH_NS};
    memset(&t, 0, sizeof t);
}

void bus_connect(int scl, int sda, nh_time rise_time) {
    memset(&bus, 0, sizeof bus);
    bus.pin[BUS_SCL] = scl;
    bus.pin[BUS_SDA] = sda;
    bus.rise[BUS_SCL] = bus.rise[BUS_SDA] = rise_time;
    bench_pull_up(b, sda); /* in this order it is no STOP */
    bench_pull_up(b, scl);
    rig_wires(wires);
    target.gone = true;
    watch(target_moves);
    run_for(NH_US);
}

void bus_rises(int line, nh_time rise) {
    bus.rise[line] = rise;
}

/* ------------------------------------------------------------ instrument */

typedef struct seen {
    nh_time at;
    int line;
    bool high;
} seen;

/* The changes of both lines since `from`, and their levels before. */
static int changes(nh_time from, seen *list, int room, bool level[LINES]) {
    const bench_edge *edges;
    int all = bench_edges(b, &edges), n = 0;
    level[0] = level[1] = true;
    for (int i = 0; i < all; i++) {
        int line = edges[i].pin == bus.pin[BUS_SCL] ? BUS_SCL : edges[i].pin == bus.pin[BUS_SDA] ? BUS_SDA : -1;
        if (line < 0)
            continue;
        if (edges[i].at < from)
            level[line] = edges[i].high;
        else if (n < room)
            list[n++] = (seen){edges[i].at, line, edges[i].high};
    }
    return n;
}

enum { ROOM = 1 << 16 };
static seen list[ROOM];

const char *bus_text(nh_time from) {
    static char text[4096];
    bool level[LINES];
    int n = changes(from, list, ROOM, level), bit = -1;
    size_t used = 0;
    uint32_t byte = 0;
    text[0] = 0;
    for (int i = 0; i < n && used < sizeof text - 16; i++) {
        int line = list[i].line;
        level[line] = list[i].high;
        if (line == BUS_SDA && level[BUS_SCL]) {
            used += (size_t)snprintf(text + used, 16, "%s%s", used ? " " : "", list[i].high ? "P" : "S");
            bit = list[i].high ? -1 : 0;
            byte = 0;
        } else if (line == BUS_SCL && list[i].high && bit >= 0) {
            if (bit < 8)
                byte = byte << 1 | level[BUS_SDA];
            else
                used += (size_t)snprintf(text + used, 16, " %02x%c", byte & 0xff, level[BUS_SDA] ? '-' : '+');
            bit = bit == 8 ? 0 : bit + 1;
        }
    }
    return text;
}

void bus_saw(nh_time from, const char *want) {
    const char *seen = bus_text(from);
    if (!strcmp(seen, want))
        return;
    printf("on the bus: %s\n  expected: %s\n", seen, want);
    CHECK(!strcmp(seen, want));
}

static void shorter(double *least, nh_time from, nh_time to) {
    double ns = (double)(to - from) / NH_NS;
    if (from && ns < *least)
        *least = ns;
}

bus_times bus_measure(nh_time from) {
    bus_times m = {1e9, 1e9, 1e9, 1e9, 1e9, 1e9, 1e9, 1e9, 1e9};
    bool level[LINES];
    int n = changes(from, list, ROOM, level);
    nh_time rose = 0, fell = 0, fell_before = 0, moved = 0, started = 0, stopped = 0;
    for (int i = 0; i < n; i++) {
        nh_time now = list[i].at;
        bool high = list[i].high;
        level[list[i].line] = high;
        if (list[i].line == BUS_SCL && high) {
            shorter(&m.low, fell, now);
            shorter(&m.setup, moved, now);
            rose = now;
            moved = 0;
        } else if (list[i].line == BUS_SCL) {
            shorter(&m.high, rose, now);
            shorter(&m.start_hold, started, now);
            fell_before = fell;
            shorter(&m.period, fell_before, now);
            fell = now;
            started = moved = 0;
        } else if (!level[BUS_SCL]) {
            shorter(&m.hold, fell, now);
            moved = now;
        } else if (high) {
            shorter(&m.stop, rose, now);
            stopped = now;
            rose = fell = 0;
        } else {
            shorter(&m.start_setup, rose, now);
            shorter(&m.gap, stopped, now);
            started = now;
            stopped = rose = fell = 0;
        }
    }
    return m;
}

/* UM10204 table 10 */
void bus_check(nh_time from, int khz) {
    bool fast = khz == 400;
    bus_times m = bus_measure(from);
    double slack = 0.01; /* ns; times are whole picoseconds */
    CHECK(m.low + slack >= (fast ? 1300 : 4700));
    CHECK(m.high + slack >= (fast ? 600 : 4000));
    CHECK(m.period + slack >= (fast ? 2500 : 10000));
    CHECK(m.start_hold + slack >= (fast ? 600 : 4000));
    CHECK(m.start_setup + slack >= (fast ? 600 : 4700));
    CHECK(m.stop + slack >= (fast ? 600 : 4000));
    CHECK(m.gap + slack >= (fast ? 1300 : 4700));
    CHECK(m.setup + slack >= (fast ? 100 : 250));
}
