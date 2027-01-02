/* hal_loader.c - registry/firmware/bus-loader: a hub brings a board another program, and the supply or the bus
 * fails while it does. Both halves are the ones of the package. The loader runs on the model of the chip; what
 * it starts is played by application(), for the images here hold no code. */
#include "bus_loader.h"
#include "hal_timer.h"
#include "program.h"

#include <stdlib.h>
#include <stm32_io.h>
#include <string.h>

BUS_LOADER(HAL_CAN(PA12, PA11, FDCAN1), 1000000, 5000000, 1);

/* The hub has another CPU, which takes no time here. */
static int hub_sends(hal_can bus, const hal_can_frame *f);
static uint32_t hub_millis(void);
#define hal_can_send hub_sends
#define hal_millis hub_millis
#include "bus_update.c"
#undef hal_can_send
#undef hal_millis

void loader_main(void);
program_handler loader_SysTick_Handler, loader_FDCAN1_IT0_IRQHandler, SysTick_Handler, FDCAN1_IT0_IRQHandler;

#define PORT (NH_CHIP_PORT + 16)
enum { FDCAN1_IT0 = 21, HEAD = 512, PAGE = 2048, LARGEST = 29 * PAGE };
enum { LOADER = 0x2000, PROGRAM_AT = 0x2000, STAGED_AT = 33 * PAGE, STORE_AT = 62 * PAGE };

/* ------------------------------------------------------------- images */

typedef struct image {
    uint32_t bytes;
    uint8_t all[LARGEST];
} image;

/* As in the table of the standard: bit by bit, the lowest first */
static uint32_t crc_of(const uint8_t *from, uint32_t n) {
    uint32_t sum = ~0u;
    for (uint32_t i = 0; i < 8 * n; i++)
        sum = sum >> 1 ^ ((sum ^ from[i / 8] >> i % 8) & 1 ? 0xedb88320 : 0);
    return ~sum;
}

static void seal(image *m) {
    uint32_t crc = crc_of(m->all + 8, m->bytes - 8);
    memcpy(m->all + 4, &crc, 4);
}
static void image_of(image *m, uint32_t version, uint32_t bytes) {
    uint32_t seed = version;
    m->bytes = bytes;
    for (uint32_t i = 0; i < bytes; i++)
        m->all[i] = (uint8_t)random_below(&seed, 256);
    loader_head h = {.magic = LOADER_MAGIC, .bytes = bytes, .version = version, .is_for = LOADER_IS_FOR};
    memcpy(m->all, &h, sizeof h);
    memcpy(m->all + HEAD, rig_flash(), 4 * 118); /* the vectors that entered() knows */
    seal(m);
}
static bool stands(uint32_t at, const image *m) {
    return !memcmp(rig_flash() + at, m->all, m->bytes);
}

static image old, new;
static uint8_t pages_of_loader[LOADER];

/* ------------------------------------------------------------- the bus */

static struct {
    bus_update job;
    bool works;
    int state;
    hal_can_frame queue[3]; /* as deep as that of an STM32G4 */
    int queued;
    nh_time busy; /* the bus, until then */
    bool torn;    /* the cable */
    uint32_t seed, spoils, frames;
    uint8_t speaks; /* another protocol, if not 0 */
    loader_status said, refused;
} hub;

static uint32_t hub_millis(void) {
    return (uint32_t)(bench_now(b) / NH_MS);
}
static int hub_sends(hal_can bus, const hal_can_frame *f) {
    (void)bus;
    if (hub.queued == 3)
        return HAL_EFULL;
    hub.queue[hub.queued] = *f;
    if (hub.speaks)
        hub.queue[hub.queued].data[1] = hub.speaks;
    hub.queued++;
    return 0;
}

/* About: 40 bits of the head and the end at 1 Mbit/s; data, checksum and stuffed bits at 5 Mbit/s */
static nh_time lasts(int length) {
    return 40 * NH_US + (length * 8 + 30) * 6 / 5 * 200 * NH_NS;
}

