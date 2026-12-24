#include "joint_group.h"

#include "../foc/joint.h"

/* All frames of a joint that is asked to clear bear this tag. */
enum { TAG = 0x67 };

static bool above_0(float x) {
    return x > 0 && x < 1e9f;
}

static bool sound(const joint_group_config *c) {
    if (!above_0(c->period_s) || !above_0(c->patience_s) || c->missing == 0 || c->joints < 1 ||
        c->joints > JOINT_GROUP_MOST)
        return false;
    for (int i = 0; i < c->joints; i++) {
        const joint_group_member *m = &c->member[i];
        if (m->node > JOINT_CAN_NODES || !(m->low < m->high))
            return false;
        if (!above_0(m->limits.velocity) || !above_0(m->limits.acceleration) || !above_0(m->limits.jerk))
            return false;
        if (!above_0(m->astray))
            return false;
        if (m->node == 0)
            continue;
        if (!above_0(m->kp) || !above_0(m->kd) || !above_0(m->torque) || !(m->inertia >= 0))
            return false;
        for (int k = 0; k < i; k++)
            if (c->member[k].node == m->node)
                return false;
    }
    return true;
}

bool joint_group_init(joint_group *g, const joint_group_config *config) {
    if (!sound(config))
        return false;
    *g = (joint_group){.config = *config, .joints = config->joints};
    for (int i = 0; i < g->joints; i++)
        g->unheard[i] = config->missing;
    return true;
}

static bool heard(const joint_group *g, int i) {
    return g->unheard[i] < g->config.missing;
}

static bool within(const joint_group_member *m, float x) {
    return x >= m->low && x <= m->high;
}

bool joint_group_start(joint_group *g) {
    if (g->state != JOINT_GROUP_OFF)
        return false;
    for (int i = 0; i < g->joints; i++) {
        const joint_can_answer *a = &g->answer[i];
        if (g->clearing[i] || !heard(g, i) || !a->calibrated || !a->referenced || a->state != JOINT_OFF ||
            !within(&g->config.member[i], a->position))
            return false;
    }
    for (int i = 0; i < g->joints; i++) {
        g->idle[i] = 0;
        g->out[i] = false;
        g->now[i] = (motion_state){g->answer[i].position, 0, 0};
    }
    joint_group_rest(g);
    g->state = JOINT_GROUP_ON;
    g->held = true;
    g->silent = 0;
    return true;
}

void joint_group_alive(joint_group *g) {
    g->silent = 0;
}

bool joint_group_go(joint_group *g, const float *to) {
    joint_group_alive(g);
    if (g->state != JOINT_GROUP_ON)
        return false;
    motion_limits limits[JOINT_GROUP_MOST];
    for (int i = 0; i < g->joints; i++) {
        if (!within(&g->config.member[i], to[i]))
            return false;
        limits[i] = g->config.member[i].limits;
    }
    motion_together(g->way, g->now, to, limits, g->joints);
    g->ticks = 0;
    return true;
}

void joint_group_rest(joint_group *g) {
    for (int i = 0; i < g->joints; i++)
        motion_stop(&g->way[i], g->now[i], &g->config.member[i].limits);
    g->ticks = 0;
}

static void stop(joint_group *g, joint_group_reason reason, int who) {
    if (g->state != JOINT_GROUP_ON)
        return;
    g->state = JOINT_GROUP_STOPPED;
    g->reason = reason;
    g->who = who;
    /* It stays where it is instead of pressing on. */
    if (reason == JOINT_GROUP_ASTRAY)
        g->now[who] = (motion_state){g->answer[who].position, 0, 0};
    joint_group_rest(g);
}

void joint_group_release(joint_group *g) {
    g->held = false;
    if (g->state == JOINT_GROUP_ON)
        g->state = JOINT_GROUP_OFF;
}

void joint_group_drop(joint_group *g, joint_can_frame *out) {
    *out = (joint_can_frame){.id = JOINT_CAN_STOP};
    g->held = false;
    if (g->state != JOINT_GROUP_STOPPED)
        g->reason = JOINT_GROUP_DROPPED;
    g->state = JOINT_GROUP_STOPPED;
}

