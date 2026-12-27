#include "joint_group.h"

#include "../foc/joint.h"

/* All frames of a joint that is asked to clear bear this tag. */
enum { TAG = 0x67, CALIBRATES = 51 };
/* Ticks in which joint_group_think() is surely done. */
enum { THINKS = 16 };

/* What a weight does to a joint changes with its angle, over some tenths of a second; what blocks it comes at once. */
static const float USUAL_S = 0.3f;
/* After a start the springs take the weight, in some 0.1 s. */
static const float SETTLES_S = 0.3f, SETTLING_S = 0.02f;
/* A joint that brakes while it is off needs 20 to 40 ms from the first word to move until it obeys. */
static const float WAKES_S = 0.1f;
/* After its way a servo needs some 60 ms until it is there, too. */
static const float STANDS_S = 0.1f;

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
        if (!above_0(m->astray) || !(m->give >= 0 && m->give < m->astray) || !(m->arrives >= 0))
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
    *g = (joint_group){.config = *config, .joints = config->joints, .pace = 1, .waits_for = -1};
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
    return joint_group_start_some(g, (1u << g->joints) - 1);
}

/* That one lets the group have it: off, or held by it all the time. */
static bool ready(const joint_group *g, int i, bool holds) {
    const joint_can_answer *a = &g->answer[i];
    return !g->clearing[i] && heard(g, i) && a->calibrated && a->referenced &&
           a->state == (holds ? JOINT_RUNNING : JOINT_OFF) && within(&g->config.member[i], a->position);
}

bool joint_group_cleared(const joint_group *g) {
    return g->state == JOINT_GROUP_STOPPED && g->held && g->reason == JOINT_GROUP_FINE;
}

bool joint_group_start_some(joint_group *g, uint32_t which) {
    const bool cleared = joint_group_cleared(g);
    const uint32_t all = (1u << g->joints) - 1;
    uint32_t held = 0;
    for (int i = 0; i < g->joints; i++)
        held |= cleared && !g->absent[i] ? 1u << i : 0;
    if ((g->state != JOINT_GROUP_OFF && !cleared) || which == 0 || which >> g->joints != 0)
        return false;
    if (cleared && which != all && which != held)
        return false;
    if (cleared)
        which = held;
    for (int i = 0; i < g->joints; i++)
        if (which >> i & 1 && !ready(g, i, cleared && !g->out[i]))
            return false;
    for (int i = 0; i < g->joints; i++) {
        if (!cleared || g->out[i])
            g->now[i] = (motion_state){g->answer[i].position, 0, 0};
        g->idle[i] = 0;
        g->ran[i] = false;
        g->out[i] = false;
        g->absent[i] = !(which >> i & 1);
        g->usual[i] = 0;
        g->late[i] = 0;
    }
    joint_group_rest(g);
    g->ahead = 0;
    g->state = JOINT_GROUP_ON;
    g->held = true;
    g->since_start = 0;
    g->silent = 0;
    return true;
}

void joint_group_alive(joint_group *g) {
    g->silent = 0;
}

static void paced(const joint_group *g, motion_limits *limits) {
    for (int i = 0; i < g->joints; i++) {
        limits[i] = g->config.member[i].limits;
        limits[i].velocity *= g->pace;
    }
}

static void set_out(joint_group *g, float least) {
    motion_limits limits[JOINT_GROUP_MOST];
    paced(g, limits);
    motion_together_in(g->way, g->now, g->to, limits, g->joints, least);
    g->ticks = 0;
}

static void brake(joint_group *g) {
    for (int i = 0; i < g->joints; i++)
        motion_stop(&g->way[i], g->now[i], &g->config.member[i].limits);
    g->ticks = 0;
}

bool joint_group_go(joint_group *g, const float *to) {
    return joint_group_go_in(g, to, 0);
}

float joint_group_seconds(const joint_group *g, int joint, float to) {
    motion_way way;
    motion_limits limits = g->config.member[joint].limits;
    limits.velocity *= g->pace;
    if (g->absent[joint])
        return 0;
    motion_plan(&way, g->now[joint], to, &limits);
    return way.seconds;
}