/* One frame at a time. The node has the higher identifier, so the hub goes first. */
static void bus_goes(void *arg) {
    (void)arg;
    at(bench_now(b) + 100 * NH_US, bus_goes, NULL);
    if (hub.works && !hub.state)
        hub.state = bus_update_step(&hub.job);
    if (bench_now(b) < hub.busy)
        return;
    bool on = rig_is_on() && bench_listens(b, PORT);
    if (hub.queued) {
        const hal_can_frame *f = &hub.queue[0];
        hub.busy = bench_now(b) + lasts(f->length);
        if (!on || hub.torn)
            return; /* nobody says that he has it: once more */
        nh_msg m = {
            .id = f->id, .flags = NH_EXTENDED | NH_FD, .length = f->length, .bit_ps = 1000000, .fast_ps = 200000};
        memcpy(m.data, f->data, f->length);
        hub.frames++;
        /* An error that no checksum of the bus sees, or a node that has lost it */
        if (hub.spoils && !random_below(&hub.seed, hub.spoils)) {
            if (random_below(&hub.seed, 2))
                m.length = 0;
            else
                m.data[4 + random_below(&hub.seed, 60)] ^= 1u << random_below(&hub.seed, 8);
        }
        if (m.length)
            bench_tell(b, PORT, &m);
        memmove(hub.queue, hub.queue + 1, sizeof hub.queue - sizeof hub.queue[0]);
        hub.queued--;
        return;
    }
    const nh_msg *m = on && !hub.torn ? bench_sending(b, PORT) : NULL;
    if (!m)
        return;
    CHECK(m->flags == (NH_EXTENDED | NH_FD) && m->fast_ps == 200000);
    hal_can_frame f = {.id = m->id, .extended = true, .fd = true, .fast = true, .length = m->length};
    memcpy(f.data, m->data, m->length);
    hub.busy = bench_now(b) + lasts(f.length);
    bench_over(b, PORT, true);
    uint32_t serial;
    CHECK(bus_update_status(&f, &serial, &hub.said) && serial == loader_serial());
    if (hub.said.error)
        hub.refused = hub.said;
    if (hub.works)
        CHECK(bus_update_heard(&hub.job, &f));
}

/* ------------------------------------------------------------- the board */

static struct {
    bool loader; /* whose handlers are asked */
    int starts;  /* of the program */
    uint32_t version;
    bool goes_on; /* the test has only looked at something: the program is where it was */
    enum { WORKS, HANGS, CRASHES } program;
} board;

static program_handler *vectors(int irq) {
    if (irq == -1)
        return board.loader ? loader_SysTick_Handler : SysTick_Handler;
    CHECK(irq == FDCAN1_IT0);
    return board.loader ? loader_FDCAN1_IT0_IRQHandler : FDCAN1_IT0_IRQHandler;
}

static bool (*enough)(void);

static void application(void) {
    if (board.program == CRASHES) {
        hal_init();
        io_put(0xe000ed0c, 0x05fa0004); /* SYSRESETREQ */
        io_sleep();
    }
    if (board.program == HANGS)
        for (;; hal_cycles())
            run_for(NH_MS);
    hal_can bus = loader_runs_with.bus;
    if (!board.goes_on) {
        hal_init();
        CHECK(!hal_can_init(bus, 1000000, 5000000) && !loader_listen());
    }
    while (!enough()) {
        hal_can_frame f;
        while (hal_can_get(bus, &f)) {
            loader_word word = loader_heard(&f);
            CHECK(word != LOADER_NOT_MINE);
            if (word == LOADER_ASKED)
                loader_enter();
        }
        loader_well();
        hal_idle();
    }
}

/* What is started has to be one of the two programs, whole, at any time. */
static void check_program(void) {
    CHECK(program_launched() == 0x08002200);
    CHECK(!memcmp(rig_flash(), pages_of_loader, LOADER)); /* never written by it */
    CHECK(!(get(RCC_CR) & BIT(24)));                      /* the clock is that of a reset */
    memcpy(&board.version, rig_flash() + PROGRAM_AT + 12, 4);
    CHECK(stands(PROGRAM_AT, board.version == 1 ? &old : &new));
}

/* The board lives until `enough` says so while its program runs, or its supply fails. */
static program_end lives(void) {
    for (;;) {
        program_end end = PROGRAM_LAUNCHED;
        if (!board.goes_on) {
            board.loader = true;
            end = program_runs_until(loader_main);
        }
        if (end == PROGRAM_LAUNCHED) {
            if (!board.goes_on) {
                check_program();
                board.starts++;
            }
            board.loader = false;
            end = program_runs_until(application);
        }
        board.goes_on = end == PROGRAM_RETURNED;
        CHECK(end != PROGRAM_LAUNCHED);
        if (end != PROGRAM_RESET)
            return end;
    }
}

