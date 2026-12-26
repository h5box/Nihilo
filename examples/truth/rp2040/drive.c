/* drive.c - USB Mass Storage Class, Bulk-Only Transport 1.0 (BOT), on the unit of the RP2040 (DS 4.1), with a file
 * system FAT12 that is put together as it is read. Nothing can be written.
 *
 * A single loop asks the unit what has happened: no interrupts, and none of its aborts (RP2040-E2). */
#include "drive.h"
#include "board.h"
#include "rp2040.h"

/* ------------------------------------------------------------ the medium */

/* Small enough for FAT12, whose limit is 4084 clusters; a cluster is a sector. */
enum { SECTOR = 512, SECTORS = 2048, FAT_SECTORS = 7, NAMES = 64, TABLE = 1, ROOT = TABLE + 2 * FAT_SECTORS };
enum { DATA = ROOT + NAMES * 32 / SECTOR };

static const char *file;
static uint32_t file_bytes;

/* So long after somebody has read the whole file the chip is the drive again that takes the next program, and nobody
 * needs to press a button for that. */
#ifndef BACK_AFTER_MS
#define BACK_AFTER_MS 0
#endif
static bool read_out;
static uint32_t read_out_at;

static void put16(uint8_t *to, uint32_t v) {
    to[0] = (uint8_t)v;
    to[1] = (uint8_t)(v >> 8);
}
static void put32(uint8_t *to, uint32_t v) {
    put16(to, v);
    put16(to + 2, v >> 16);
}
static void copy(uint8_t *to, const void *from, uint32_t n) {
    for (const uint8_t *b = from; n--;)
        *to++ = *b++;
}

/* Entry `n` of the table of clusters: the file lies in one piece from cluster 2 on. */
static uint32_t chain(uint32_t n) {
    uint32_t clusters = (file_bytes + SECTOR - 1) / SECTOR;
    return n == 0 ? 0xff8 : n == 1 ? 0xfff : n - 2 >= clusters ? 0 : n - 1 == clusters ? 0xfff : n + 1;
}

static uint8_t sector[SECTOR] __attribute__((aligned(4)));

static void make_sector(uint32_t n) {
    static const uint8_t begins[] = {0xeb, 0x3c, 0x90, 'N', 'I', 'H', 'I', 'L', 'O', ' ', ' '};
    static const uint8_t names[2][12] = {"RP2040-TRUE", "RESULT  TXT"};
    enum { DATE = (2026 - 1980) << 9 | 12 << 5 | 26 };
    for (uint32_t i = 0; i < SECTOR; i++)
        sector[i] = 0;
    if (n == 0) {
        copy(sector, begins, sizeof begins);
        put16(sector + 11, SECTOR);
        sector[13] = 1;
        put16(sector + 14, TABLE);
        sector[16] = 2;
        put16(sector + 17, NAMES);
        put16(sector + 19, SECTORS);
        sector[21] = 0xf8;
        put16(sector + 22, FAT_SECTORS);
        put16(sector + 24, 63); /* tracks and heads, which nobody has */
        put16(sector + 26, 1);
        sector[36] = 0x80;
        sector[38] = 0x29;
        put32(sector + 39, 0x20402040);
        copy(sector + 43, names[0], 11);
        copy(sector + 54, "FAT12   ", 8);
        sector[510] = 0x55;
        sector[511] = 0xaa;
    } else if (n < ROOT) {
        uint32_t first = (n - TABLE) % FAT_SECTORS * SECTOR;
        for (uint32_t i = 0; i < SECTOR; i++) {
            uint32_t at = first + i, pair = at / 3 * 2, two = chain(pair) | chain(pair + 1) << 12;
            sector[i] = (uint8_t)(two >> 8 * (at % 3));
        }
    } else if (n == ROOT) {
        copy(sector, names[0], 11);
        sector[11] = 0x08;
        put16(sector + 24, DATE);
        copy(sector + 32, names[1], 11);
        sector[32 + 11] = 0x21; /* can only be read, and not yet put into an archive */
        put16(sector + 32 + 16, DATE);
        put16(sector + 32 + 18, DATE);
        put16(sector + 32 + 24, DATE);
        put16(sector + 32 + 26, file_bytes ? 2 : 0);
        put32(sector + 32 + 28, file_bytes);
    } else if (n >= DATA && (n - DATA) * SECTOR < file_bytes) {
        uint32_t from = (n - DATA) * SECTOR, left = file_bytes - from;
        copy(sector, file + from, left < SECTOR ? left : SECTOR);
        if (left <= SECTOR) {
            read_out = true;
            read_out_at = hal_millis();
        }
    }
}

