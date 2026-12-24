/* A LoRa radio with a person beside it. It listens unless it sends, and says why it understands nothing. */
#include "model/lora/lora.h"

enum { TYPED = 1024, COMPLAINTS = 8 };

typedef struct node {
    lora_ear ear;
    nh_time sends, hears; /* ends of the frame that it sends, and of the one it follows */
    int8_t follows;       /* which, or -1 */
    uint16_t first, typed, lines;
    uint8_t text[TYPED];
    uint8_t complaints;
} node;

static lora_frame settings(nh_part *p) {
    double sf = nh_param(p, PARAM_SPREADING), cr = nh_param(p, PARAM_CODING);
    double bandwidth = nh_param(p, PARAM_BANDWIDTH), preamble = nh_param(p, PARAM_PREAMBLE);
    lora_frame f;
    memset(&f, 0, sizeof f); /* the gaps, too: they go over the air */
    f.mark = LORA_MARK;
    f.outside = f.has_header = f.has_crc = true;
    f.hertz = nh_param(p, PARAM_FREQUENCY);
    f.sf = (uint8_t)(sf < 5 ? 5 : sf > 12 ? 12 : sf);
    f.cr = (uint8_t)(cr < 1 ? 1 : cr > 4 ? 4 : cr);
    f.bandwidth = (uint32_t)(bandwidth < 7000 ? 7000 : bandwidth > 500e3 ? 500e3 : bandwidth);
    f.preamble = (uint16_t)(preamble < 1 ? 1 : preamble > 65535 ? 65535 : preamble);
    f.sync = nh_param(p, PARAM_PUBLIC) >= 0.5 ? 0x3444 : 0x1424;
    f.slow = lora_symbol(&f) > 16 * NH_MS;
    return f;
}
static bool there(nh_part *p) {
    return nh_stimulus(p, STIM_CONNECTED) >= 0.5;
}
/* As at the device: the sender's power, less the way. */
static double strength(nh_part *p, const lora_frame *f) {
    return lora_rssi(f, 0) - (f->outside ? 0 : nh_stimulus(p, STIM_LOSS));
}
static double least(nh_part *p, const lora_frame *f) {
    return lora_limit(f->sf, f->bandwidth) + nh_stimulus(p, STIM_LOSS) - LORA_BESIDE;
}

static void plan(nh_part *p, const node *n) {
    nh_wake_at(p, n->sends < n->hears ? n->sends : n->hears);
}

static void send_next(nh_part *p, node *n) {
    if (n->sends != NH_NEVER || n->hears != NH_NEVER || !n->lines || !there(p))
        return;
    lora_frame f = settings(p);
    f.begins = nh_now(p);
    f.dbm = nh_param(p, PARAM_POWER) - nh_stimulus(p, STIM_LOSS);
    for (;;) {
        uint8_t byte = n->text[n->first];
        n->first = (n->first + 1) % TYPED;
        n->typed--;
        if (byte == '\n')
            break;
        if (f.size < sizeof f.data)
            f.data[f.size++] = byte;
    }
    n->lines--;
    n->sends = lora_ends(&f);
    nh_radio(p, &f, sizeof f);
}

static void complain(nh_part *p, node *n, const lora_frame *f, const lora_frame *as) {
    if (n->complaints == COMPLAINTS)
        return;
    n->complaints++;
    if (strength(p, f) < lora_limit(f->sf, f->bandwidth))
        nh_note(p, "a frame arrives with %.0f dBm, and at SF%d with %.0f kHz it hears no less than %.0f dBm",
                strength(p, f), f->sf, f->bandwidth * 1e-3, lora_limit(f->sf, f->bandwidth));
    else
        nh_note(p,
                "cannot follow a frame at %.3f MHz, SF%d, %.0f kHz, sync word 0x%04x, %d symbols of preamble%s: "
                "it is set to %.3f MHz, SF%d, %.0f kHz, 0x%04x",
                f->hertz * 1e-6, f->sf, f->bandwidth * 1e-3, f->sync, f->preamble, f->inverted ? ", inverted" : "",
                as->hertz * 1e-6, as->sf, as->bandwidth * 1e-3, as->sync);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    node *n = state;
    int i = lora_comes(&n->ear, nh_now(p), bytes, length);
    if (i < 0 || n->follows >= 0 || !there(p))
        return;
    const lora_frame *f = &n->ear.in[i];
    lora_frame as = settings(p);
    if (n->sends != NH_NEVER) {
        nh_note(p, "misses a frame, for it sends itself");
    } else if (f->outside) {
        /* Another one outside: how far they are from each other nobody has said. */
    } else if (!lora_follows(f, &as, nh_now(p) - NH_MS, least(p, f))) {
        complain(p, n, f, &as);
    } else {
        n->follows = (int8_t)i;
        n->hears = lora_ends(f);
    }
    plan(p, n);
}

static void hear(nh_part *p, node *n) {
    const lora_frame *f = &n->ear.in[n->follows];
    if (n->ear.spoiled[n->follows]) {
        nh_note(p, "a frame of %d bytes was damaged by another one, or broke off", f->size);
    } else {
        for (int i = 0; i < f->size; i++)
            nh_console(p, f->data[i]);
        nh_console(p, '\n');
    }
    n->follows = -1;
    n->hears = NH_NEVER;
}

static void power(nh_part *p, void *state, bool on) {
    node *n = state;
    (void)p;
    if (on) {
        n->sends = n->hears = NH_NEVER;
        n->follows = -1;
    }
}
static void wake(nh_part *p, void *state) {
    node *n = state;
    if (n->hears <= nh_now(p))
        hear(p, n);
    if (n->sends <= nh_now(p))
        n->sends = NH_NEVER;
    send_next(p, n);
    plan(p, n);
}
static void console(nh_part *p, void *state, uint8_t byte) {
    node *n = state;
    if (n->typed == TYPED) {
        nh_fault(p, "more than %d bytes typed ahead: 0x%02x is lost", TYPED, byte);
        return;
    }
    n->text[(n->first + n->typed++) % TYPED] = byte;
    n->lines += byte == '\n';
    send_next(p, n);
    plan(p, n);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    node *n = state;
    if (index != STIM_CONNECTED || value >= 0.5)
        return;
    /* Without power nothing is heard, and what it was sending breaks off unnoticed. */
    n->follows = -1;
    n->hears = NH_NEVER;
    n->typed = n->lines = n->first = 0;
    plan(p, n);
}

const nh_model lora_node = {
    .name = "lora_node",
    .state_size = sizeof(node),
    .power = power,
    .wake = wake,
    .console = console,
    .stimulus = stimulus,
    .radio = radio,
};
