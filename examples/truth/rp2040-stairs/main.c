/* Stairs of current: an RP2040 does one thing after the other, three seconds each, for a meter in its cable. Two
 * rounds, each after five short changes between work and rest: the first alone, the second as a serial port at the
 * computer, which gets the names. Then the chip is the drive RPI-RP2 again.
 *
 * It lies in the RAM, writes no flash, leaves the core voltage alone, stays at 125 MHz or below, and drives no pin but
 * that of the light. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "rp2040.h"

enum { STEP_US = 3000000, MARK_MS = 200, TICKS = 200 };

static uint32_t began, ram[64] __attribute__((aligned(256))), target;

static bool still(uint32_t us) {
    return hal_micros() - began < us;
}
static void put(uint32_t address, uint32_t value) {
    io_put(address, value);
}
static void fresh(uint32_t blocks) {
    io_set(RESETS_RESET, blocks);
    io_clear(RESETS_RESET, blocks);
    while ((io_get(RESETS_DONE) & blocks) != blocks) {
    }
}

/* ------------------------------------------------------------- the core */

static void rest(void) {
    hal_sleep_ms(STEP_US / 1000);
}
static void nops(uint32_t us) {
    while (still(us))
        for (int i = 0; i < TICKS; i++)
            __asm__ volatile(".rept 64\n nop\n .endr");
}
static void nothing_at_full_speed(void) {
    nops(STEP_US);
}
static void products(void) {
    uint32_t a = 0x12345677, b = 0x89abcdef;
    while (still(STEP_US))
        for (int i = 0; i < TICKS; i++)
            __asm__ volatile(".syntax unified\n .rept 16\n muls %0, %1, %0\n eors %1, %0\n .endr" : "+l"(a), "+l"(b));
}
static void memory(void) {
    while (still(STEP_US))
        for (int k = 0; k < TICKS; k++)
            for (int i = 0; i < 64; i += 4)
                __asm__ volatile(".syntax unified\n ldmia %0!, {r2, r3}\n mvns r2, r2\n stmia %0!, {r2, r3}\n"
                                 " subs %0, #16\n stmia %0!, {r2, r3}"
                                 :
                                 : "l"(&ram[i])
                                 : "r2", "r3", "memory", "cc");
}

/* ------------------------------------------------------------- the flash */

static void rom(const char *code) {
    io_rom_call(io_rom_find(code), 0, 0, 0, 0);
}
/* Past the cache: 03h for each word, at a sixth of the clock of the core, as the ROM sets it. Nothing is written. */
static void flash(void) {
    rom("IF");
    rom("EX");
    rom("FC");
    rom("CX");
    uint32_t at = 0;
    while (still(STEP_US))
        for (int i = 0; i < 100; i++) {
            (void)io_get(0x13000000u + at);
            at = (at + 4) & 0xffff;
        }
}

/* ----------------------------------------------- units, while the core rests */

#define DMA_CHANNEL(n) (0x50000000u + 0x40 * (n))
enum { RESET_DMA = 2, RESET_I2C0 = 3, RESET_I2C1 = 4, RESET_RTC = 15 };

static void dma(void) {
    fresh(BIT(RESET_DMA));
    put(DMA_CHANNEL(0), (uint32_t)ram);
    put(DMA_CHANNEL(0) + 4, (uint32_t)&target);
    put(DMA_CHANNEL(0) + 8, 0xffffffff);
    /* Words without a pause, from 256 bytes around and around, to always the same place */
    put(DMA_CHANNEL(0) + 12, 0x3fu << 15 | 8u << 6 | BIT(4) | 2u << 2 | 1);
    rest();
    io_set(RESETS_RESET, BIT(RESET_DMA));
}
static void pio(void) {
    fresh(BIT(RESET_PIO0) | BIT(RESET_PIO1));
    for (uint32_t base = 0x50200000; base <= 0x50300000; base += 0x100000) {
        put(base + 0x48, 0xa029); /* mov x, !x */
        for (uint32_t n = 0; n < 4; n++)
            put(base + 0xcc + 0x18 * n, 0); /* EXECCTRL: around the first */
        put(base, 15);
    }
    rest();
    io_set(RESETS_RESET, BIT(RESET_PIO0) | BIT(RESET_PIO1));
}
static void pwm(void) {
    fresh(BIT(RESET_PWM));
    for (uint32_t n = 0; n < 8; n++) {
        put(PWM_SLICE(n) + 12, 500u << 16 | 500);
        put(PWM_SLICE(n) + 16, 999);
        put(PWM_SLICE(n), 1);
    }
    rest();
    io_set(RESETS_RESET, BIT(RESET_PWM));
}
static void converter(void) {
    fresh(BIT(RESET_ADC));
    put(ADC_CS, 4u << 12 | BIT(1) | BIT(0));
    hal_delay_us(100);
    put(ADC_CS, 4u << 12 | BIT(3) | BIT(1) | BIT(0));
    rest();
    io_set(RESETS_RESET, BIT(RESET_ADC));
}
/* Both hear themselves, and no pin sees anything. */
static void serial(void) {
    fresh(BIT(RESET_UART0));
    put(UART0 + 0x24, 7);
    put(UART0 + 0x28, 52);
    put(UART0 + 0x2c, 3 << 5 | 1 << 4);
    put(UART0 + 0x30, BIT(9) | BIT(8) | BIT(7) | 1);
    while (still(STEP_US)) {
        for (int i = 0; i < 16; i++) {
            if (!(io_get(UART_FR(UART0)) & BIT(4))) /* RXFE */
                (void)io_get(UART0);
            if (!(io_get(UART_FR(UART0)) & BIT(5))) /* TXFF */
                put(UART0, 0x55);
        }
        hal_delay_us(50);
    }
    io_set(RESETS_RESET, BIT(RESET_UART0));
}
static void spi(void) {
    fresh(BIT(RESET_SPI0));
    put(SPI0 + 16, 2);
    put(SPI0, 7);
    put(SPI0 + 4, BIT(1) | BIT(0));
    while (still(STEP_US))
        for (int i = 0; i < 1000; i++) {
            uint32_t state = io_get(SPI0 + 12);
            if (state & BIT(2)) /* RNE */
                (void)io_get(SPI0 + 8);
            if (state & BIT(1)) /* TNF */
                put(SPI0 + 8, 0x55);
        }
    io_set(RESETS_RESET, BIT(RESET_SPI0));
}
static void all_blocks_awake(void) {
    enum {
        ALL = 1 << RESET_ADC | 1 << RESET_DMA | 1 << RESET_I2C0 | 1 << RESET_I2C1 | 1 << RESET_PIO0 | 1 << RESET_PIO1 |
              1 << RESET_PWM | 1 << RESET_SPI0 | 1 << RESET_SPI1 | 1 << RESET_UART0 | 1 << RESET_UART1
    };
    fresh(ALL);
    rest();
    io_set(RESETS_RESET, ALL);
}

