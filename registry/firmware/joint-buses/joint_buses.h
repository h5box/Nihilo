/* joint_buses.h - the joints of a machine that has more of them than one bus can bear. Each bus is a joint_group; all
 * of them obey at the same moment, that of the beat, for every joint holds its command until then. joint_beat.h gives
 * two chips the same beat.
 *
 * It knows no bus and no clock; the main loop of a board does:
 *
 *     when a beat is due:      joint_buses_beat(&all);   then send what joint_buses_next() has for each bus: the beat
 *                              joint_buses_tick(&all, number of the beat);
 *     always:                  while ((f = joint_buses_next(&all, bus)) && there is room)  send it, joint_buses_sent();
 *                              if (joint_buses_stuck(&all, bus))  leave the bus and join it anew, with empty queues
 *     when a frame has come:   joint_buses_hear(&all, bus, &in);
 *     whenever it is idle, but not when a beat is about to come:   joint_buses_think(&all);
 *
 * Everything else is said to the groups themselves, `bus[i].group`: to start, to rest, to clear. A command is obeyed
 * one beat after it was computed and says where the joint should be then, so a way is not late; what nobody could
 * foresee, such as a stop, is, by that beat. When a joint is lost, held or in fault, the joints of its bus come to rest
 * and are held; those of the other buses go on. Whoever wants all to stop says joint_group_rest() to the others. */
#ifndef JOINT_BUSES_H
#define JOINT_BUSES_H

#include "../joint-group/joint_group.h"

enum { JOINT_BUSES_MOST = 3 };

typedef struct {
    joint_group group;

    joint_can_frame out[JOINT_GROUP_MOST + 1];
    uint8_t frames, sent;
    uint32_t good; /* the last beat for which all of its joints had answered, as joint_buses.beats counts */
    uint8_t late;  /* beats in a row whose frames did not all find room */
} joint_bus;

typedef struct {
    int buses;
    joint_bus bus[JOINT_BUSES_MOST];

    uint8_t number; /* of the last tick */
    uint32_t beats; /* ticks since the start: at the first it is 1 */
} joint_buses;

/* One configuration for each bus; `by_beat` is set here. All have the same period, that of the beat. False if one makes
 * no sense. */
bool joint_buses_init(joint_buses *b, const joint_group_config *config, int buses);

void joint_buses_beat(joint_buses *b);
/* Bit 0 is the first bus: those that have stopped in this tick, for whatever stands in their `group.reason` and `who`.
 * The other buses go on unless somebody tells them something else here: they obey that with the next beat but one. How
 * long ago all was well: `beats` less `good` of the bus, times the period. */
uint32_t joint_buses_tick(joint_buses *b, uint8_t number);
/* NULL: nothing is waiting. */
const joint_can_frame *joint_buses_next(const joint_buses *b, int bus);
void joint_buses_sent(joint_buses *b, int bus);
bool joint_buses_stuck(const joint_buses *b, int bus);
void joint_buses_hear(joint_buses *b, int bus, const joint_can_frame *in);

/* Some 20 us of what joint_buses_go() has left to be computed: 0.5 ms for each joint on an STM32G4. What is not done
 * when they are to set out is done then, and makes that beat late. False: there is nothing to do. */
bool joint_buses_think(joint_buses *b);

/* None of the joints that should answer on this bus does: it is the bus, and not a joint. Joints that were
 * lost are told to let go and not asked, so this stays until joint_group_clear(). */
bool joint_buses_dead(const joint_buses *b, int bus);

/* All set out with the beat that has this number, 256 beats ahead at most, and arrive together, no sooner than after
 * `least` seconds: the longest joint_group_seconds() of all joints of all chips, which takes up to 0.2 ms for each on
 * an STM32G4. `to` is by bus and joint. Bit 0 of the answer is the first bus: those that will go. A bus that is not on,
 * or has a goal outside of its range, is not among them, and stays as it is. */
uint32_t joint_buses_go(joint_buses *b, const float to[][JOINT_GROUP_MOST], float least, uint8_t number);

#endif