static bool can_go(joint_group *g, const float *to, float least) {
    joint_group_alive(g);
    if (!(least >= 0 && least < 1e6f) || g->state != JOINT_GROUP_ON)
        return false;
    for (int i = 0; i < g->joints; i++)
        if (!g->absent[i] && !within(&g->config.member[i], to[i]))
            return false;
    return true;
}

bool joint_group_go_at(joint_group *g, const float *to, float least, uint16_t ahead) {
    if (ahead == 0 || !can_go(g, to, least))
        return false;
    paced(g, g->limits);
    for (int i = 0; i < g->joints; i++) {
        g->from[i] = motion_at(&g->way[i], ((float)g->ticks + (float)(ahead - 1)) * g->config.period_s);
        g->coming[i] = g->absent[i] ? g->now[i].position : to[i];
    }
    g->least = least;
    g->ahead = ahead;
    g->thinks = true;
    motion_begin(&g->work, g->next, g->from, g->coming, g->limits, g->joints, least);
    return true;
}

bool joint_group_think(joint_group *g) {
    if (g->ahead == 0 || !g->thinks)
        return false;
    g->thinks = motion_go_on(&g->work);
    return g->thinks;
}

static bool as_foreseen(const joint_group *g) {
    for (int i = 0; i < g->joints; i++)
        if (g->now[i].position != g->from[i].position || g->now[i].velocity != g->from[i].velocity ||
            g->now[i].acceleration != g->from[i].acceleration)
            return false;
    return true;
}

/* In the tick of joint_group_go_at(). If something has made them wait or brake meanwhile, it was thought of for
 * nothing. */
static void set_out_now(joint_group *g) {
    for (int i = 0; i < g->joints; i++)
        g->to[i] = g->coming[i];
    g->goes = true;
    if (g->waits_for >= 0)
        return;
    if (!as_foreseen(g)) {
        set_out(g, g->least);
        return;
    }
    while (g->thinks)
        g->thinks = motion_go_on(&g->work);
    for (int i = 0; i < g->joints; i++)
        g->way[i] = g->next[i];
    g->ticks = 0;
}

bool joint_group_go_in(joint_group *g, const float *to, float least) {
    if (!can_go(g, to, least))
        return false;
    g->ahead = 0;
    for (int i = 0; i < g->joints; i++)
        g->to[i] = g->absent[i] ? g->now[i].position : to[i];
    g->goes = true;
    /* While they wait for one, it is the new goal to which they go on. */
    if (g->waits_for < 0)
        set_out(g, least);
    return true;
}

void joint_group_rest(joint_group *g) {
    g->goes = false;
    g->ahead = 0;
    g->waits_for = -1;
    brake(g);
}

/* It stays where it is instead of pressing on. Nothing that it has done before says what it has to carry here: on the
 * way that was what speeds up the arm, too. It gives way until its spring bears its load. */
static void yield(joint_group *g, int i) {
    g->now[i] = (motion_state){g->answer[i].position, 0, 0};
    motion_stop(&g->way[i], g->now[i], &g->config.member[i].limits);
    g->usual[i] = 0;
    g->eases[i] = false;
    g->since_yield[i] = 0;
}

/* A clutch: where it should be follows what pushes it, by no more than that goes beyond what the spring may hold. So
 * the spring is never wound up further, and a load that is taken away does not send it anywhere. */
static void slip(joint_group *g, int i, float low, float high) {
    const float off = g->answer[i].position - g->now[i].position;
    if (off >= low && off <= high)
        return;
    g->now[i].position = g->answer[i].position - (off < low ? low : high);
    motion_stop(&g->way[i], g->now[i], &g->config.member[i].limits);
}

static bool can_yield(const joint_group *g, int i) {
    return !g->absent[i] && !g->out[i] && heard(g, i);
}

