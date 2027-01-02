/* bus_update.c - see bus_update.h. */
#include "hal.h"
#ifdef HAL_HAS_CAN
#include "bus_update.h"

enum { ENTERING, BEGINNING, SENDING, INSTALLING, STARTING };
/* Milliseconds without an answer after which it is asked again. To erase a page takes 25 at the most. While it
 * installs a program, up to 1.5 s, the loader hears nothing; to hear the request twice does no harm. */
enum { PATIENCE = 60, PATIENCE_INSTALLING = 250, GIVES_UP = 10000 };
enum { LOADER_BYTES = 8192, SMALLEST = 512 };

static void put32(uint8_t *to, uint32_t value) {
    for (int i = 0; i < 4; i++)
        to[i] = (uint8_t)(value >> 8 * i);
}
static uint32_t get32(const uint8_t *from) {
    return from[0] | (uint32_t)from[1] << 8 | (uint32_t)from[2] << 16 | (uint32_t)from[3] << 24;
}

static void frame_to(hal_can_frame *f, uint32_t serial, uint8_t what, uint8_t length) {
    f->id = LOADER_TO_NODE | serial;
    f->extended = f->fd = f->fast = true;
    f->remote = false;
    f->length = length;
    for (int i = 0; i < length; i++)
        f->data[i] = 0;
    f->data[0] = what;
    f->data[1] = LOADER_PROTOCOL;
}

static int say(const bus_update *u, uint8_t what) {
    hal_can_frame f;
    frame_to(&f, u->serial, what, 8);
    return hal_can_send(u->bus, &f);
}

static int say_begin(const bus_update *u) {
    hal_can_frame f;
    frame_to(&f, u->serial, LOADER_BEGIN, 64);
    put32(f.data + 4, u->bytes);
    put32(f.data + 8, u->crc);
    for (int i = 12; i < 16 + LOADER_NAMES; i++)
        f.data[i] = u->image[i]; /* version and names stand there in the head, too */
    return hal_can_send(u->bus, &f);
}

/* One frame of the window; what the image lacks to a double word is erased flash. */
static int say_data(const bus_update *u) {
    hal_can_frame f;
    frame_to(&f, u->serial, LOADER_DATA, 64);
    put32(f.data + 4, u->until);
    for (uint32_t i = 0; i < LOADER_CHUNK; i++)
        f.data[8 + i] = u->until + i < u->there ? u->image[u->until + i] : 0xff;
    return hal_can_send(u->bus, &f);
}

int bus_update_begin(bus_update *u, hal_can bus, uint32_t serial, const uint8_t *image, uint32_t bytes) {
    if (bytes > LOADER_BYTES + SMALLEST && get32(image) != LOADER_MAGIC) {
        image += LOADER_BYTES;
        bytes -= LOADER_BYTES;
    }
    /* The length is one in double words, which the file need not fill. */
    if (bytes <= SMALLEST || get32(image) != LOADER_MAGIC || get32(image + 8) != ((bytes + 7) & ~7u))
        return HAL_EDATA;
    *u = (bus_update){.bus = bus,
                      .serial = serial,
                      .image = image,
                      .bytes = get32(image + 8),
                      .there = bytes,
                      .crc = get32(image + 4)};
    u->heard = hal_millis();
    return 0;
}

static void phase(bus_update *u, uint8_t next) {
    u->phase = next;
    u->asked = false;
}

static int fails(const loader_status *s) {
    switch (s->error) {
    case LOADER_WRONG_BOARD:
    case LOADER_TOO_LARGE:
    case LOADER_OTHER_PROTOCOL:
        return HAL_ERANGE;
    case LOADER_DAMAGED:
        return HAL_EDATA;
    case LOADER_FLASH_BAD:
        return HAL_EBUS;
    default:
        return 0;
    }
}

bool bus_update_heard(bus_update *u, const hal_can_frame *frame) {
    uint32_t serial;
    loader_status s;
    if (!bus_update_status(frame, &serial, &s) || serial != u->serial)
        return false;
    u->heard = hal_millis();
    bool ours = s.flags & LOADER_SOUND && s.crc == u->crc;
    if (!(s.flags & LOADER_RUNS)) {
        if (u->phase == STARTING && ours)
            u->result = 1;
        else if (u->phase != ENTERING)
            phase(u, ENTERING); /* the board has started anew meanwhile */
        return true;
    }
    switch (u->phase) {
    case ENTERING:
        phase(u, BEGINNING);
        break;
    case STARTING:
        if (s.flags & LOADER_HUNG)
            u->result = HAL_ENACK;
        else
            phase(u, STARTING); /* it has not heard it */
        break;
    default:
        u->result = fails(&s);
        if (u->result)
            break;
        if (s.error == LOADER_INCOMPLETE || (u->phase == SENDING && !s.next && u->until)) {
            phase(u, BEGINNING); /* it knows nothing of this image, for its supply was off */
        } else if (u->phase == INSTALLING) {
            if (ours)
                phase(u, STARTING);
        } else {
            u->phase = SENDING;
            u->next = u->until = s.next;
            u->sent = u->heard;
            if (u->next >= u->bytes)
                phase(u, INSTALLING);
        }
    }
    return true;
}

int bus_update_step(bus_update *u) {
    uint32_t now = hal_millis();
    if (u->result)
        return u->result;
    if (now - u->heard > GIVES_UP)
        return u->result = HAL_ETIMEOUT;
    if (u->phase == SENDING) {
        enum { WINDOW = LOADER_WINDOW * LOADER_CHUNK };
        uint32_t end = (u->next / WINDOW + 1) * WINDOW;
        end = end < u->bytes ? end : u->bytes;
        while (u->until < end && !say_data(u)) {
            u->until += LOADER_CHUNK;
            u->sent = now;
        }
        if (now - u->sent > PATIENCE) {
            say(u, LOADER_HELLO); /* the answer says what is missing */
            u->sent = now;
        }
        return 0;
    }
    if (u->asked && now - u->sent < (u->phase == INSTALLING ? PATIENCE_INSTALLING : PATIENCE))
        return 0;
    switch (u->phase) {
    case ENTERING:
        say(u, LOADER_ENTER);
        break;
    case BEGINNING:
        say_begin(u);
        break;
    case INSTALLING:
        say(u, LOADER_INSTALL);
        break;
    default:
        /* The loader does not answer to the first, the program that begins then to the second. */
        say(u, u->asked ? LOADER_HELLO : LOADER_START);
    }
    u->asked = true;
    u->sent = now;
    return 0;
}

int bus_update_ask(hal_can bus) {
    hal_can_frame f;
    frame_to(&f, 0, LOADER_HELLO, 8);
    return hal_can_send(bus, &f);
}

bool bus_update_status(const hal_can_frame *frame, uint32_t *serial, loader_status *status) {
    if (!frame->extended || (frame->id & ~LOADER_SERIAL) != LOADER_FROM_NODE || frame->length < 64 ||
        frame->data[0] != LOADER_STATUS)
        return false;
    *serial = frame->id & LOADER_SERIAL;
    status->flags = frame->data[1];
    status->error = frame->data[2];
    status->protocol = frame->data[3];
    status->next = get32(frame->data + 4);
    status->version = get32(frame->data + 8);
    status->crc = get32(frame->data + 12);
    for (int i = 0; i < LOADER_NAMES; i++)
        ((char *)&status->is_for)[i] = (char)frame->data[16 + i];
    return true;
}
#endif
