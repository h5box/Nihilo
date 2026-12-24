/* Which ways to read the flash work on this chip, and how fast each is. Everything that changes the controller
 * of the cache lies in RAM and lets no interrupt come; at the end stands what the ROM had left. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_usb.h"

#define SPI0(offset) REG(0x60003000 + (offset))
#define CTRL 0x08
#define CLOCK 0x14
#define USER 0x18
#define USER1 0x1c
#define USER2 0x20
#define FSM 0x54
#define CALI 0xa8
#define DIN_MODE 0xac
#define DIN_NUM 0xb0
#define CORE_CLK 0xe0
#define SYNC_CTRL REG(0x600c4028)
#define SYNC_ADDR REG(0x600c402c)
#define SYNC_SIZE REG(0x600c4030)

#define WORDS 16384
__asm__(".section .rodata.table, \"a\"\n .balign 32\n table:\n .set i, 0\n .rept 16384\n .word (i * 2654435761) & "
        "0xffffffff\n"
        " .set i, i + 1\n .endr\n .text");
extern const volatile uint32_t table[WORDS];

__attribute__((always_inline)) static inline uint32_t now(void) {
    uint32_t v;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(v));
    return v;
}
__attribute__((always_inline)) static inline uint32_t irq_off(void) {
    uint32_t was;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was) : : "memory");
    return was & 8;
}
__attribute__((always_inline)) static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

static void number(uint32_t value) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_usb_puts(BOARD_HOST, text + at);
}
static void hex(uint32_t value) {
    char text[9] = {0};
    for (int i = 0; i < 8; i++)
        text[i] = "0123456789abcdef"[value >> (28 - 4 * i) & 15];
    hal_usb_puts(BOARD_HOST, text);
}
static void put(const char *text) {
    hal_usb_puts(BOARD_HOST, text);
}

__attribute__((always_inline)) static inline void forget(void) {
    SYNC_ADDR = 0;
    SYNC_SIZE = 0;
    SYNC_CTRL = 1;
    while (!(SYNC_CTRL & 2)) {
    }
}

struct way {
    uint32_t ctrl, user, user1, user2, clock, cali, din_mode, din_num;
};
#define LINES 256
static struct {
    uint32_t cycles, wrong, first_wrong;
} result;

/* The first words of 256 lines, all over the table, then all words of these lines. */
HAL_IN_RAM __attribute__((noinline)) static void probe(const struct way *flash_way) {
    struct way way, was;
    way.ctrl = flash_way->ctrl, way.user = flash_way->user, way.user1 = flash_way->user1, way.user2 = flash_way->user2;
    way.clock = flash_way->clock, way.cali = flash_way->cali, way.din_mode = flash_way->din_mode;
    way.din_num = flash_way->din_num;
    uint32_t before = irq_off();
    was.ctrl = SPI0(CTRL), was.user = SPI0(USER), was.user1 = SPI0(USER1), was.user2 = SPI0(USER2);
    was.clock = SPI0(CLOCK), was.cali = SPI0(CALI), was.din_mode = SPI0(DIN_MODE), was.din_num = SPI0(DIN_NUM);
    for (uint32_t from = now(); now() - from < 8000;) {
    }
    SPI0(CTRL) = way.ctrl, SPI0(USER) = way.user, SPI0(USER1) = way.user1, SPI0(USER2) = way.user2;
    SPI0(CLOCK) = way.clock, SPI0(CALI) = way.cali, SPI0(DIN_MODE) = way.din_mode, SPI0(DIN_NUM) = way.din_num;
    forget();
    uint32_t wrong = 0, first = 0, began = now();
    for (uint32_t i = 0; i < LINES; i++)
        (void)table[(i * 677 % (WORDS / 8)) * 8];
    uint32_t cycles = now() - began;
    for (uint32_t i = 0; i < LINES; i++)
        for (uint32_t k = 0; k < 8; k++) {
            uint32_t at = (i * 677 % (WORDS / 8)) * 8 + k, got = table[at];
            if (got != at * 2654435761u && !wrong++)
                first = got ^ at * 2654435761u;
        }
    for (uint32_t from = now(); now() - from < 8000;) {
    }
    SPI0(CTRL) = was.ctrl, SPI0(USER) = was.user, SPI0(USER1) = was.user1, SPI0(USER2) = was.user2;
    SPI0(CLOCK) = was.clock, SPI0(CALI) = was.cali, SPI0(DIN_MODE) = was.din_mode, SPI0(DIN_NUM) = was.din_num;
    forget();
    irq_on(before);
    result.cycles = cycles, result.wrong = wrong, result.first_wrong = first;
}

/* One command of the flash that only answers, through SPI1. */
HAL_IN_RAM __attribute__((noinline)) static uint32_t ask(uint32_t command, uint32_t bytes) {
    uint32_t before = irq_off();
    SPI1_CTRL = SPI1_WP | SPI1_D_POL | SPI1_Q_POL;
    SPI1_CLOCK = 3 << 16 | 1 << 8 | 3;
    SPI1_USER = BIT(31) | BIT(28);
    SPI1_USER2 = 7u << 28 | command;
    SPI1_MISO_DLEN = 8 * bytes - 1;
    SPI1_W(0) = 0;
    SPI1_CMD = SPI1_USR;
    while (SPI1_CMD) {
    }
    uint32_t answer = SPI1_W(0);
    irq_on(before);
    return answer & (bytes == 4 ? ~0u : (1u << 8 * bytes) - 1);
}