/* --------------------------------------------------------------- the unit */

#define SHARED(offset) (0x50100000u + (offset))
#define CONTROL_REGISTER(e) SHARED(4 * (e))
#define BUFFER_CONTROL(e) SHARED(0x80 + 4 * (e))
#define USB(offset) (0x50110000u + (offset))
#define ADDR_ENDP USB(0x00)
#define MAIN_CTRL USB(0x40)
#define SIE_CTRL USB(0x4c)
#define SIE_STATUS USB(0x50)
#define SETUP_REC BIT(17)
#define BUS_RESET BIT(19)
#define BUFF_STATUS USB(0x58)
#define EP_STALL_ARM USB(0x68)
#define USB_MUXING USB(0x74)
#define USB_PWR USB(0x78)
#define FULL BIT(15)
#define DATA1 BIT(13)
#define STALL BIT(11)
#define AVAILABLE BIT(10)

/* In the order of BUFF_STATUS */
enum { ANSWER, REQUEST, TO_HOST, FROM_HOST, ENDPOINTS };
enum { PACKET = 64 };
static const uint16_t buffer[ENDPOINTS] = {0x100, 0x100, 0x180, 0x1c0};

static uint32_t odd, halted;
static bool configured;

static void wait_cycles(uint32_t n) {
    for (uint32_t i = 0; i < n; i += 4)
        __asm__ volatile("");
}

/* DS 4.1.2.5.1: the unit sees AVAILABLE only once the other bits stand, which takes three periods of its clock. */
static void give(int e, uint32_t what) {
    what |= odd & BIT(e) ? DATA1 : 0;
    odd ^= BIT(e);
    io_put(BUFFER_CONTROL(e), what);
    wait_cycles(48);
    io_put(BUFFER_CONTROL(e), what | AVAILABLE);
}

static void send(int e, const uint8_t *from, uint32_t n) {
    for (uint32_t i = 0; i < n; i += 4) {
        uint32_t word = 0;
        for (uint32_t k = i; k < i + 4 && k < n; k++)
            word |= (uint32_t)from[k] << 8 * (k - i);
        io_put(SHARED(buffer[e] + i), word);
    }
    give(e, FULL | n);
}

static uint8_t shared_byte(uint32_t offset) {
    return (uint8_t)(io_get(SHARED(offset & ~3u)) >> 8 * (offset & 3));
}

/* ------------------------------------------------------------- the drive */

/* What the drive does with its two endpoints */
static enum { LISTENS, BRINGS, REPORTS, REPORTED } doing;
static uint8_t report[13] = "USBS";
static uint32_t wanted;              /* bytes that the computer still expects */
static uint32_t block, blocks, part; /* the sectors that go, and how far the first one is */
static uint8_t short_answer[36];
static uint32_t short_left, short_at;
static bool ended_full; /* the last packet of data was a full one */
static uint8_t sense_key, sense_code;

static void listen(void) {
    doing = LISTENS;
    if (!(halted & BIT(FROM_HOST)))
        give(FROM_HOST, PACKET);
}

static void halt(int e) {
    halted |= BIT(e);
    io_put(BUFFER_CONTROL(e), STALL);
}

static void tell_result(void) {
    if (halted & BIT(TO_HOST))
        return; /* until the computer clears that */
    put32(report + 8, wanted);
    send(TO_HOST, report, sizeof report);
    doing = REPORTED;
}

static void bring(void) {
    uint8_t *from;
    uint32_t n;
    if (blocks) {
        if (!part)
            make_sector(block);
        from = sector + part;
        n = PACKET;
        part = (part + PACKET) % SECTOR;
        if (!part) {
            block++;
            blocks--;
        }
    } else {
        from = short_answer + short_at;
        n = short_left < PACKET ? short_left : PACKET;
        short_at += n;
        short_left -= n;
    }
    wanted -= n;
    ended_full = n == PACKET;
    send(TO_HOST, from, n);
    doing = blocks || short_left ? BRINGS : REPORTS;
}

/* The command cannot be: SPC-2, table 108 */
static void refuse(uint32_t key, uint32_t code) {
    sense_key = (uint8_t)key;
    sense_code = (uint8_t)code;
    report[12] = 1;
}

