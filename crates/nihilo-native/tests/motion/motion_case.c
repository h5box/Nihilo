/* Plans what stands in its input, one case a line: joints, then for each joint position, velocity,
 * acceleration, goal and the three limits. Answers with one line: for each joint the seconds, the
 * highest speed, acceleration and jerk, the largest jump of the position and speed between two looks beyond what the
 * speed and acceleration explain, and how far from the goal it ends just before it is there. */
#include "motion.h"

#include <math.h>
#include <stdio.h>

enum { MOST = 8, LOOKS = 4000 };

int main(void) {
    int n;
    while (scanf("%d", &n) == 1 && n <= MOST) {
        motion_state from[MOST];
        motion_limits l[MOST];
        motion_way w[MOST];
        float to[MOST];
        for (int i = 0; i < n; i++)
            if (scanf("%f %f %f %f %f %f %f", &from[i].position, &from[i].velocity, &from[i].acceleration, &to[i],
                      &l[i].velocity, &l[i].acceleration, &l[i].jerk) != 7)
                return 1;
        if (n == 1)
            motion_plan(w, from[0], to[0], l);
        else
            motion_together(w, from, to, l, n);
        for (int i = 0; i < n; i++) {
            const double step = (double)w[i].seconds / LOOKS;
            motion_state before = motion_at(&w[i], 0);
            double speed = fabs(before.velocity), pull = fabs(before.acceleration), jerk = 0, jump = 0, kick = 0;
            for (int k = 1; k < LOOKS; k++) {
                const motion_state s = motion_at(&w[i], (float)(step * k));
                speed = fmax(speed, fabs(s.velocity));
                pull = fmax(pull, fabs(s.acceleration));
                jerk = fmax(jerk, fabs((double)s.acceleration - before.acceleration) / step);
                jump = fmax(jump, fabs((double)s.position - before.position -
                                       step * 0.5 * ((double)s.velocity + before.velocity)));
                kick = fmax(kick, fabs((double)s.velocity - before.velocity -
                                       step * 0.5 * ((double)s.acceleration + before.acceleration)));
                before = s;
            }
            const motion_state last = motion_at(&w[i], w[i].seconds * 0.999999f), end = motion_at(&w[i], w[i].seconds);
            jump = fmax(jump, fabs((double)end.position - before.position));
            printf("%.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g ", w[i].seconds, speed, pull, jerk, jump, kick,
                   last.position - to[i], end.position - to[i]);
        }
        printf("\n");
    }
    return 0;
}