static const struct {
    const char *name;
    uint32_t ctrl, command, dummy; /* dummy cycles, 0 for none */
} modes[] = {
    {"slow", 0, 0x03, 0},
    {"fast", BIT(13), 0x0b, 8},
    {"dout", BIT(13) | BIT(14), 0x3b, 8},
    {"dio", BIT(13) | BIT(23), 0xbb, 4},
    {"qout", BIT(13) | BIT(20), 0x6b, 8},
    {"qio", BIT(13) | BIT(24), 0xeb, 6},
};
static const struct {
    const char *name;
    uint32_t value;
} clocks[] = {{"20", 0x30103}, {"26", 0x20002}, {"40", 0x10001}, {"80", 0x80000000}};

static struct way way_of(int mode, int clock) {
    uint32_t dummy = modes[mode].dummy;
    return (struct way){
        .ctrl = SPI0(CTRL) | modes[mode].ctrl | (mode ? BIT(3) | BIT(18) | BIT(19) : 0),
        .user = (SPI0(USER) & ~BIT(29)) | (dummy ? BIT(29) : 0),
        .user1 = 23u << 26 | (dummy ? dummy - 1 : 7),
        .user2 = 7u << 28 | modes[mode].command,
        .clock = clocks[clock].value,
        .cali = SPI0(CALI),
        .din_mode = 0,
        .din_num = 0,
    };
}

static void line(int mode, int clock, const char *more, uint32_t a, uint32_t b, uint32_t c) {
    put(modes[mode].name), put(" "), put(clocks[clock].name), put(more);
    number(a), put(" "), number(b), put(" "), number(c);
    put(" wrong "), number(result.wrong), put(" of 2048 cycles "), number(result.cycles / LINES);
    if (result.wrong)
        put(" differs "), hex(result.first_wrong);
    put("\r\n");
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    for (;; hal_idle()) {
        int letter = hal_usb_get(BOARD_HOST);
        if (letter == 'f') {
            put("id "), hex(ask(0x9f, 3)), put(" status "), hex(ask(0x05, 1)), put(" "), hex(ask(0x35, 1)), put(" ");
            hex(ask(0x15, 1)), put("\r\n");
            static const uint8_t at[] = {CTRL, CLOCK, USER, USER1,    USER2,   0x0c, 0x10,
                                         0x34, 0x3c,  CALI, DIN_MODE, DIN_NUM, 0xb4, CORE_CLK};
            for (size_t i = 0; i < sizeof at; i++)
                put("spi0 "), hex(at[i]), put(" "), hex(SPI0(at[i])), put("\r\n");
            for (int pin = 12; pin <= 17; pin++)
                put("pin "), number((uint32_t)pin), put(" "), hex(REG(0x60009004 + 4 * pin)), put("\r\n");
            for (int mode = 0; mode < 6; mode++)
                for (int clock = 0; clock < 4; clock++) {
                    struct way way = way_of(mode, clock);
                    probe(&way);
                    line(mode, clock, " as it is ", 0, 0, 0);
                }
            put("done\r\n");
        }
        if (letter == 'd') /* dummies more or less than the command wants */
            for (int mode = 1; mode < 6; mode++)
                for (int clock = 2; clock < 4; clock++)
                    for (uint32_t extra = 0; extra < 4; extra++) {
                        struct way way = way_of(mode, clock);
                        way.user1 += extra;
                        probe(&way);
                        line(mode, clock, " dummies more ", extra, 0, 0);
                    }
        if (letter == 't') /* the input later by parts of a cycle: where is the middle? */
            for (int mode = 1; mode < 6; mode++)
                for (uint32_t extra = 0; extra < 3; extra++)
                    for (uint32_t din_mode = 0; din_mode < 4; din_mode++)
                        for (uint32_t din_num = 0; din_num < (din_mode ? 4 : 1); din_num++) {
                            struct way way = way_of(mode, 3);
                            way.cali = 1 | 2 | extra << 2;
                            way.din_mode = din_mode * 0x55, way.din_num = din_num * 0x55;
                            probe(&way);
                            line(mode, 3, " later ", extra, din_mode, din_num);
                        }
        if (letter == 'q') { /* with the two other lines of the flash joined to its controller, too */
            uint32_t was[2] = {REG(0x60009004 + 4 * 12), REG(0x60009004 + 4 * 13)};
            REG(0x60009004 + 4 * 12) = REG(0x60009004 + 4 * 13) = REG(0x60009004 + 4 * 14);
            for (int mode = 4; mode < 6; mode++)
                for (int clock = 0; clock < 4; clock++) {
                    struct way way = way_of(mode, clock);
                    probe(&way);
                    line(mode, clock, " four lines ", 0, 0, 0);
                }
            /* Again and again, as a program would */
            for (int mode = 3; mode < 6; mode++) {
                uint32_t wrong = 0;
                struct way way = way_of(mode, 3);
                for (int i = 0; i < 200; i++) {
                    probe(&way);
                    wrong += result.wrong;
                }
                put(modes[mode].name), put(" 80, 200 times 8 KiB: wrong words "), number(wrong), put("\r\n");
            }
            REG(0x60009004 + 4 * 12) = was[0], REG(0x60009004 + 4 * 13) = was[1];
            put("done\r\n");
        }
        if (letter == 'd' || letter == 't')
            put("done\r\n");
    }
}