/* The command in the buffer; its answer is in `short_answer` or in sectors. */
static void command(const uint8_t *c) {
    uint8_t *a = short_answer;
    for (uint32_t i = 0; i < sizeof short_answer; i++)
        a[i] = 0;
    switch (c[0]) {
    case 0x00: /* TEST UNIT READY */
    case 0x1b: /* START STOP UNIT */
    case 0x1e: /* PREVENT ALLOW MEDIUM REMOVAL */
    case 0x2f: /* VERIFY */
    case 0x35: /* SYNCHRONIZE CACHE */
        break;
    case 0x03: /* REQUEST SENSE */
        a[0] = 0x70;
        a[2] = sense_key;
        a[7] = 10;
        a[12] = sense_code;
        short_left = c[4] < 18 ? c[4] : 18;
        sense_key = sense_code = 0;
        break;
    case 0x12: /* INQUIRY */
        if (c[1] & 1) {
            refuse(5, 0x24);
            break;
        }
        a[1] = 0x80; /* the medium can be taken out */
        a[2] = 4;
        a[3] = 2;
        a[4] = 31;
        copy(a + 8, "Nihilo  RP2040 truth    1.0 ", 28);
        short_left = c[4] < 36 ? c[4] : 36;
        break;
    case 0x1a: /* MODE SENSE */
        a[0] = 3;
        a[2] = 0x80; /* protected against writing */
        short_left = c[4] < 4 ? c[4] : 4;
        break;
    case 0x5a:
        a[1] = 6;
        a[3] = 0x80;
        short_left = c[7] || c[8] > 8 ? 8 : c[8];
        break;
    case 0x23: /* READ FORMAT CAPACITIES */
        a[3] = 8;
        a[6] = SECTORS >> 8;
        a[7] = SECTORS & 0xff;
        a[8] = 2;
        a[10] = SECTOR >> 8;
        short_left = c[7] || c[8] > 12 ? 12 : c[8];
        break;
    case 0x25: /* READ CAPACITY */
        a[2] = (SECTORS - 1) >> 8;
        a[3] = (SECTORS - 1) & 0xff;
        a[6] = SECTOR >> 8;
        short_left = 8;
        break;
    case 0x28: /* READ */
        block = (uint32_t)c[2] << 24 | (uint32_t)c[3] << 16 | (uint32_t)c[4] << 8 | c[5];
        blocks = (uint32_t)c[7] << 8 | c[8];
        part = 0;
        if (block >= SECTORS || blocks > SECTORS - block) {
            blocks = 0;
            refuse(5, 0x21);
        }
        break;
    case 0x2a: /* WRITE */
        refuse(7, 0x27);
        break;
    default:
        refuse(5, 0x20);
    }
}

static void commanded(void) {
    uint8_t c[31];
    uint32_t n = io_get(BUFFER_CONTROL(FROM_HOST)) & 0x3ff;
    for (uint32_t i = 0; i < sizeof c; i++)
        c[i] = shared_byte(buffer[FROM_HOST] + i);
    if (n != sizeof c || c[0] != 'U' || c[1] != 'S' || c[2] != 'B' || c[3] != 'C') {
        /* BOT 6.6.1: both endpoints stay so until the computer begins anew. */
        halt(TO_HOST);
        halt(FROM_HOST);
        return;
    }
    copy(report + 4, c + 4, 4);
    report[12] = 0;
    wanted = c[8] | (uint32_t)c[9] << 8 | (uint32_t)c[10] << 16 | (uint32_t)c[11] << 24;
    blocks = short_left = short_at = 0;
    command(c + 15);
    bool in = c[12] & 0x80;
    /* BOT 6.7: it brings no more than is wanted. */
    if (!in || !wanted)
        blocks = short_left = 0;
    if (short_left > wanted)
        short_left = wanted;
    if (blocks > wanted / SECTOR)
        blocks = wanted / SECTOR;
    if (blocks || short_left) {
        bring();
        return;
    }
    doing = REPORTS;
    if (wanted && in)
        halt(TO_HOST);
    else if (wanted)
        halt(FROM_HOST);
    tell_result();
}

/* -------------------------------------------------------------- requests */

