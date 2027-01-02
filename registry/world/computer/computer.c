/* computer.c - a USB host with the drivers of a serial port and of a drive (drive.c), after USB 2.0 (chapters 5, 7, 8
 * and 9) and the class specification for abstract control models. It finds out what the device is, asks for nothing
 * that Linux does not ask for, and complains where Linux would give up.
 *
 * How many packets it fetches in a frame, and how long a port stays away whose device was reset, are measured with one
 * computer that runs Windows and a real ESP32-C3: 4096 bytes in 32.5 ms, and 0.5 to 0.6 s.
 *
 * It can go to sleep: then the bus is still, which a device sees after 3 ms, and nothing on it says whether the
 * computer sleeps or has crashed. Waking it over USB is left out.
 *
 * Simpler than a real one: no hubs, the bus is reset once where that Windows does it twice, 133 ms apart, it asks for
 * what the device says whether a program has the port open or not, and a device that has said nothing for 2 ms is asked
 * once in a frame and not all the time, so what it says then may come up to a millisecond later. */
#include <string.h>

#include "nh_model.h"

#include "drive.c"

#define FRAME NH_MS
#define DEBOUNCE (100 * NH_MS) /* 7.1.7.3 */
#define RESET (50 * NH_MS)     /* 7.1.7.5, of a root port */
#define RECOVERY (10 * NH_MS)
#define SETTLE (2 * NH_MS)  /* 9.2.6.3, after an address */
#define RESUME (20 * NH_MS) /* 7.1.7.7, as short as is allowed; RECOVERY comes after it */
/* A device begins its answer within 18 bits. Heard is only its end, after 64 bytes at the latest. */
#define ANSWER (200 * NH_US)
/* What is sent without an answer is over by then; only two packets fit into the queue. */
#define ALONE_TAKES (4 * NH_US)
#define TALKS (2 * NH_MS)
#define PATIENT (100 * NH_US) /* before something is said again after a NAK */
/* The longest transaction has to be over before the next frame. */
#define ROOM (80 * NH_US)
#define REQUEST (500 * NH_MS) /* 9.2.6.4: longest pause within a request */
/* From the first silence of a device in use until it is reset and asked again, which takes the rest of the 0.5 to 0.6 s
 */
#define GONE (450 * NH_MS)
/* A device that is there and cannot be understood is tried four times, one attempt 0.54 s after the other, whether it
 * seems to be of full or of low speed: so the logs of two computers with Linux, in bug 1565292 of Ubuntu, where that
 * took 2.1 s, and in a gist of splatch, 2.6 s with the port switched off and on halfway, which is left out here. */
#define ATTEMPT (540 * NH_MS)
enum { TRIES = 3, ATTEMPTS = 4, TYPED = 4096 };

typedef enum { ALONE, SETTLING, RESETTING, WAITING, ASKING, READY, ASLEEP, RESUMING, RECOVERING, GIVEN_UP } phase;

/* What is asked for, in this order */
typedef enum {
    FIRST_BYTES,
    ADDRESS,
    DEVICE,
    CONFIG_LENGTH,
    CONFIG,
    NAME,
    CONFIGURE,
    CODING,
    LINES,
    NOTHING_MORE,
    UNITS, /* of a drive, how many it has; and that one of its endpoints is to go on */
    GO_ON,
} question;

typedef enum { SETUP, DATA, STATUS } stage;

