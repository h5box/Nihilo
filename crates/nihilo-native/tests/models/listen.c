/* A bench that knows no transfers yet: one that does brings a function of its own. */
#include "nh_model.h"

__attribute__((weak)) void nh_listen(nh_part *p, int port, const nh_msg *as) {
    (void)p;
    (void)port;
    (void)as;
}
