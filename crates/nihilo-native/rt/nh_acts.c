#include "nh_acts.h"

void nh_acts_tell(const nh_act *acts, int count, uint64_t now, nh_bodies *b) {
    static const double nothing[3];
    static const nh_thing none;
    for (int i = 0; i < count && acts[i].from <= now; i++) {
        const nh_act *a = &acts[i];
        bool still = now < a->until;
        switch (a->deed) {
        case NH_HOLD:
            nh_bodies_block(b, a->link, still ? NH_JAMMED : 0);
            break;
        case NH_LET_GO:
            nh_bodies_block(b, a->link, 0);
            break;
        case NH_TWIST:
            nh_bodies_twist(b, a->link, still ? a->torque : 0);
            break;
        case NH_PUSH:
            nh_bodies_push(b, a->link, still ? a->force : nothing, a->point, nothing);
            break;
        case NH_PINCH:
            nh_bodies_pinch(b, a->link, still ? &a->thing : &none);
            break;
        }
    }
}