typedef struct host {
    phase phase;
    nh_time until; /* end of that phase */
    nh_time frame; /* start of the next one */
    uint32_t frames;
    int attempts;
    nh_time began; /* the last of them */

    /* A request at endpoint 0 */
    bool asks;
    question question;
    stage stage;
    uint8_t setup[8], reply[256];
    int count, packet; /* bytes so far, and most in a packet at endpoint 0 */
    bool toggle;
    nh_time since;

    /* A transaction */
    enum { QUIET, ASKED, TOLD } busy; /* waits for data, or for a handshake */
    int endpoint, tries;
    nh_time deadline, again; /* again: not before this time, after a NAK */

    /* The device */
    uint8_t address;
    uint16_t vendor, product;
    char name[64];
    int control, in, out, in_most, out_most; /* interface and endpoints */
    int fetched;                             /* packets of data in this frame */
    bool toggle_in, toggle_out, in_rests;    /* in_rests: nothing more in this frame */
    int lines;                               /* that it was told */
    bool away;                               /* no cable, and nothing pulls the wires down */
    bool held;                               /* it was sent into its loader and not yet restarted */

    uint8_t typed[TYPED];
    int first, waiting, sent;
    nh_time spoke; /* when the last data came */
    bool listens;  /* the next transaction asks for data, for both take turns */

    drive drive;
} host;

/* ------------------------------------------------------------------- packets */

static void put(nh_part *p, uint32_t pid, uint32_t token, const uint8_t *data, int length) {
    nh_msg m = {.id = pid | token << 8, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)length};
    for (int i = 0; i < length; i++)
        m.data[i] = data[i];
    nh_send(p, PORT_USB, &m);
}

static uint32_t token_of(const host *h, int endpoint) {
    return h->address | (uint32_t)endpoint << 7;
}

static void fetch(nh_part *p, host *h, int endpoint) {
    put(p, NH_USB_IN, token_of(h, endpoint), NULL, 0);
    h->busy = ASKED;
    h->endpoint = endpoint;
    h->deadline = nh_now(p) + ANSWER;
}

static void tell(nh_part *p, host *h, uint32_t pid, int endpoint, bool odd, const uint8_t *data, int length) {
    put(p, pid, token_of(h, endpoint), NULL, 0);
    put(p, odd ? NH_USB_DATA1 : NH_USB_DATA0, 0, data, length);
    h->busy = TOLD;
    h->endpoint = endpoint;
    h->deadline = nh_now(p) + ANSWER;
}

/* -------------------------------------------------------------------- phases */

static void to_phase(nh_part *p, host *h, phase next, nh_time length) {
    h->phase = next;
    h->until = length ? nh_now(p) + length : NH_NEVER;
    h->busy = QUIET;
    h->asks = false;
    h->tries = 0;
}

static void reset_bus(nh_part *p, host *h) {
    to_phase(p, h, RESETTING, RESET);
    h->began = nh_now(p);
    h->address = 0;
    h->packet = 8;
    h->lines = 0;
    h->drive.there = false;
    nh_drive(p, PIN_DP, NH_LOW);
    nh_drive(p, PIN_DM, NH_LOW);
}

/* It begins from the start, and after some attempts it leaves the device alone. */
static void fails(nh_part *p, host *h, const char *why) {
    if (h->phase == READY) {
        nh_note(p, "the %s is gone: the USB device %s", h->drive.there ? "drive" : "serial port", why);
        to_phase(p, h, SETTLING, GONE);
        h->waiting = 0;
        return;
    }
    if (++h->attempts < ATTEMPTS) {
        nh_time next = h->began + ATTEMPT, now = nh_now(p);
        nh_note(p, "the USB device %s; it is tried again", why);
        to_phase(p, h, SETTLING, next > now ? next - now : DEBOUNCE);
        return;
    }
    nh_fault(p, "no serial port over USB: the device %s", why);
    to_phase(p, h, GIVEN_UP, 0);
}

static bool wants_sleep(nh_part *p) {
    return nh_stimulus(p, STIM_ASLEEP) >= 0.5;
}

