/* Asks the flash of a real ESP32-C3 what its controller does while a sector is erased and a page programmed:
 * how long SPI_MEM_USR and SPI_MEM_FLASH_PE stand, and whether a command to read the status is carried out
 * meanwhile. Then it stores blocks with the driver as it is and with one that cannot take an old word for an answer. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_store.h"
#include "hal_timer.h"
#include "hal_usb.h"

static inline uint32_t cycles_now(void) {
    uint32_t count;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(count));
    return count;
}
static inline uint32_t irq_off(void) {
    uint32_t mstatus;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(mstatus) : : "memory");
    return mstatus & 8;
}
static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

#define SECTOR 4096u
#define FIRST (0x400000u - 2 * SECTOR)
#define LAB (0x400000u - 4 * SECTOR) /* one nobody uses */
enum { PROGRAM = 0x02, READ = 0x03, READ_STATUS = 0x05, WRITE_ENABLE = 0x06, ERASE_SECTOR = 0x20 };
#define MARK 0xa5a5a5a4u

static void text(const char *s) {
    hal_usb_puts(BOARD_HOST, s);
}
static void number(const char *name, uint32_t value) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    text(name);
    text(digits + at);
}
static void hex(const char *name, uint32_t value) {
    char digits[9];
    for (int i = 0; i < 8; i++)
        digits[i] = "0123456789abcdef"[value >> (28 - 4 * i) & 15];
    digits[8] = 0;
    text(name);
    text(digits);
}

struct event {
    uint32_t at, cmd, word;
};
static struct event events[64];
static int count;

#pragma clang section text = ".ramcode" rodata = ".ramdata"

__attribute__((always_inline)) static inline void start(uint32_t phases, uint32_t command, uint32_t bytes) {
    SPI1_USER = USR_COMMAND | phases;
    SPI1_USER2 = 7u << 28 | command;
    SPI1_MOSI_DLEN = SPI1_MISO_DLEN = 8 * bytes - 1;
    SPI1_CMD = SPI1_USR | (command == PROGRAM || command == ERASE_SECTOR ? SPI1_FLASH_PE : 0);
}
__attribute__((always_inline)) static inline void ended(void) {
    while (SPI1_CMD & (SPI1_USR | SPI1_FLASH_PE)) {
    }
}
__attribute__((always_inline)) static inline void note(uint32_t from, uint32_t cmd, uint32_t word) {
    if (count < 64) {
        events[count].at = cycles_now() - from;
        events[count].cmd = cmd;
        events[count++].word = word;
    }
}

/* The operation, and then the bits of the command register until both are gone, and what a status read brings. */
__attribute__((noinline)) static void watch(uint32_t command, uint32_t at, uint32_t phases, uint32_t pause) {
    uint32_t before = irq_off();
    count = 0;
    start(0, WRITE_ENABLE, 1);
    ended();
    SPI1_ADDR = at;
    for (int i = 0; i < 16; i++)
        SPI1_W(i) = 0x11111110u * (uint32_t)i;
    uint32_t from = cycles_now();
    start(USR_ADDR | phases, command, 64);
    uint32_t last = ~0u;
    while (cycles_now() - from < 80u * 1000) { /* 1 ms: how the bits go */
        uint32_t now = SPI1_CMD & (SPI1_USR | SPI1_FLASH_PE);
        if (now != last)
            note(from, now, 0);
        last = now;
        if (!now)
            break;
    }
    /* Now ask again and again. MARK has bit 0 clear, so an answer that never came looks like "ready". */
    uint32_t kept = ~0u;
    while (cycles_now() - from < 80u * 1000 * 400) {
        SPI1_W(0) = MARK;
        uint32_t asked = cycles_now();
        start(USR_MISO, READ_STATUS, 1);
        ended();
        uint32_t took = cycles_now() - asked, word = SPI1_W(0);
        if (word != kept) {
            note(from, took, word);
            kept = word;
        }
        if (word != MARK && !(word & 3))
            break;
        for (uint32_t wait = cycles_now(); cycles_now() - wait < pause;) {
        }
    }
    irq_on(before);
}

/* The driver of store.c with one change: before the status is asked for, the buffer says "busy". */
__attribute__((noinline)) static void does(uint32_t command, uint32_t at) {
    uint32_t before = irq_off(), phases = command == READ ? USR_MISO : command == PROGRAM ? USR_MOSI : 0;
    if (command != READ) {
        start(0, WRITE_ENABLE, 1);
        ended();
    }
    SPI1_ADDR = at;
    start(USR_ADDR | phases, command, 64);
    ended();
    if (command != READ)
        do {
            for (uint32_t from = cycles_now(); cycles_now() - from < 80 * 10;) {
            }
            SPI1_W(0) = 1;
            start(USR_MISO, READ_STATUS, 1);
            ended();
        } while (SPI1_W(0) & 1);
    irq_on(before);
}

#pragma clang section text = "" rodata = ""

static void begin(void) {
    SPI1_CTRL = SPI1_WP | SPI1_D_POL | SPI1_Q_POL;
    SPI1_CLOCK = 3 << 16 | 1 << 8 | 3;
    SPI1_USER1 = 23u << 26;
}

static void tell(const char *what) {
    text(what);
    text("\r\n");
    for (int i = 0; i < count; i++) {
        number("  at ", events[i].at);
        if (events[i].word == 0 && events[i].cmd & (SPI1_USR | SPI1_FLASH_PE)) {
            text(events[i].cmd & SPI1_USR ? " usr" : "");
            text(events[i].cmd & SPI1_FLASH_PE ? " pe" : "");
        } else if (events[i].word == 0 && !events[i].cmd) {
            text(" both clear");
        } else {
            number(" status read in ", events[i].cmd);
            hex(" gives ", events[i].word);
        }
        text("\r\n");
        hal_sleep_ms(2);
    }
}

static uint32_t first_word(uint32_t sector) {
    begin();
    does(READ, sector);
    return SPI1_W(0);
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    while (hal_millis() < 3000) {
    }
    text("lab begins\r\n");
    hex("sectors ", first_word(FIRST));
    hex(" ", first_word(FIRST + SECTOR));
    text("\r\n");

    begin();
    watch(ERASE_SECTOR, LAB, 0, 80 * 20);
    tell("erase of a blank sector");
    begin();
    watch(PROGRAM, LAB, USR_MOSI, 80 * 5);
    tell("program of 64 bytes");
    begin();
    watch(ERASE_SECTOR, LAB, 0, 80 * 20);
    tell("erase of a sector with 64 bytes");
    begin();
    watch(ERASE_SECTOR, LAB, 0, 80 * 2000);
    tell("erase, asked every 2 ms");

    /* The driver as it is: does the first word of the last sector say how it ends? */
    uint32_t good = 0, bad = 0, foretold = 0, seed = 12345;
    for (int i = 0; i < 40; i++) {
        uint32_t block[2] = {seed, ~seed}, back[2] = {0, 0};
        uint32_t stale = first_word(FIRST + SECTOR) & 1;
        int failed = hal_store_write(block, sizeof block) || hal_store_read(back, sizeof back) || back[0] != block[0] ||
                     back[1] != block[1];
        failed ? bad++ : good++;
        foretold += (stale == 0) == (failed != 0);
        seed = seed * 1103515245u + 12345u;
    }
    number("driver as it is: good ", good);
    number(" bad ", bad);
    number(" as the old word foretells ", foretold);
    text("\r\nlab ends\r\n");
    for (;;)
        hal_sleep_ms(100);
}
