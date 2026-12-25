/* Stairs of current: one thing after the other, three seconds each, for a meter
 * in the supply. It needs no computer: five short changes between work and rest
 * say where a round begins. Whoever reads the port sees the names. */
#include "board.h"
#include "hal.h"
#include "hal_store.h"
#include "hal_usb.h"

enum { STEP_US = 3000000, MARK_MS = 100, STORES = 200 };

#define GPIO_OUT_SET (*(volatile uint32_t *)0x60004008u)
#define GPIO_OUT_CLEAR (*(volatile uint32_t *)0x6000400cu)

static const hal_pin LIGHT = HAL_IO8;
static const hal_uart LINE = {HAL_IO21, HAL_IO20, HAL_UART0};
/* What the board brings out and nothing hangs at. */
static const hal_pin FREE[] = {HAL_IO0, HAL_IO1, HAL_IO3, HAL_IO4, HAL_IO5, HAL_IO6, HAL_IO7, HAL_IO10};
#define FREE_BITS 0x4fbu

static uint32_t began, ram[64];

static bool still(uint32_t us) {
    return hal_micros() - began < us;
}

static void rest(void) {
    hal_sleep_ms(STEP_US / 1000);
}
static void nothing_at_full_speed(uint32_t us) {
    while (still(us))
        for (int i = 0; i < 200; i++)
            __asm__ volatile(".rept 64\n nop\n .endr");
}
static void adds(void) {
    nothing_at_full_speed(STEP_US);
}
static void products(void) {
    uint32_t a = 0x12345677, b = 0x89abcdef;
    while (still(STEP_US))
        for (int i = 0; i < 200; i++)
            __asm__ volatile(".rept 16\n mul %0, %0, %1\n mul %1, %1, %0\n mulhu %0, "
                             "%0, %1\n xor %1, %1, %0\n .endr"
                             : "+r"(a), "+r"(b));
}
static void memory(void) {
    while (still(STEP_US))
        for (int k = 0; k < 100; k++)
            for (int i = 0; i < 64; i += 4) {
                uint32_t *at = &ram[i];
                __asm__ volatile("lw t0, 0(%0)\n lw t1, 4(%0)\n sw t1, 8(%0)\n sw t0, 12(%0)\n"
                                 "not t0, t0\n sw t0, 0(%0)\n lw t1, 8(%0)\n sw t1, 4(%0)"
                                 :
                                 : "r"(at)
                                 : "t0", "t1", "memory");
            }
}
/* Every line of 32 bytes is a new one: 16 KiB of cache against 512 KiB. */
static void flash(void) {
    uint32_t at = 0, sum = 0;
    while (still(STEP_US))
        for (int i = 0; i < 100; i++) {
            sum += *(const volatile uint32_t *)(0x3c000000u + at);
            at = (at + 32) & 0x7ffff;
        }
    ram[0] = sum;
}
static void light(void) {
    hal_pin_write(LIGHT, false);
    hal_sleep_ms(STEP_US / 1000);
    hal_pin_write(LIGHT, true);
}
static void pins(void) {
    for (unsigned i = 0; i < sizeof FREE / sizeof *FREE; i++)
        hal_pin_mode(FREE[i], HAL_OUT);
    while (still(STEP_US))
        for (int i = 0; i < 1000; i++) {
            GPIO_OUT_SET = FREE_BITS;
            GPIO_OUT_CLEAR = FREE_BITS;
        }
    for (unsigned i = 0; i < sizeof FREE / sizeof *FREE; i++)
        hal_pin_mode(FREE[i], HAL_IN_PULLDOWN);
}
static void serial(void) {
    hal_uart_init(LINE, 1000000);
    while (still(STEP_US))
        hal_uart_write(LINE, "UUUUUUUUUUUUUUUU", 16);
}
static void usb(void) {
    static const char text[] = "...............................................................";
    while (still(STEP_US))
        if (hal_usb_write(BOARD_HOST, text, 60))
            hal_sleep_ms(10);
}
static void store(void) {
    static uint32_t count;
    hal_sleep_ms(1000);
    if (count < STORES) {
        count++;
        hal_store_write(&count, sizeof count);
    }
    hal_sleep_ms(1900);
}

static const struct {
    const char *name;
    void (*what)(void);
} STEPS[] = {
    {"rest", rest},
    {"nothing at full speed", adds},
    {"products", products},
    {"memory", memory},
    {"a new line of the flash each time", flash},
    {"rest with the light on", light},
    {"eight free pins as fast as it goes", pins},
    {"a serial line at 1 Mbaud", serial},
    {"text to the computer", usb},
    {"a block into the flash", store},
};

static void say(const char *what, unsigned n, const char *more) {
    char digits[12], text[80];
    int k = 0, at = 0;
    do
        digits[k++] = (char)('0' + n % 10);
    while (n /= 10);
    while (*what)
        text[at++] = *what++;
    while (k)
        text[at++] = digits[--k];
    text[at++] = ' ';
    while (*more)
        text[at++] = *more++;
    text[at++] = '\r', text[at++] = '\n';
    hal_usb_write(BOARD_HOST, text, (size_t)at);
}

int main(void) {
    hal_init();
    hal_pin_write(LIGHT, true);
    hal_pin_mode(LIGHT, HAL_OUT);
    hal_usb_init(BOARD_HOST);
    for (unsigned round = 1;; round++) {
        say("round ", round, "");
        for (int i = 0; i < 5; i++) {
            began = hal_micros();
            nothing_at_full_speed(MARK_MS * 1000);
            hal_sleep_ms(MARK_MS);
        }
        for (unsigned i = 0; i < sizeof STEPS / sizeof *STEPS; i++) {
            say("step ", i, STEPS[i].name);
            began = hal_micros();
            STEPS[i].what();
        }
    }
}