static void look(nh_part *p, host *h) {
    bool plugged = nh_stimulus(p, STIM_CONNECTED) >= 0.5;
    if (plugged == h->away) {
        h->away = !plugged;
        nh_tune(p, ELEM_RDP_OHMS, plugged ? 15e3 : 1e9);
        nh_tune(p, ELEM_RDM_OHMS, plugged ? 15e3 : 1e9);
    }
    bool there = plugged && (nh_level(p, PIN_DP) || nh_level(p, PIN_DM));
    if ((h->phase == RESETTING || h->phase == RESUMING) && plugged)
        return;
    if (h->phase == ASLEEP && plugged && !there)
        nh_fault(p, "the device leaves the bus while the computer sleeps: some computers wake up from that");
    if (h->phase == ASLEEP && there && !wants_sleep(p)) {
        to_phase(p, h, RESUMING, RESUME);
        nh_drive(p, PIN_DP, NH_LOW);
        nh_drive(p, PIN_DM, NH_HIGH);
        return;
    }
    if (there && h->phase == ALONE && !wants_sleep(p)) {
        h->attempts = 0;
        to_phase(p, h, SETTLING, DEBOUNCE);
    } else if (!there && h->phase != ALONE) {
        nh_drive(p, PIN_DP, NH_Z);
        nh_drive(p, PIN_DM, NH_Z);
        to_phase(p, h, ALONE, 0);
        h->waiting = 0;
    }
}

/* ------------------------------------------------------------------ requests */

static void ask(nh_part *p, host *h, int kind, int what, int value, int index, int length) {
    const uint8_t setup[8] = {(uint8_t)kind,  (uint8_t)what,         (uint8_t)value,  (uint8_t)(value >> 8),
                              (uint8_t)index, (uint8_t)(index >> 8), (uint8_t)length, (uint8_t)(length >> 8)};
    memcpy(h->setup, setup, sizeof setup);
    h->asks = true;
    h->stage = SETUP;
    h->count = 0;
    h->toggle = true;
    h->tries = 0;
    h->since = nh_now(p);
}

/* RTS is 2, DTR 1. What esptool does with the USB port of an Espressif chip: DTR alone, RTS alone, neither; and RTS
 * alone at the end. */
static int wanted_lines(nh_part *p, const host *h) {
    bool load = nh_stimulus(p, STIM_LOADER) >= 0.5;
    if (load)
        return h->held ? 0 : h->lines == 1 ? 2 : 1;
    if (h->held)
        return 2;
    return nh_stimulus(p, STIM_RESTART) >= 0.5 ? 2 : nh_stimulus(p, STIM_OPEN) >= 0.5 ? 3 : 0;
}

static void ask_lines(nh_part *p, host *h) {
    h->question = LINES;
    h->lines = wanted_lines(p, h);
    if (h->lines == 2)
        h->held = nh_stimulus(p, STIM_LOADER) >= 0.5;
    ask(p, h, 0x21, 0x22, h->lines, h->control, 0);
}

static void ask_next(nh_part *p, host *h) {
    switch (h->question) {
    case FIRST_BYTES:
        ask(p, h, 0x80, 6, 0x0100, 0, 8);
        break;
    case ADDRESS:
        ask(p, h, 0, 5, 1, 0, 0);
        break;
    case DEVICE:
        ask(p, h, 0x80, 6, 0x0100, 0, 18);
        break;
    case CONFIG_LENGTH:
        ask(p, h, 0x80, 6, 0x0200, 0, 9);
        break;
    case CONFIG:
        ask(p, h, 0x80, 6, 0x0200, 0, h->reply[2] | h->reply[3] << 8);
        break;
    case NAME:
        ask(p, h, 0x80, 6, 0x0300 | h->name[0], 0x0409, 255);
        break;
    case CONFIGURE:
        ask(p, h, 0, 9, 1, 0, 0);
        break;
    case CODING:
        ask(p, h, 0x21, 0x20, 0, h->control, 7);
        break;
    case LINES:
        ask_lines(p, h);
        break;
    case UNITS:
        ask(p, h, 0xa1, 0xfe, 0, h->control, 1);
        break;
    case GO_ON:
        ask(p, h, 0x02, 1, 0, h->in | 0x80, 0);
        break;
    case NOTHING_MORE:
        break;
    }
}