#define LOW(n) ((n) & 0xff)
#define HIGH(n) ((n) >> 8 & 0xff)
/* clang-format off */
/* The numbers are for trials: https://pid.codes/1209/0001/ */
static const uint8_t device_descriptor[] = {
    18, 1, 0x00, 0x02, 0, 0, 0, PACKET,
    LOW(BOARD_CHIP_USB_VENDOR), HIGH(BOARD_CHIP_USB_VENDOR), LOW(BOARD_CHIP_USB_PRODUCT), HIGH(BOARD_CHIP_USB_PRODUCT),
    0x40, 0x20, 0, 1, 2, 1,
};
static const uint8_t config_descriptor[] = {
    9, 2, 32, 0, 1, 1, 0, 0x80, 50,
    9, 4, 0, 0, 2, 8, 6, 0x50, 0,
    7, 5, 0x81, 2, PACKET, 0, 0,
    7, 5, 0x01, 2, PACKET, 0, 0,
};
/* clang-format on */
_Static_assert(sizeof config_descriptor == 32, "the length in it");

static uint8_t words[PACKET];
static const uint8_t *answer;
static uint32_t answer_left;
static bool then_empty;
static uint32_t new_address;

static uint32_t describe(const char *text) {
    uint32_t n = 2;
    for (; *text && n + 1 < sizeof words; n += 2)
        put16(words + n, (uint8_t)*text++);
    words[0] = (uint8_t)n;
    words[1] = 3;
    return n;
}

static void answer_more(void) {
    uint32_t n = answer_left < PACKET ? answer_left : PACKET;
    send(ANSWER, answer, n);
    answer += n;
    answer_left -= n;
    if (!answer_left && n < PACKET)
        then_empty = false;
}

static void configure(bool on) {
    configured = on;
    halted = 0;
    odd &= BIT(ANSWER) | BIT(REQUEST);
    for (int e = TO_HOST; e < ENDPOINTS; e++) {
        io_put(CONTROL_REGISTER(e), on ? BIT(31) | BIT(29) | 2u << 26 | buffer[e] : 0);
        io_put(BUFFER_CONTROL(e), 0);
    }
    io_put(BUFF_STATUS, BIT(TO_HOST) | BIT(FROM_HOST));
    if (on)
        listen();
}

/* An endpoint goes on: BOT 6.7 has the computer do so after each STALL. */
static bool go_on(uint32_t index) {
    if (index != 0x81 && index != 0x01)
        return !(index & 0x7f);
    int e = index == 0x81 ? TO_HOST : FROM_HOST;
    bool was = halted & BIT(e);
    halted &= ~BIT(e);
    odd &= ~BIT(e);
    uint32_t held = io_get(BUFFER_CONTROL(e));
    io_put(BUFFER_CONTROL(e), 0);
    if (!was) { /* what waits there goes under the number that the computer now counts from */
        if (held & AVAILABLE)
            give(e, held & (FULL | 0x3ff));
        return true;
    }
    if (e == TO_HOST && doing == REPORTS)
        tell_result();
    else if (e == FROM_HOST && doing == LISTENS)
        listen();
    return true;
}

static bool request(uint32_t what, uint32_t value, uint32_t index) {
    answer = words;
    answer_left = 0;
    words[0] = words[1] = 0;
    switch (what) {
    case 0x8200: /* GET_STATUS */
        words[0] = index == 0x81 ? halted >> TO_HOST & 1 : index == 0x01 ? halted >> FROM_HOST & 1 : 0;
        answer_left = 2;
        return true;
    case 0x8000:
    case 0x8100:
        answer_left = 2;
        return true;
    case 0x0201: /* CLEAR_FEATURE */
        return !value && go_on(index);
    case 0x0005: /* SET_ADDRESS */
        new_address = value & 0x7f;
        return true;
    case 0x8006: /* GET_DESCRIPTOR */
        if (value >> 8 == 1) {
            answer = device_descriptor;
            answer_left = sizeof device_descriptor;
        } else if (value == 0x200) {
            answer = config_descriptor;
            answer_left = sizeof config_descriptor;
        } else if (value == 0x300) {
            put32(words, 0x04090304);
            answer_left = 4;
        } else if (value == 0x301) {
            answer_left = describe("RP2040 truth");
        } else if (value == 0x302) {
            /* BOT 4.1.1: at least twelve of these digits. All boards have the same number: that of the chip's own flash
             * is nobody's business. */
            answer_left = describe("000020402040");
        }
        return answer_left;
    case 0x8008: /* GET_CONFIGURATION */
        words[0] = configured;
        answer_left = 1;
        return true;
    case 0x0009: /* SET_CONFIGURATION */
        if (value > 1)
            return false;
        configure(value);
        return true;
    case 0x810a: /* GET_INTERFACE, SET_INTERFACE */
        answer_left = 1;
        return configured;
    case 0x010b:
        return configured && !value;
    case 0xa1fe: /* how many units: 0 is the last one */
        answer_left = 1;
        return true;
    case 0x21ff: /* Bulk-Only Mass Storage Reset */
        if (!configured)
            return false;
        /* The computer clears both endpoints next, and only then are they to go on. */
        halted |= BIT(TO_HOST) | BIT(FROM_HOST);
        doing = LISTENS;
        return true;
    }
    return false;
}

