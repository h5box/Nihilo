/* Repro for 06-49 (seen on claude/nihilo-arm 5df81646 / bb45f896):
 * 1) is_late() (joint_group.c:227) checks answer - now without subtracting g->usual[i], so a joint holding a steady
 *    7 Nm load (<= 8 Nm limit, kp=120 Nm/rad -> 3.34 deg > arrives=3 deg) falsely trips JOINT_GROUP_ASTRAY.
 * 2) joint_group_start_some() (joint_group.c:87) does not zero g->late[i], so after clear + start the joint re-trips
 *    on tick 1 (2 ms) instead of waiting JOINT_GROUP_LATE_S (0.3 s).
 *
 * Build & run from repo root:
 *   cc -O2 -Iregistry/firmware/joint-group -Iregistry/firmware/joint-can -Iregistry/firmware/motion -Iregistry/firmware/foc \
 *     plan/guests/repro/06-49/main.c registry/firmware/joint-group/joint_group.c registry/firmware/joint-can/joint_can.c \
 *     registry/firmware/motion/motion.c registry/firmware/foc/foc.c -lm -o /tmp/repro-06-49 && /tmp/repro-06-49
 */
#include <math.h>
#include <stdio.h>
#include "joint.h"
#include "joint_group.h"

#define DEG 57.29577951f

static joint_group_config cfg(void) {
    return (joint_group_config){
        .period_s = 0.002f,
        .missing = 17,
        .patience_s = 1e8f,
        .joints = 1,
        .member = {{
            .node = 1,
            .low = -100.0f / DEG,
            .high = 100.0f / DEG,
            .limits = {2, 8, 100},
            .kp = 120,
            .kd = 3,
            .torque = 8,
            .astray = 0.12f,
            .give = 2.0f / DEG,
            .arrives = 3.0f / DEG,
        }},
    };
}

int main(void) {
    int bad = 0;

    /* Part 1: gentle ramp to -7 Nm (<= 8 Nm limit) after SETTLES_S -> is_late() ignores g->usual[0] and trips ASTRAY */
    {
        joint_group g;
        joint_group_config c = cfg();
        joint_group_init(&g, &c);
        joint_can_frame out[8];
        float pos = 0, vel = 0;
        for (int k = 0; k < 5; k++) {
            joint_can_answer a = {.state = JOINT_OFF, .position = pos, .referenced = true, .calibrated = true};
            joint_group_heard(&g, 0, &a);
            joint_group_tick(&g, out);
        }
        joint_group_start(&g);
        for (int k = 0; k < 1750; k++) {
            float load = k < 250 ? 0.0f : (k < 1250 ? -7.0f * (float)(k - 249) / 1000.0f : -7.0f);
            joint_can_answer a = {.state = JOINT_RUNNING, .position = pos, .referenced = true, .calibrated = true};
            joint_group_heard(&g, 0, &a);
            joint_group_tick(&g, out);
            joint_can_command cmd = g.order[0];
            float tau = cmd.kp * (cmd.position - pos) + cmd.kd * (cmd.speed - vel) + cmd.torque;
            if (tau > cmd.limit) tau = cmd.limit;
            if (tau < -cmd.limit) tau = -cmd.limit;
            vel += ((tau + load) / 0.05f) * 0.002f;
            pos += vel * 0.002f;
        }
        printf("Part 1 (steady -7 Nm <= 8 Nm): state=%d reason=%d pos=%.2fdeg usual=%.2fdeg late=%u\n",
               g.state, g.reason, pos * DEG, g.usual[0] * DEG, g.late[0]);
        if (g.state != JOINT_GROUP_ON) bad = 1;
    }

    /* Part 2: g->late[0] is not zeroed in joint_group_start_some() -> trips on tick 1 (2 ms) after clear + start */
    {
        joint_group g;
        joint_group_config c = cfg();
        joint_group_init(&g, &c);
        joint_can_frame out[8];
        joint_can_answer a = {.state = JOINT_OFF, .position = 0, .referenced = true, .calibrated = true};
        joint_group_heard(&g, 0, &a);
        joint_group_start(&g);
        a.state = JOINT_RUNNING;
        a.position = -3.5f / DEG;
        for (int k = 0; k < 160; k++) {
            joint_group_heard(&g, 0, &a);
            joint_group_tick(&g, out);
        }
        joint_group_clear(&g);
        joint_group_heard(&g, 0, &a);
        joint_group_tick(&g, out);
        bool restarted = joint_group_start(&g);
        unsigned late_before = g.late[0];
        joint_group_heard(&g, 0, &a);
        joint_group_tick(&g, out);
        printf("Part 2 (restart after late stop): restarted=%d late_before=%u after_1_tick: state=%d reason=%d late=%u\n",
               restarted, late_before, g.state, g.reason, g.late[0]);
        if (late_before != 0 || g.state == JOINT_GROUP_STOPPED) bad = 1;
    }

    return bad;
}