/* Finds the interface and the endpoints of a drive in a configuration: BOT, table 4.5. */
static bool is_drive(host *h) {
    bool here = false;
    h->in = h->out = 0;
    for (int at = 0; at + 1 < h->count && h->reply[at] >= 2; at += h->reply[at]) {
        const uint8_t *d = h->reply + at;
        int left = h->count - at;
        if (d[1] == 4 && left >= 9) {
            here = d[5] == 8 && d[6] == 6 && d[7] == 0x50;
            if (here)
                h->control = d[2];
        } else if (d[1] == 5 && left >= 7 && here && (d[3] & 3) == 2) {
            *(d[2] & 0x80 ? &h->in : &h->out) = d[2] & 15;
            *(d[2] & 0x80 ? &h->in_most : &h->out_most) = d[4] | (d[5] & 7) << 8;
        }
    }
    return h->in && h->out && h->in_most == 64 && h->out_most == 64;
}

/* Finds the interfaces and endpoints of a serial port in a configuration. */
static bool is_serial(host *h) {
    int class = 0, number = 0;
    h->in = h->out = 0;
    h->control = -1;
    for (int at = 0; at + 1 < h->count && h->reply[at] >= 2; at += h->reply[at]) {
        const uint8_t *d = h->reply + at;
        int left = h->count - at;
        if (d[1] == 4 && left >= 9) {
            class = d[5];
            number = d[2];
            if (class == 2 && d[6] == 2 && h->control < 0)
                h->control = number;
        } else if (d[1] == 5 && left >= 7 && class == 10 && (d[3] & 3) == 2) {
            int most = d[4] | (d[5] & 7) << 8;
            if (d[2] & 0x80 && !h->in) {
                h->in = d[2] & 15;
                h->in_most = most;
            } else if (!(d[2] & 0x80) && !h->out) {
                h->out = d[2];
                h->out_most = most;
            }
        }
    }
    return h->control >= 0 && h->in && h->out && h->in_most && h->out_most && h->in_most <= 64 && h->out_most <= 64;
}

static void answered(nh_part *p, host *h) {
    const uint8_t *r = h->reply;
    int name;
    h->asks = false;
    switch (h->question) {
    case FIRST_BYTES:
        h->packet = r[7];
        if (h->count < 8 || r[1] != 1 || (h->packet != 8 && h->packet != 16 && h->packet != 32 && h->packet != 64)) {
            fails(p, h, "describes itself with nonsense");
            return;
        }
        break;
    case ADDRESS:
        h->address = 1;
        h->question = DEVICE;
        to_phase(p, h, WAITING, SETTLE);
        return;
    case DEVICE:
        if (h->count < 18) {
            fails(p, h, "describes itself with too few bytes");
            return;
        }
        h->vendor = (uint16_t)(r[8] | r[9] << 8);
        h->product = (uint16_t)(r[10] | r[11] << 8);
        h->name[0] = (char)r[15];
        break;
    case CONFIG_LENGTH:
        if (h->count < 9 || r[3] || r[2] < 9) {
            fails(p, h, "has a configuration of less than 9 or more than 255 bytes");
            return;
        }
        break;
    case CONFIG:
        if (!is_serial(h) && !(h->drive.there = is_drive(h))) {
            nh_fault(p, "the USB device %04x:%04x has no serial port (CDC-ACM), and is no drive", h->vendor,
                     h->product);
            to_phase(p, h, GIVEN_UP, 0);
            return;
        }
        if (!h->name[0])
            h->question = NAME;
        break;
    case NAME:
        name = 0;
        for (int i = 2; i + 1 < h->count && name < (int)sizeof h->name - 1; i += 2)
            h->name[name++] = r[i + 1] || r[i] < ' ' || r[i] > '~' ? '?' : (char)r[i];
        h->name[name] = 0;
        break;
    case CONFIGURE:
        h->toggle_in = h->toggle_out = false;
        if (h->drive.there) {
            h->question = UNITS;
            ask_next(p, h);
            return;
        }
        break;
    case UNITS:
        h->attempts = 0;
        nh_note(p, "a drive of one unit: %04x:%04x %s", h->vendor, h->product, h->name);
        to_phase(p, h, READY, 0);
        simple(p, &h->drive, WHO);
        return;
    case GO_ON:
        h->toggle_in = false;
        h->drive.unhalts = false;
        return;
    case LINES:
        if (h->phase != READY) {
            h->attempts = 0;
            nh_note(p, "a serial port: %04x:%04x %s", h->vendor, h->product, h->name);
            to_phase(p, h, READY, 0);
        }
        return;
    default:
        break;
    }
    h->question++;
    ask_next(p, h);
}