void joint_group_clear(joint_group *g) {
    g->held = false;
    g->state = JOINT_GROUP_OFF;
    g->reason = JOINT_GROUP_FINE;
    g->who = 0;
    for (int i = 0; i < g->joints; i++)
        g->clearing[i] = true;
}

bool joint_group_arrived(const joint_group *g) {
    const float seconds = (float)g->ticks * g->config.period_s;
    for (int i = 0; i < g->joints; i++)
        if (seconds < g->way[i].seconds)
            return false;
    return g->state == JOINT_GROUP_ON;
}

static void watch(joint_group *g) {
    for (int i = 0; i < g->joints && g->state == JOINT_GROUP_ON; i++) {
        const joint_can_answer *a = &g->answer[i];
        const float off = a->position - g->now[i].position, most = g->config.member[i].astray;
        if (!heard(g, i))
            stop(g, JOINT_GROUP_LOST, i);
        else if (a->state == JOINT_FAULT || g->idle[i] >= g->config.missing)
            stop(g, JOINT_GROUP_FAILED, i);
        else if (off > most || off < -most)
            stop(g, JOINT_GROUP_ASTRAY, i);
    }
    if ((float)g->silent * g->config.period_s >= g->config.patience_s)
        stop(g, JOINT_GROUP_SILENCE, 0);
}

int joint_group_tick(joint_group *g, joint_can_frame *out) {
    int frames = 0;
    if (g->state == JOINT_GROUP_ON) {
        g->silent++;
        watch(g);
    }
    if (g->ticks < UINT32_MAX)
        g->ticks++;
    g->counter = (g->counter + 1) & 15;
    for (int i = 0; i < g->joints; i++) {
        const joint_group_member *m = &g->config.member[i];
        joint_can_command c = {.kind = JOINT_CAN_OFF, .counter = g->counter};
        if (g->held) {
            g->now[i] = motion_at(&g->way[i], (float)g->ticks * g->config.period_s);
            if (g->idle[i] < UINT16_MAX)
                g->idle[i]++;
            /* At rest its last word counts, which another bus brings less often than every tick. */
            const bool lets_go = g->state == JOINT_GROUP_ON ? g->idle[i] > g->config.missing
                                 : m->node == 0             ? g->answer[i].state != JOINT_RUNNING
                                                            : g->idle[i] > 1;
            if (lets_go || !heard(g, i))
                g->out[i] = true;
        }
        if (g->held && !g->out[i]) {
            const motion_state s = g->now[i];
            c = (joint_can_command){
                .kind = JOINT_CAN_MOVE,
                .counter = g->counter,
                .position = s.position,
                .speed = s.velocity,
                .torque = g->feed[i] + m->inertia * s.acceleration,
                .limit = m->torque,
                .kp = m->kp,
                .kd = m->kd,
            };
        }
        g->order[i] = c;
        if (g->unheard[i] < UINT16_MAX)
            g->unheard[i]++;
        const bool fault = g->answer[i].state == JOINT_FAULT;
        if (g->clearing[i] && g->unheard[i] == 1) {
            g->clearing[i] = false;
            if (fault && m->node != 0) {
                joint_can_put_request(&out[frames++], m->node, JOINT_CAN_DO, TAG, JOINT_CAN_CLEAR, 0);
                continue;
            }
        }
        if (m->node == 0)
            continue;
        /* One that says nothing may be holding its load: off would drop that. */
        if (g->held && g->out[i] && (!heard(g, i) || g->answer[i].state == JOINT_RUNNING))
            out[frames++] = (joint_can_frame){.id = (uint16_t)(JOINT_CAN_STOP + m->node)};
        else
            joint_can_put_command(&out[frames++], m->node, &c);
    }
    return frames;
}

void joint_group_heard(joint_group *g, int joint, const joint_can_answer *a) {
    g->answer[joint] = *a;
    g->unheard[joint] = 0;
    if (a->state == JOINT_RUNNING)
        g->idle[joint] = 0;
}

void joint_group_hear(joint_group *g, const joint_can_frame *in) {
    for (int i = 0; i < g->joints; i++) {
        joint_can_answer a;
        const uint8_t node = g->config.member[i].node;
        if (node != 0 && in->id == JOINT_CAN_ANSWER + node && joint_can_get_answer(in, &a))
            joint_group_heard(g, i, &a);
    }
}