/* After a stop. When something was in the way it may be in that of any joint: each yields once. Later each yields
 * whenever it is pushed. A servo lags behind while it moves, and what it lags is no push: first all have to stand. */
static void hold(joint_group *g) {
    const float period = g->config.period_s;
    for (int i = 0; i < g->joints; i++) {
        const joint_group_member *m = &g->config.member[i];
        if (!can_yield(g, i) || (float)g->ticks * period < g->way[i].seconds + STANDS_S)
            continue;
        if (g->eases[i])
            yield(g, i);
        const float usual = g->usual[i], most = m->give > 0 ? m->give : m->arrives;
        if ((float)g->since_yield[i] * period < SETTLES_S) {
            g->since_yield[i]++;
            /* What lags behind by more than all its torque holds is pushed, and no weight. */
            const float bears = m->give > 0 ? m->torque / m->kp : most;
            if (bears > 0)
                slip(g, i, -bears, bears);
            if (m->give > 0)
                g->usual[i] += (g->answer[i].position - g->now[i].position - usual) * (period / (period + SETTLING_S));
        } else if (most > 0) {
            slip(g, i, (usual < 0 ? usual : 0) - most, (usual > 0 ? usual : 0) + most);
        }
    }
}

static void stop(joint_group *g, joint_group_reason reason, int who) {
    if (g->state != JOINT_GROUP_ON)
        return;
    g->state = JOINT_GROUP_STOPPED;
    g->reason = reason;
    g->who = who;
    for (int i = 0; i < g->joints; i++) {
        g->eases[i] = reason == JOINT_GROUP_ASTRAY;
        g->since_yield[i] = 0;
    }
    if (reason == JOINT_GROUP_ASTRAY)
        yield(g, who);
    joint_group_rest(g);
}

bool joint_group_calibrate(joint_group *g, int joint, uint8_t tag, joint_can_frame *out) {
    if (g->state != JOINT_GROUP_OFF || joint < 0 || joint >= g->joints || g->config.member[joint].node == 0)
        return false;
    g->calibrates[joint] = CALIBRATES - 1;
    joint_can_put_request(out, g->config.member[joint].node, JOINT_CAN_DO, tag, JOINT_CAN_CALIBRATE, 0);
    return true;
}

bool joint_group_calibrating(const joint_group *g, int joint) {
    return g->calibrates[joint] != 0;
}

static void end_calibrations(joint_group *g) {
    for (int i = 0; i < g->joints; i++)
        g->calibrates[i] = 0;
}

void joint_group_release(joint_group *g) {
    g->held = false;
    end_calibrations(g);
    if (g->state == JOINT_GROUP_ON || g->reason == JOINT_GROUP_FINE)
        g->state = JOINT_GROUP_OFF;
}

void joint_group_drop(joint_group *g, joint_can_frame *out) {
    *out = (joint_can_frame){.id = JOINT_CAN_STOP};
    g->held = false;
    end_calibrations(g);
    if (g->state != JOINT_GROUP_STOPPED || g->reason == JOINT_GROUP_FINE)
        g->reason = JOINT_GROUP_DROPPED;
    g->state = JOINT_GROUP_STOPPED;
}

void joint_group_clear(joint_group *g) {
    if (g->state != JOINT_GROUP_STOPPED)
        g->held = false;
    if (!g->held)
        g->state = JOINT_GROUP_OFF;
    end_calibrations(g);
    g->reason = JOINT_GROUP_FINE;
    g->who = 0;
    for (int i = 0; i < g->joints; i++)
        g->clearing[i] = true;
}

/* Its time is over, and it is not there. */
static bool is_late(const joint_group *g, int i) {
    const float most = g->config.member[i].arrives, off = g->answer[i].position - g->now[i].position - g->usual[i];
    return most > 0 && !g->absent[i] && (float)g->ticks * g->config.period_s >= g->way[i].seconds &&
           !(off <= most && off >= -most);
}