/* The next packet of a request */
static void go_on(nh_part *p, host *h) {
    static const uint8_t coding[7] = {0x00, 0xc2, 0x01, 0, 0, 0, 8}; /* 115200 8N1 */
    bool in = h->setup[0] & 0x80;
    if (h->stage == SETUP)
        tell(p, h, NH_USB_SETUP, 0, false, h->setup, 8);
    else if (h->stage == DATA && !in)
        tell(p, h, NH_USB_OUT, 0, true, coding, sizeof coding);
    else if (h->stage == STATUS && in)
        tell(p, h, NH_USB_OUT, 0, true, NULL, 0);
    else
        fetch(p, h, 0);
}

static int asked_bytes(const host *h) {
    return h->setup[6] | h->setup[7] << 8;
}

/* ------------------------------------------------------------- what comes back */

/* It is a drive, but nothing can be read from it. */
static void useless(nh_part *p, host *h, const char *why) {
    nh_fault(p, "the drive %s", why);
    to_phase(p, h, GIVEN_UP, 0);
}

static void data_came(nh_part *p, host *h, const nh_msg *m) {
    bool odd = (m->id & 0xff) == NH_USB_DATA1;
    h->busy = QUIET;
    h->tries = 0;
    put(p, NH_USB_ACK, 0, NULL, 0);
    h->again = nh_now(p) + ALONE_TAKES;
    if (h->endpoint) {
        /* The same once more: the acknowledge was lost. */
        if (odd != h->toggle_in)
            return;
        h->toggle_in = !h->toggle_in;
        h->spoke = nh_now(p);
        if (h->drive.there) {
            h->drive.text = 0;
            const char *why = brought(p, &h->drive, m->data, m->length, h->in_most);
            for (int i = 0; i < h->drive.text; i++)
                nh_console(p, h->drive.data[i]);
            if (why)
                useless(p, h, why);
            return;
        }
        double most = nh_param(p, PARAM_PACKETS);
        h->in_rests = most > 0 && ++h->fetched >= most;
        for (int i = 0; i < m->length; i++)
            nh_console(p, m->data[i]);
        return;
    }
    if (odd != h->toggle)
        return;
    if (h->stage == STATUS) {
        answered(p, h);
        return;
    }
    h->toggle = !h->toggle;
    for (int i = 0; i < m->length && h->count < (int)sizeof h->reply; i++)
        h->reply[h->count++] = m->data[i];
    if (m->length < h->packet || h->count >= asked_bytes(h))
        h->stage = STATUS;
}

static void agreed(nh_part *p, host *h) {
    h->busy = QUIET;
    h->tries = 0;
    if (h->endpoint) {
        h->toggle_out = !h->toggle_out;
        if (h->drive.there) {
            h->drive.part = h->drive.asked ? BRINGS : REPORTS;
            return;
        }
        h->first = (h->first + h->sent) % TYPED;
        h->waiting -= h->sent;
        return;
    }
    if (h->stage == STATUS) {
        answered(p, h);
    } else if (h->stage == SETUP) {
        h->stage = asked_bytes(h) ? DATA : STATUS;
    } else {
        h->stage = STATUS;
        h->toggle = true;
    }
}