static void requested(void) {
    uint32_t first = io_get(SHARED(0)), second = io_get(SHARED(4)), asked = second >> 16;
    bool in = first & 0x80;
    io_put(BUFFER_CONTROL(ANSWER), 0);
    io_put(BUFFER_CONTROL(REQUEST), 0);
    io_put(BUFF_STATUS, BIT(ANSWER) | BIT(REQUEST));
    odd |= BIT(ANSWER) | BIT(REQUEST);
    new_address = 0;
    if ((!in && asked) || !request(LOW(first) << 8 | HIGH(first), first >> 16, second & 0xffff)) {
        io_put(BUFFER_CONTROL(ANSWER), STALL);
        io_put(BUFFER_CONTROL(REQUEST), STALL);
        io_put(EP_STALL_ARM, BIT(ANSWER) | BIT(REQUEST));
        return;
    }
    then_empty = answer_left < asked;
    answer_left = answer_left < asked ? answer_left : asked;
    answer_more();
    /* Data and what the computer says about them share a buffer. The second is empty. */
    if (in)
        give(REQUEST, 0);
}

/* ------------------------------------------------------------------- loop */

static void look(void) {
    /* Packets that have ended come before the request or the reset behind them. */
    uint32_t why = io_get(SIE_STATUS), ended = io_get(BUFF_STATUS);
    io_put(BUFF_STATUS, ended);
    if (ended & BIT(ANSWER)) {
        if (new_address) {
            io_put(ADDR_ENDP, new_address);
            new_address = 0;
        }
        if (answer_left || then_empty) {
            then_empty = then_empty && answer_left;
            answer_more();
        }
    }
    if (why & BUS_RESET) {
        io_put(SIE_STATUS, BUS_RESET);
        io_put(ADDR_ENDP, 0);
        io_put(BUFFER_CONTROL(ANSWER), 0);
        io_put(BUFFER_CONTROL(REQUEST), 0);
        answer_left = new_address = 0;
        then_empty = false;
        configure(false);
        ended = 0;
    }
    if (configured && ended & BIT(TO_HOST)) {
        if (doing == BRINGS)
            bring();
        else if (doing == REPORTS && wanted && ended_full && !(halted & BIT(TO_HOST)))
            halt(TO_HOST); /* the computer waits for more, and nothing else would tell it */
        else if (doing == REPORTS)
            tell_result();
        else if (doing == REPORTED)
            listen();
    }
    if (configured && ended & BIT(FROM_HOST))
        commanded();
    if (why & SETUP_REC) {
        io_put(SIE_STATUS, SETUP_REC);
        requested();
    }
}

_Noreturn void drive_show(const char *text, uint32_t length, void (*meanwhile)(void)) {
    file = text;
    file_bytes = length;
    io_set(RESETS_RESET, BIT(RESET_USBCTRL));
    block_on(RESET_USBCTRL);
    for (uint32_t at = 0; at < 0x100; at += 4)
        io_put(SHARED(at), 0);
    io_put(USB_MUXING, BIT(0) | BIT(3));
    io_put(USB_PWR, BIT(2) | BIT(3));
    io_put(MAIN_CTRL, 1);
    io_put(SIE_CTRL, BIT(29) | BIT(16));
    for (;;) {
        look();
        meanwhile();
        if (BACK_AFTER_MS && read_out && hal_millis() - read_out_at > BACK_AFTER_MS) {
            io_put(SIE_CTRL, 0); /* the computer sees it go */
            hal_delay_us(200000);
            io_rom_call(io_rom_find("UB"), 0, 0, 0, 0);
        }
    }
}