static void board_new(void) {
    memset(&hub, 0, sizeof hub);
    memset(&board, 0, sizeof board);
    program_vectors = vectors;
    rig_new();
    bench_param(b, PARAM_HSE, 8e6);
    bench_wire(b, PIN_PA11, NH_HIGH);
    image_of(&old, 1, 5 * PAGE + 24);
    image_of(&new, 2, 3 * PAGE + 1000);
    memcpy(rig_flash() + PROGRAM_AT, old.all, old.bytes);
    memset(rig_flash() + STORE_AT, 0x5a, 2 * PAGE);
    memcpy(pages_of_loader, rig_flash(), LOADER);
    rig_on();
    at(0, bus_goes, NULL);
}

static void update_begins(const image *m) {
    hub.state = 0;
    hub.works = true;
    CHECK(!bus_update_begin(&hub.job, (hal_can){0}, loader_serial(), m->all, m->bytes));
}

static nh_time until;
static bool time_is_up(void) {
    return bench_now(b) >= until;
}
static bool hub_is_ready(void) {
    return hub.state;
}

static void lives_for(nh_time t) {
    until = bench_now(b) + t;
    enough = time_is_up;
    CHECK(lives() == PROGRAM_RETURNED);
}

/* ------------------------------------------------------------- the tests */

TEST(starts_the_program) {
    board_new();
    lives_for(20 * NH_S); /* the watchdog is content */
    CHECK(board.starts == 1 && board.version == 1);
}

TEST(brings_a_program) {
    board_new();
    lives_for(5 * NH_MS);
    update_begins(&new);
    enough = hub_is_ready;
    nh_time begun = bench_now(b);
    CHECK(lives() == PROGRAM_RETURNED && hub.state == 1);
    CHECK(board.version == 2 && board.starts == 2 && stands(STAGED_AT, &new));
    CHECK(bench_now(b) - begun < 700 * NH_MS);
    /* And back again, to a longer one */
    update_begins(&old);
    CHECK(lives() == PROGRAM_RETURNED && hub.state == 1 && board.version == 1);
    /* The same once more is not written. */
    memset(rig_flash() + STORE_AT - PAGE, 0, 8);
    update_begins(&old);
    CHECK(lives() == PROGRAM_RETURNED && hub.state == 1 && board.version == 1);
    for (uint32_t i = 0; i < 2 * PAGE; i++)
        CHECK(rig_flash()[STORE_AT + i] == 0x5a);
}

TEST(the_largest) {
    board_new();
    lives_for(5 * NH_MS);
    image_of(&new, 2, LARGEST);
    update_begins(&new);
    enough = hub_is_ready;
    nh_time begun = bench_now(b);
    CHECK(lives() == PROGRAM_RETURNED && hub.state == 1 && board.version == 2);
    CHECK_NEAR((double)(bench_now(b) - begun) / NH_S, 2.7, 0.3); /* as bus_update.h says */
}

/* None of these gets as far as the program. */
TEST(refuses) {
    static image wrong;
    board_new();
    lives_for(5 * NH_MS);
    enough = hub_is_ready;
    for (int at = 16; at <= 40; at += 24) { /* the board, the chip */
        wrong = new;
        memcpy(wrong.all + at, "another", 8);
        seal(&wrong);
        update_begins(&wrong);
        CHECK(lives() == PROGRAM_RETURNED && hub.state == HAL_ERANGE);
    }
    wrong = new;
    wrong.all[3000] ^= 4;
    update_begins(&wrong);
    enough = hub_is_ready;
    /* The loader goes on for 10 seconds, then the old program does. */
    CHECK(lives() == PROGRAM_RETURNED && hub.state == HAL_EDATA && board.version == 1);
    CHECK(bus_update_begin(&hub.job, (hal_can){0}, 1, new.all + 8, new.bytes - 8) == HAL_EDATA);
    CHECK(bus_update_begin(&hub.job, (hal_can){0}, 1, new.all, new.bytes - 8) == HAL_EDATA);
    CHECK(bus_update_begin(&hub.job, (hal_can){0}, 1, new.all, new.bytes - 7) == HAL_OK);
    CHECK(stands(PROGRAM_AT, &old));
}

/* A loader stays for ever, and the hub may be a later one. What it finds out by, HELLO, ENTER and STATUS, goes on; the
 * rest would mean something else. */
