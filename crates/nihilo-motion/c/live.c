/* live.c - what a page calls: the machine `watched`, one row of numbers for each picture. */
#include "nh_watch.h"

#include <stdlib.h>
#include <string.h>

#define PAGE(name) __attribute__((export_name(name)))

extern const nh_watch watched;

/* The table is constant, and a plan may begin elsewhere. */
static nh_watch live;
static nh_watch_joint joints[NH_WATCHED];
static double goals[NH_WATCHED];
static nh_watch_state *state;
static float *row;

/* What is wrong with the table, or NULL. */
PAGE("begin") const char *live_begin(void) {
    const char *wrong = nh_watch_check(&watched);
    if (wrong)
        return wrong;
    live = watched;
    memcpy(joints, watched.joint, (size_t)watched.joints * sizeof *joints);
    live.joint = joints;
    state = malloc(nh_watch_size(&live));
    row = malloc((size_t)nh_watch_row(&live) * sizeof *row);
    if (!state || !row)
        return "out of memory";
    nh_watch_start(&live, state);
    return NULL;
}

/* Where a joint stands after the next start. */
PAGE("place") void live_place(int joint, double at) {
    joints[joint].start = at;
}
PAGE("start") void live_start(void) {
    nh_watch_start(&live, state);
}

/* Goals first, one for each joint; what is no number leaves a joint on its way. */
PAGE("goal") void live_goal(int joint, double at) {
    goals[joint] = at;
}
PAGE("go") void live_go(void) {
    nh_watch_go(&live, state, goals);
}
PAGE("lead") void live_lead(int joint, double place, double speed) {
    nh_watch_lead(&live, state, joint, place, speed);
}
PAGE("stop") void live_stop(bool pressed) {
    nh_watch_stop(&live, state, pressed);
}
PAGE("push") void live_push(int link, double x, double y, double z, double at_x, double at_y, double at_z) {
    nh_watch_push(state, link, (const double[]){x, y, z}, (const double[]){at_x, at_y, at_z});
}

PAGE("step") void live_step(int steps) {
    while (steps-- > 0)
        nh_watch_step(&live, state);
}
/* Beyond which of its numbers a joint has been since the start: bits of nh_beyond. */
PAGE("beyond") int live_beyond(int joint) {
    int all = 0;
    for (int k = 0; k < NH_BEYONDS; k++)
        all |= (state->joint[joint].beyond[k].worst > 0) << k;
    return all;
}
PAGE("size") int live_size(void) {
    return nh_watch_row(&live);
}
PAGE("row") const float *live_row(void) {
    nh_watch_tell(&live, state, row);
    return row;
}
