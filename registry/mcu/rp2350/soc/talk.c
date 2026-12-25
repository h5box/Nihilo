/* talk.c - how serial ports reach the wires: as messages, see "transfers" in nh_model.h. */

/* The pin that a signal is on, or NH_NOWHERE. It may be on several; a message goes over the first. */
static int pin_with(const chip *c, int signal) {
    uint32_t pads = c->io.with[signal];
    return pads ? c->pin_of[__builtin_ctz(pads)] : NH_NOWHERE;
}

/* Tells the runtime where a port is. True if that is news: what it was sending is then cut off, and
 * nh_listen() has to be called again. */
static bool talk_attach(nh_part *p, chip *c, int talk, nh_wire kind, int first, int second, int third) {
    uint8_t now[4] = {(uint8_t)kind, (uint8_t)(first + 1), (uint8_t)(second + 1), (uint8_t)(third + 1)};
    if (!kind)
        memset(now, 0, sizeof now);
    if (!memcmp(now, c->wired[talk], sizeof now))
        return false;
    memcpy(c->wired[talk], now, sizeof now);
    nh_attach(p, NH_CHIP_PORT + talk, kind, (const int[4]){first, second, third, NH_NOWHERE});
    return true;
}