static void stalled(nh_part *p, host *h) {
    h->busy = QUIET;
    if (h->endpoint && h->drive.there && h->drive.part != COMMANDS && !h->drive.twice) {
        /* BOT 6.7.2: it has no data, or not so much; what became of the command follows. */
        h->drive.twice = h->drive.part == REPORTS;
        h->drive.part = REPORTS;
        h->drive.unhalts = true;
        return;
    }
    if (h->endpoint) {
        fails(p, h,
              h->drive.there ? "has stalled an endpoint of its drive" : "has stalled an endpoint of its serial port");
        return;
    }
    nh_note(p, "the USB device knows no request %02x %02x with the value %02x%02x", h->setup[0], h->setup[1],
            h->setup[3], h->setup[2]);
    /* Linux does without a name and without the settings of the line. */
    if (h->question == UNITS || h->question == NAME || h->question == CODING || h->question == LINES) {
        h->count = 0; /* of a name nothing is left then */
        answered(p, h);
        return;
    }
    fails(p, h, "refuses a request that every device has to know");
}

static void silent(nh_part *p, host *h) {
    h->busy = QUIET;
    if (++h->tries >= TRIES)
        fails(p, h, "does not answer");
}

/* -------------------------------------------------------------------- the day */

/* One transaction, if there is anything to do before the next frame. */
static void act(nh_part *p, host *h) {
    nh_time now = nh_now(p);
    if ((h->phase != ASKING && h->phase != READY) || h->busy != QUIET || now + ROOM > h->frame)
        return;
    if (h->phase == READY && !h->asks && h->drive.there && h->drive.unhalts) {
        h->question = GO_ON;
        ask_next(p, h);
    }
    if (h->phase == READY && !h->asks && !h->drive.there && h->lines != wanted_lines(p, h))
        ask_lines(p, h);
    if (h->asks && now - h->since > REQUEST) {
        fails(p, h, "takes more than 500 ms for a request");
        return;
    }
    if (now < h->again)
        return;
    if (h->asks) {
        go_on(p, h);
        return;
    }
    if (h->phase == READY && h->drive.there) {
        if (now < h->drive.pause || h->in_rests)
            return;
        if (now - h->drive.began > COMMAND)
            fails(p, h, "takes more than 20 s for a command to its drive");
        else if (h->drive.part == COMMANDS)
            tell(p, h, NH_USB_OUT, h->out, h->toggle_out, h->drive.command, COMMAND_BYTES);
        else
            fetch(p, h, h->in);
        return;
    }
    if (h->phase != READY || nh_stimulus(p, STIM_OPEN) < 0.5)
        return;
    if (h->waiting && (h->in_rests || !h->listens)) {
        h->listens = true;
        uint8_t data[64];
        h->sent = h->waiting < h->out_most ? h->waiting : h->out_most;
        for (int i = 0; i < h->sent; i++)
            data[i] = h->typed[(h->first + i) % TYPED];
        tell(p, h, NH_USB_OUT, h->out, h->toggle_out, data, h->sent);
    } else if (!h->in_rests) {
        h->listens = false;
        fetch(p, h, h->in);
    }
}

static bool has_frames(const host *h) {
    return h->phase == WAITING || h->phase == ASKING || h->phase == READY || h->phase == RECOVERING;
}

static void plan(nh_part *p, host *h) {
    nh_time next = h->until;
    if (has_frames(h)) {
        next = h->frame < next ? h->frame : next;
        if (h->busy != QUIET)
            next = h->deadline;
        else if (h->again > nh_now(p) && h->again < next)
            next = h->again;
    }
    nh_wake_at(p, next);
}

static void begin_frame(nh_part *p, host *h) {
    put(p, NH_USB_SOF, h->frames & 0x7ff, NULL, 0);
    h->frames++;
    h->frame += FRAME;
    h->in_rests = false;
    h->fetched = 0;
    h->again = nh_now(p) + ALONE_TAKES;
}