bool joint_group_arrived(const joint_group *g) {
    const float seconds = (float)g->ticks * g->config.period_s;
    for (int i = 0; i < g->joints; i++)
        if (seconds < g->way[i].seconds || is_late(g, i))
            return false;
    return g->state == JOINT_GROUP_ON && g->waits_for < 0 && g->ahead == 0;
}

static bool within_reach(float x, float most) {
    return x <= most && x >= -most;
}

/* The way of all ends where they can brake, that of the one that is held where it is: its spring holds what `give`
 * has wound up, and no more. */
static void wait_or_go_on(joint_group *g) {
    const float period = g->config.period_s;
    const float usual_s = (float)g->since_start * period < SETTLES_S ? SETTLING_S : USUAL_S;
    if (g->since_start < UINT32_MAX)
        g->since_start++;
    if (g->waits_for >= 0) {
        const int i = g->waits_for;
        const float behind = g->answer[i].position - g->now[i].position - g->usual[i];
        const float off = behind + g->usual[i], enough = 0.5f * g->config.member[i].give;
        /* Where it should be it is held by nothing, whatever was usual. */
        if (within_reach(behind, enough) || within_reach(off, enough)) {
            g->waits_for = -1;
            /* By a beat nobody has the time to compute it here. */
            if (!g->config.by_beat)
                set_out(g, 0);
            else if (g->ahead == 0)
                joint_group_go_at(g, g->to, 0, THINKS);
        } else if ((float)++g->waited * period >= JOINT_GROUP_WAIT_S) {
            stop(g, JOINT_GROUP_ASTRAY, i);
        }
        return;
    }
    for (int i = 0; i < g->joints; i++) {
        const float give = g->config.member[i].give;
        const float off = g->answer[i].position - g->now[i].position, sudden = off - g->usual[i];
        if (g->absent[i] || give <= 0)
            continue;
        if (g->goes && !joint_group_arrived(g) && !within_reach(sudden, give) && !within_reach(off, give)) {
            g->now[i].velocity = g->now[i].acceleration = 0;
            brake(g);
            g->waits_for = i;
            g->waited = 0;
            return;
        }
        g->usual[i] += sudden * (period / (period + usual_s));
    }
}

static void watch(joint_group *g) {
    for (int i = 0; i < g->joints && g->state == JOINT_GROUP_ON; i++) {
        const joint_can_answer *a = &g->answer[i];
        const float off = a->position - g->now[i].position, most = g->config.member[i].astray;
        if (g->absent[i])
            continue;
        if (!heard(g, i))
            stop(g, JOINT_GROUP_LOST, i);
        else if (a->state == JOINT_FAULT || g->idle[i] >= g->config.missing)
            stop(g, JOINT_GROUP_FAILED, i);
        else if (off > most || off < -most)
            stop(g, JOINT_GROUP_ASTRAY, i);
    }
    for (int i = 0; i < g->joints; i++) {
        g->late[i] = g->waits_for < 0 && is_late(g, i) ? (uint16_t)(g->late[i] + 1) : 0;
        if ((float)g->late[i] * g->config.period_s >= JOINT_GROUP_LATE_S)
            stop(g, JOINT_GROUP_ASTRAY, i);
    }
    if ((float)g->silent * g->config.period_s >= g->config.patience_s)
        stop(g, JOINT_GROUP_SILENCE, 0);
    if (g->state == JOINT_GROUP_ON)
        wait_or_go_on(g);
}

/* Nobody sets out before all hold their load. */
static bool wakes(const joint_group *g, int i) {
    return g->state == JOINT_GROUP_ON && !g->absent[i] && !g->ran[i] && g->answer[i].state == JOINT_OFF &&
           (float)g->since_start * g->config.period_s < WAKES_S;
}

