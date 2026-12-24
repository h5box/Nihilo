#include "motion.h"

#include <math.h>
#include <stdio.h>

static int wrong;

static void is(const char *what, double x, double should) {
    if (!(fabs(x - should) <= 2e-6 * (1 + fabs(should)))) {
        printf("%s: %.9g instead of %.9g\n", what, x, should);
        wrong = 1;
    }
}

int main(void) {
    motion_way w;
    const double v = 3, a = 10, j = 100;
    const motion_limits l = {(float)v, (float)a, (float)j};
    /* The acceleration is reached: v/a + a/j seconds, at half the speed on the average. */
    motion_stop(&w, (motion_state){1, (float)v, 0}, &l);
    is("time of a long stop", w.seconds, v / a + a / j);
    is("way of a long stop", w.to, 1 + v / 2 * (v / a + a / j));
    /* It is not: 2 sqrt(v/j) seconds. */
    motion_stop(&w, (motion_state){0, -0.25f, 0}, &l);
    is("time of a short stop", w.seconds, 2 * sqrt(0.25 / j));
    is("way of a short stop", w.to, -0.25 * sqrt(0.25 / j));
    is("half of the speed after half of the time", motion_at(&w, w.seconds / 2).velocity, -0.125);
    /* What already rests stays. */
    motion_stop(&w, (motion_state){5, 0, 0}, &l);
    is("no way", w.to, 5);
    is("no time", w.seconds, 0);
    motion_plan(&w, (motion_state){5, 0, 0}, 5, &l);
    is("no way to where it is", motion_at(&w, 0.01f).position, 5);
    is("no time to where it is", w.seconds, 0);

    /* Three joints, of which one has nothing to do, one is slow, and one is in the way of its goal at speed. */
    motion_way ways[3];
    const motion_state from[3] = {{2, 0, 0}, {0, 0, 0}, {0, 2.5f, 0}};
    const float to[3] = {2, 3, 0.3f};
    const motion_limits limits[3] = {l, {1, 10, 100}, l};
    motion_together(ways, from, to, limits, 3);
    is("the slow one", ways[1].seconds, 3.0 + 0.1 + 0.1);
    for (int i = 0; i < 3; i++) {
        is("the place at the end", motion_at(&ways[i], 3.2001f).position, to[i]);
        is("the speed at the end", motion_at(&ways[i], 3.2001f).velocity, 0);
    }
    is("the one that rests", motion_at(&ways[0], 1.5f).position, 2);
    return wrong;
}