/* ------------------------------------------------------------- the light */

/* A WS2812, as in ../rp2040/main.c. */
static void light(uint32_t colours) {
    uint32_t old = io_irq_off();
    for (uint32_t bit = BIT(23); bit; bit >>= 1) {
        uint32_t high = colours & bit ? 80 : 28, from = io_get(SYST_CVR);
        io_put(SIO_GPIO_OUT_SET, BIT(BOARD_LIGHT));
        while (((from - io_get(SYST_CVR)) & 0xffffff) < high) {
        }
        io_put(SIO_GPIO_OUT_CLR, BIT(BOARD_LIGHT));
        from = io_get(SYST_CVR);
        while (((from - io_get(SYST_CVR)) & 0xffffff) < 114) {
        }
    }
    io_irq_restore(old);
}
static void light_on(void) {
    light(0x101010);
    rest();
    light(0);
}

/* ------------------------------------------------------------------ slower */

static void changes_to(uint32_t from) {
    io_change(CLOCKS_CTRL(CLK_SYS), 1, from);
    while (io_get(CLOCKS_SELECTED(CLK_SYS)) != BIT(from)) {
    }
}
enum { PLL_OFF = BIT(5) | BIT(3) | BIT(0) };
static void with_crystal_alone(void (*what)(void)) {
    changes_to(0);
    io_set(PLL_SYS + 4, PLL_OFF);
    io_set(PLL_USB + 4, PLL_OFF);
    what();
    for (uint32_t pll = PLL_SYS; pll <= PLL_USB; pll += PLL_USB - PLL_SYS) {
        io_clear(pll + 4, BIT(5) | BIT(0));
        while (!(io_get(pll) >> 31)) {
        }
        io_clear(pll + 4, BIT(3));
    }
    changes_to(1);
}
static void nothing_at_12_mhz(void) {
    with_crystal_alone(nothing_at_full_speed);
}
static void rest_at_12_mhz(void) {
    with_crystal_alone(rest);
}
/* ------------------------------------------------------------- the stairs */

static const struct {
    const char *name;
    void (*what)(void);
    bool alone; /* not with USB, which needs its clocks */
} STEPS[] = {
    {"rest", rest, false},
    {"nothing at full speed", nothing_at_full_speed, false},
    {"products", products, false},
    {"memory", memory, false},
    {"words of the flash", flash, false},
    {"DMA from memory to memory", dma, false},
    {"eight machines of PIO", pio, false},
    {"eight slices of PWM", pwm, false},
    {"the converter without a pause", converter, false},
    {"a serial line at 1 Mbaud, to itself", serial, false},
    {"SPI at 62.5 MHz, to itself", spi, false},
    {"rest with all blocks out of reset", all_blocks_awake, false},
    {"rest with the light on", light_on, false},
    {"nothing at full speed with 12 MHz", nothing_at_12_mhz, true},
    {"rest with 12 MHz", rest_at_12_mhz, true},
};
enum { COUNT = sizeof STEPS / sizeof *STEPS };

static void say(const char *what, unsigned n, const char *name) {
    char text[80];
    size_t at = 0;
    while (*what)
        text[at++] = *what++;
    if (n >= 10)
        text[at++] = (char)('0' + n / 10);
    text[at++] = (char)('0' + n % 10);
    text[at++] = ' ';
    while (*name)
        text[at++] = *name++;
    text[at++] = '\r', text[at++] = '\n';
    hal_usb_write(BOARD_HOST, text, at);
}

int main(void) {
    hal_init();
    hal_pin_write(BOARD_LIGHT, false);
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    hal_delay_us(400);
    light(0);
    for (unsigned round = 0; round < 2; round++) {
        if (round) {
            hal_usb_init(BOARD_HOST);
            began = hal_micros();
            while (!hal_usb_connected(BOARD_HOST) && still(STEP_US))
                hal_idle();
        }
        for (int i = 0; i < 5; i++) {
            began = hal_micros();
            nops(MARK_MS * 1000);
            hal_sleep_ms(MARK_MS);
        }
        for (unsigned i = 0; i < COUNT; i++) {
            if (round && STEPS[i].alone)
                continue;
            if (round)
                say("step ", i, STEPS[i].name);
            began = hal_micros();
            STEPS[i].what();
        }
    }
    hal_usb_puts(BOARD_HOST, "that was all\r\n");
    hal_sleep_ms(500);
    rom("UB");
    for (;;)
        hal_idle();
}