int joint_group_tick(joint_group *g, joint_can_frame *out) {
    int frames = 0;
    if (g->state == JOINT_GROUP_ON) {
        g->silent++;
        watch(g);
        if (g->ahead && g->state == JOINT_GROUP_ON && --g->ahead == 0)
            set_out_now(g);
    } else if (g->held) {
        hold(g);
    }
    bool waits = false;
    for (int i = 0; i < g->joints; i++)
        waits |= wakes(g, i);
    if (g->ticks < UINT32_MAX && !waits)
        g->ticks++;
    g->counter = (g->counter + 1) & 15;
    for (int i = 0; i < g->joints; i++) {
        const joint_group_member *m = &g->config.member[i];
        joint_can_command c = {.kind = JOINT_CAN_OFF, .counter = g->counter};
        if (g->held) {
            g->now[i] = motion_at(&g->way[i], (float)g->ticks * g->config.period_s);
            if (g->idle[i] < UINT16_MAX && !wakes(g, i))
                g->idle[i]++;
            /* At rest its last word counts, which another bus brings less often than every tick. */
            const bool lets_go = g->state == JOINT_GROUP_ON ? g->idle[i] > g->config.missing
                                 : m->node == 0             ? g->answer[i].state != JOINT_RUNNING
                                                            : g->idle[i] > 1;
            if (lets_go || !heard(g, i))
                g->out[i] = true;
        }
        if (g->held && !g->out[i] && !g->absent[i]) {
            /* What waits for the next beat has to say where the joint should be then. */
            const float obeyed = (float)g->ticks + (g->config.by_beat && !waits ? 1.0f : 0.0f);
            const motion_state s = motion_at(&g->way[i], obeyed * g->config.period_s);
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
        const bool asks = g->calibrates[i] != 0;
        if (asks && g->calibrates[i] < CALIBRATES)
            g->calibrates[i]--;
        /* A move with the counter of the command before it is obeyed by nobody and answered. If the joint has started
         * anew meanwhile, this one has no force. */
        if (g->config.by_beat && c.kind == JOINT_CAN_MOVE)
            c.kind = JOINT_CAN_HELD;
        if (asks)
            c = (joint_can_command){.kind = JOINT_CAN_MOVE, .counter = g->told[i], .position = g->answer[i].position};
        g->told[i] = c.counter;
        if (g->unheard[i] < UINT16_MAX)
            g->unheard[i]++;
        const bool fault = g->answer[i].state == JOINT_FAULT;
        const bool runs = heard(g, i) && g->answer[i].state == JOINT_RUNNING;
        if (g->clearing[i] && g->unheard[i] == 1 && !(g->out[i] && runs)) {
            g->clearing[i] = false;
            if (fault && m->node != 0) {
                joint_can_put_request(&out[frames++], m->node, JOINT_CAN_DO, TAG, JOINT_CAN_CLEAR, 0);
                continue;
            }
        }
        if (m->node == 0)
            continue;
        /* One that says nothing may be holding its load: off would drop that. Once cleared it has let go, and has to be
         * asked to be heard. */
        if (g->held && g->out[i] && !g->absent[i] && ((!heard(g, i) && !joint_group_cleared(g)) || runs))
            out[frames++] = (joint_can_frame){.id = (uint16_t)(JOINT_CAN_STOP + m->node)};
        else
            joint_can_put_command(&out[frames++], m->node, &c);
    }
    return frames;
}

void joint_group_heard(joint_group *g, int joint, const joint_can_answer *a) {
    g->answer[joint] = *a;
    g->unheard[joint] = 0;
    if (a->state == JOINT_RUNNING) {
        g->idle[joint] = 0;
        g->ran[joint] = true;
    }
    if (g->calibrates[joint] && a->state == JOINT_CALIBRATING)
        g->calibrates[joint] = CALIBRATES;
    else if (g->calibrates[joint] == CALIBRATES)
        g->calibrates[joint] = 0;
}

void joint_group_hear(joint_group *g, const joint_can_frame *in) {
    for (int i = 0; i < g->joints; i++) {
        joint_can_answer a;
        const uint8_t node = g->config.member[i].node;
        if (node != 0 && in->id == JOINT_CAN_ANSWER + node && joint_can_get_answer(in, &a))
            joint_group_heard(g, i, &a);
    }
}
