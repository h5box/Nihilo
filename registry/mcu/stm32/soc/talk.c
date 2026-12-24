/* talk.c - how serial ports and buses reach the wires: as messages, see "transfers" in nh_model.h. */

/* Numbers of the ports */
enum { TALK_USART = 0, TALK_SPI = 8, TALK_CAN = 16, TALK_USB = 19 };

/* The pin that a signal is on, or NH_NOWHERE. Outputs may be on two; a message goes over the first. */
static int pin_with(const chip *c, int block, int signal) {
    int pad = c->pads_of[block][signal][0] - 1;
    return pad < 0 ? NH_NOWHERE : c->pin_of[pad];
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

static bool talk_attached(const chip *c, int talk) {
    return c->wired[talk][0];
}

/* Whatever this port is sending breaks off. */
static void talk_cut(nh_part *p, chip *c, int talk) {
    static const int none[4] = {NH_NOWHERE, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE};
    if (!talk_attached(c, talk))
        return;
    memset(c->wired[talk], 0, sizeof c->wired[talk]);
    nh_attach(p, NH_CHIP_PORT + talk, NH_NO_PORT, none);
}