static void phase_over(nh_part *p, host *h) {
    h->until = NH_NEVER;
    if (h->phase == SETTLING) {
        if (nh_level(p, PIN_DM)) {
            h->began = nh_now(p);
            fails(p, h, "pulls up D- and not D+: one of low speed, or the wires are swapped");
            return;
        }
        reset_bus(p, h);
    } else if (h->phase == RESETTING) {
        nh_drive(p, PIN_DP, NH_Z);
        nh_drive(p, PIN_DM, NH_Z);
        h->question = FIRST_BYTES;
        to_phase(p, h, WAITING, RECOVERY);
        h->frame = nh_now(p);
    } else if (h->phase == RESUMING) {
        nh_drive(p, PIN_DP, NH_Z);
        nh_drive(p, PIN_DM, NH_Z);
        to_phase(p, h, RECOVERING, RECOVERY);
        h->frame = nh_now(p);
    } else if (h->phase == RECOVERING) {
        to_phase(p, h, READY, 0);
    } else if (h->phase == WAITING && !nh_level(p, PIN_DP)) {
        to_phase(p, h, ALONE, 0); /* it was pulled out during the reset */
    } else if (h->phase == WAITING) {
        to_phase(p, h, ASKING, 0);
        ask_next(p, h);
    }
}

static void wake(nh_part *p, void *state) {
    host *h = state;
    nh_time now = nh_now(p);
    if (h->busy != QUIET && h->deadline <= now)
        silent(p, h);
    if (h->until <= now)
        phase_over(p, h);
    if (h->phase == READY && h->busy == QUIET && !h->asks && wants_sleep(p))
        to_phase(p, h, ASLEEP, 0);
    if (has_frames(h) && h->busy == QUIET && h->frame <= now)
        begin_frame(p, h);
    act(p, h);
    plan(p, h);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    host *h = state;
    uint32_t pid = m->id & 0xff;
    (void)port;
    if (m->flags & NH_BAD || h->busy == QUIET)
        return; /* a damaged one is as good as none */
    if (h->busy == ASKED && (pid == NH_USB_DATA0 || pid == NH_USB_DATA1)) {
        data_came(p, h, m);
    } else if (h->busy == TOLD && pid == NH_USB_ACK) {
        agreed(p, h);
    } else if (pid == NH_USB_NAK) {
        if (h->endpoint && h->busy == ASKED && nh_now(p) - h->spoke > TALKS)
            h->in_rests = true;
        else
            h->again = nh_now(p) + (h->busy == ASKED ? PATIENT / 5 : PATIENT);
        h->busy = QUIET;
        h->tries = 0;
    } else if (pid == NH_USB_STALL) {
        stalled(p, h);
    }
    act(p, h);
    plan(p, h);
}

static void power(nh_part *p, void *state, bool on) {
    host *h = state;
    if (!on)
        return;
    h->until = h->frame = NH_NEVER;
    look(p, h);
    plan(p, h);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    host *h = state;
    (void)pin, (void)high;
    look(p, h);
    plan(p, h);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    host *h = state;
    (void)index, (void)value;
    look(p, h);
    act(p, h);
    plan(p, h);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    host *h = state;
    if (h->phase != READY || nh_stimulus(p, STIM_OPEN) < 0.5) {
        nh_note(p, "0x%02x typed while no serial port is open", byte);
        return;
    }
    if (h->waiting == TYPED) {
        nh_fault(p, "more than %d bytes typed ahead: 0x%02x is lost", TYPED, byte);
        return;
    }
    h->typed[(h->first + h->waiting++) % TYPED] = byte;
    nh_wake_at(p, nh_now(p)); /* together with the rest of what is typed now */
}

const nh_model computer = {
    .name = "computer",
    .state_size = sizeof(host),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .heard = heard,
    .console = console,
};
