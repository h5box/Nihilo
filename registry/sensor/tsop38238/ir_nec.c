#include "ir_nec.h"

/* Only the time from the beginning of one burst to that of the next counts, for how long a burst seems to last depends
 * on the receiver and on how much light arrives. In microseconds: 1125 is a zero, 2250 a one, 13500 the leader before a
 * key, 11250 that before "still held". */
enum {
    SHORTEST = 600,
    ZERO_OR_ONE = 1690,
    LONGEST = 2800,
    LEAST_LEADER = 10400,
    AGAIN_OR_NEW = 12400,
    MOST_LEADER = 14500
};
enum { FORGOTTEN = 200000 };

static bool complete(ir_nec *ir, uint32_t micros, ir_key *key) {
    uint8_t b[4] = {(uint8_t)ir->bits, (uint8_t)(ir->bits >> 8), (uint8_t)(ir->bits >> 16), (uint8_t)(ir->bits >> 24)};
    if ((b[2] ^ b[3]) != 0xff)
        return false;
    ir->key = b[2];
    ir->address = (b[0] ^ b[1]) == 0xff ? b[0] : (uint16_t)(b[0] | b[1] << 8);
    ir->known = true;
    ir->came = micros;
    *key = (ir_key){ir->address, ir->key, false};
    return true;
}

bool ir_nec_feed(ir_nec *ir, bool low, uint32_t micros, ir_key *key) {
    uint32_t gap = micros - ir->last;
    if (ir->known && micros - ir->came > FORGOTTEN)
        ir->known = false;
    bool begins = low && !ir->low;
    ir->low = low;
    if (!begins)
        return false;
    ir->last = micros;
    if (ir->begun && gap >= SHORTEST && gap <= LONGEST) {
        ir->bits = ir->bits >> 1 | (gap > ZERO_OR_ONE ? 0x80000000u : 0);
        if (++ir->count < 32)
            return false;
        ir->begun = false;
        return complete(ir, micros, key);
    }
    ir->begun = gap > AGAIN_OR_NEW && gap <= MOST_LEADER;
    ir->count = 0;
    if (gap < LEAST_LEADER || gap > AGAIN_OR_NEW || !ir->known)
        return false;
    ir->came = micros;
    *key = (ir_key){ir->address, ir->key, true};
    return true;
}

bool ir_nec_poll(ir_nec *ir, hal_pin pin, ir_key *key) {
    return ir_nec_feed(ir, !hal_pin_read(pin), hal_micros(), key);
}
