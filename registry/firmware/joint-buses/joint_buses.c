#include "joint_buses.h"
#include <stddef.h>

/* The frames of a beat leave long before the next one. Those that stay twice have nobody to acknowledge them. */
enum { STUCK = 2 };

bool joint_buses_init(joint_buses *b, const joint_group_config *config, int buses) {
    if (buses < 1 || buses > JOINT_BUSES_MOST)
        return false;
    b->buses = buses;
    b->number = 0;
    b->beats = 0;
    for (int i = 0; i < buses; i++) {
        joint_group_config c = config[i];
        c.by_beat = true;
        if (c.period_s != config[0].period_s || !joint_group_init(&b->bus[i].group, &c))
            return false;
        b->bus[i].frames = b->bus[i].sent = b->bus[i].late = 0;
        b->bus[i].good = 0;
    }
    return true;
}

/* What has not left by now is not true any more. */
void joint_buses_beat(joint_buses *b) {
    for (int i = 0; i < b->buses; i++) {
        joint_bus *bus = &b->bus[i];
        bus->late = bus->sent == bus->frames ? 0 : (uint8_t)(bus->late < STUCK ? bus->late + 1 : 1);
        joint_can_put_beat(&bus->out[0], bus->group.counter);
        bus->frames = 1;
        bus->sent = 0;
    }
}

static bool all_answered(const joint_group *g) {
    for (int i = 0; i < g->joints; i++)
        if (g->config.member[i].node != 0 && !g->absent[i] && g->unheard[i] != 0)
            return false;
    return true;
}

uint32_t joint_buses_tick(joint_buses *b, uint8_t number) {
    uint32_t stopped = 0;
    b->number = number;
    b->beats++;
    for (int i = 0; i < b->buses; i++) {
        joint_bus *bus = &b->bus[i];
        const bool was_on = bus->group.state == JOINT_GROUP_ON;
        /* The answers of the beat before. */
        if (all_answered(&bus->group))
            bus->good = b->beats - 1;
        bus->frames = (uint8_t)(1 + joint_group_tick(&bus->group, bus->out + 1));
        if (was_on && bus->group.state != JOINT_GROUP_ON)
            stopped |= 1u << i;
    }
    return stopped;
}

const joint_can_frame *joint_buses_next(const joint_buses *b, int bus) {
    const joint_bus *at = &b->bus[bus];
    return at->sent < at->frames ? &at->out[at->sent] : NULL;
}

void joint_buses_sent(joint_buses *b, int bus) {
    b->bus[bus].sent++;
}

bool joint_buses_stuck(const joint_buses *b, int bus) {
    return b->bus[bus].late >= STUCK;
}

void joint_buses_hear(joint_buses *b, int bus, const joint_can_frame *in) {
    joint_group_hear(&b->bus[bus].group, in);
}

bool joint_buses_dead(const joint_buses *b, int bus) {
    const joint_group *g = &b->bus[bus].group;
    bool any = false;
    for (int i = 0; i < g->joints; i++) {
        if (g->config.member[i].node == 0 || g->absent[i])
            continue;
        if (g->unheard[i] < g->config.missing)
            return false;
        any = true;
    }
    return any;
}

bool joint_buses_think(joint_buses *b) {
    for (int i = 0; i < b->buses; i++)
        if (joint_group_think(&b->bus[i].group))
            return true;
    return false;
}

uint32_t joint_buses_go(joint_buses *b, const float to[][JOINT_GROUP_MOST], float least, uint8_t number) {
    const uint8_t ahead = (uint8_t)(number - b->number);
    uint32_t which = 0;
    for (int i = 0; i < b->buses; i++)
        if (joint_group_go_at(&b->bus[i].group, to[i], least, ahead ? ahead : 256))
            which |= 1u << i;
    return which;
}