TEST(another_protocol) {
    for (int speaks = 0; speaks < 256; speaks += 51) {
        board_new();
        lives_for(5 * NH_MS);
        hub.speaks = (uint8_t)speaks;
        update_begins(&new);
        enough = hub_is_ready;
        CHECK(lives() == PROGRAM_RETURNED);
        CHECK(hub.said.protocol == 1);
        if (!speaks) {
            CHECK(hub.state == 1 && board.version == 2);
            continue;
        }
        CHECK(hub.state == HAL_ERANGE && board.version == 1 && stands(PROGRAM_AT, &old));
        CHECK(hub.refused.error == 6 && hub.refused.protocol == 1 && hub.refused.flags & LOADER_RUNS);
        for (uint32_t i = 0; i < 2 * PAGE; i++)
            CHECK(rig_flash()[STAGED_AT + i] == 0xff);
    }
}

/* The supply fails at any moment, once or many times. The board always has a program, and the hub finishes. */
TEST(the_supply_fails) {
    uint32_t seed = 5;
    int cut[3] = {0};
    for (int i = 0; i < 24; i++) {
        board_new();
        update_begins(&new);
        enough = hub_is_ready;
        for (;;) {
            program_cut_at(bench_now(b) + (1 + random_below(&seed, 700000)) * NH_US);
            program_end end = lives();
            if (end == PROGRAM_RETURNED)
                break;
            bool new_is = stands(PROGRAM_AT, &new), old_is = stands(PROGRAM_AT, &old);
            CHECK(new_is || old_is || stands(STAGED_AT, &new));
            cut[new_is ? 2 : old_is ? 0 : 1]++;
            run_for(random_below(&seed, 200) * NH_MS);
            rig_on();
        }
        CHECK(hub.state == 1 && board.version == 2);
    }
    CHECK(cut[0] > 4 && cut[1] > 4 && cut[2] > 4);
}

/* Frames get lost, and some are wrong although nobody has seen it. */
TEST(a_bad_bus) {
    int done = 0, damaged = 0;
    for (uint32_t i = 0; i < 16; i++) {
        board_new();
        hub.seed = i + 1;
        hub.spoils = 20 + 25 * i;
        update_begins(&new);
        enough = hub_is_ready;
        CHECK(lives() == PROGRAM_RETURNED);
        CHECK(hub.state == 1 || hub.state == HAL_EDATA || hub.state == HAL_ERANGE);
        CHECK(board.version == (hub.state == 1 ? 2 : 1));
        done += hub.state == 1;
        damaged += hub.state != 1;
    }
    CHECK(done > 3 && damaged > 3);
}

static void tears(void *arg) {
    (void)arg;
    hub.torn = !hub.torn;
}
TEST(the_cable_is_torn) {
    board_new();
    update_begins(&new);
    at(bench_now(b) + 80 * NH_MS, tears, NULL);
    at(bench_now(b) + 5 * NH_S, tears, NULL);
    enough = hub_is_ready;
    CHECK(lives() == PROGRAM_RETURNED && hub.state == 1 && board.version == 2);
    board_new();
    update_begins(&new);
    at(bench_now(b) + 80 * NH_MS, tears, NULL);
    CHECK(lives() == PROGRAM_RETURNED && hub.state == HAL_ETIMEOUT);
    CHECK(board.version == 1 && stands(PROGRAM_AT, &old)); /* which has started again by itself */
}

/* A program that is whole, but does not run */
static void mended(void *arg) {
    (void)arg;
    CHECK(board.starts == 2 && board.version == 2);
    board.program = WORKS;
    update_begins(&old);
}
static void it_fails(void *arg) {
    board.program = *(int *)arg;
}
static void it_does_not_run(int how) {
    board_new();
    update_begins(&new);
    at(bench_now(b) + 200 * NH_MS, it_fails, &how);
    at(bench_now(b) + 40 * NH_S, mended, NULL);
    until = bench_now(b) + 50 * NH_S;
    enough = time_is_up;
    CHECK(lives() == PROGRAM_RETURNED);
    CHECK(hub.state == 1 && board.version == 1 && board.starts == 3);
}

TEST(a_program_that_hangs) {
    it_does_not_run(HANGS);
}
/* Its handler for faults starts it anew, again and again. */
TEST(a_program_that_crashes) {
    it_does_not_run(CRASHES);
}

int main(void) {
    RUN(starts_the_program);
    RUN(brings_a_program);
    RUN(the_largest);
    RUN(refuses);
    RUN(another_protocol);
    RUN(the_supply_fails);
    RUN(a_bad_bus);
    RUN(the_cable_is_torn);
    RUN(a_program_that_hangs);
    RUN(a_program_that_crashes);
    return verdict();
}
