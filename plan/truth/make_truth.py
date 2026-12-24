"""Writes truth/main.c: a program that measures its own chip and says one number a line."""
import random
import sys

out = open(sys.argv[1], "w", encoding="utf-8")
p = lambda *a: print(*a, file=out)

p(r'''/* Measures the chip that it runs on. Sent a letter, it answers with lines `name value`, then `done`. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_spi.h"
#include "hal_store.h"
#include "hal_timer.h"
#include "hal_usb.h"

__attribute__((always_inline)) static inline uint32_t now(void) {
    uint32_t v;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(v));
    return v;
}

/* Not those of irq.h, which would bring everything here into RAM. */
__attribute__((always_inline)) static inline uint32_t irq_off(void) {
    uint32_t was;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was) : : "memory");
    return was & 8;
}

__attribute__((always_inline)) static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

static void number(int32_t value) {
    char text[12];
    int at = sizeof text - 1;
    uint32_t rest = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest);
    if (value < 0)
        text[--at] = '-';
    hal_usb_puts(BOARD_HOST, text + at);
}

static void say(const char *name, int32_t value) {
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, " ");
    number(value);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

typedef uint32_t block(void *p, uint32_t x, uint32_t y);

/* Cycles from in front of the first to behind the last of `count` times `body`; all instructions of
 * 32 bits unless they say otherwise, and in front of them the start of a line of the cache. */
#define BLOCK(name, where, count, body)                                                                                \
    __attribute__((naked, noinline, used, section(where))) static uint32_t name(                                       \
        __attribute__((unused)) void *p, __attribute__((unused)) uint32_t x, __attribute__((unused)) uint32_t y) {     \
        __asm__(".option push\n .option norvc\n j 1f\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n"         \
                "1: csrr a4, 0x7e2\n .rept " #count "\n" body "\n .endr\n csrr a5, 0x7e2\n sub a0, a5, a4\n ret\n"     \
                " 9: jr t0\n .option pop");                                                                            \
    }
''')

kinds = [
    ("nothing", ""),
    ("add", "add a3, a1, a2"),
    ("add16", ".option rvc\\n c.add a3, a1\\n .option norvc"),
    ("chain", "add a1, a1, a2"),
    ("mul", "mul a3, a1, a2"),
    ("mulh", "mulh a3, a1, a2"),
    ("mul_use", "mul a3, a1, a2\\n add a3, a3, a1"),
    ("divu", "divu a3, a1, a2"),
    ("rem", "rem a3, a1, a2"),
    ("lw", "lw a3, 0(a0)"),
    ("lw_use", "lw a3, 0(a0)\\n add a3, a3, a1"),
    ("lw_nop_use", "lw a3, 0(a0)\\n add t1, a1, a2\\n add a3, a3, a1"),
    ("lb", "lb a3, 1(a0)"),
    ("sw", "sw a1, 0(a0)"),
    ("sw_lw", "sw a1, 0(a0)\\n lw a3, 0(a0)"),
    ("not_taken", "bne x0, x0, 1f\\n 1:"),
    ("taken", "beq x0, x0, 1f\\n 1:"),
    ("taken_over", "beq x0, x0, 1f\\n nop\\n 1:"),
    ("jump", "j 1f\\n 1:"),
    ("call_return", "jal t0, 9f"),
    ("csr", "csrr a3, mstatus"),
]
for name, body in kinds:
    p(f'BLOCK(ram_{name}, ".ramcode", 64, "{body}")')
    p(f'BLOCK(rom_{name}, ".text.truth", 64, "{body}")')
p('BLOCK(line_code, ".text.truth", 512, "nop")')
p('BLOCK(flush, ".text.truth", 4608, "nop")')

# One jump in each of 64 lines of the cache, in an order that no prefetch can guess.
random.seed(7)
for name, offset in (("first", 0), ("last", 28)):
    order = list(range(64))
    random.shuffle(order)
    after = {order[i]: order[i + 1] for i in range(63)}
    code = [".option push", ".option norvc", "csrr a4, 0x7e2", f"j {name}_{order[0]}"]
    for k in range(64):
        code += [".balign 32"] + ["nop"] * (offset // 4) + [f"{name}_{k}: j {name}_{after[k]}" if k in after else f"{name}_{k}: j {name}_out"]
    code += [".balign 32", f"{name}_out: csrr a5, 0x7e2", "sub a0, a5, a4", "ret", ".option pop"]
    p(f'__attribute__((naked, noinline, used, section(".text.truth"))) static uint32_t scattered_{name}(void) {{')
    p('    __asm__("' + "\\n ".join(code) + '");')
    p("}")
words = 1024
p(f"static const uint32_t table[{words}] __attribute__((aligned(32))) = {{")
for i in range(0, words, 8):
    p("    " + ", ".join(f"{(i + k) * 2654435761 & 0xffffffff:#x}" for k in range(8)) + ",")
p("};")

p(r'''
static uint32_t cell[4];

/* The words of 64 lines of the table, `step` lines apart. */
HAL_IN_RAM static uint32_t reads(uint32_t step) {
    const volatile uint32_t *from = table;
    uint32_t began = now();
    for (uint32_t i = 0; i < 64; i++)
        (void)from[(i * step % 128) * 8];
    return now() - began;
}

static void instructions(void) {
    uint32_t before = irq_off();
    static const struct {
        const char *name;
        block *ram, *rom;
        uint8_t values;
    } blocks[] = {''')
for name, _ in kinds:
    p(f'        {{"{name}", ram_{name}, rom_{name}, {1 if name in ("divu", "rem") else 0}}},')
p(r'''    };
    for (size_t i = 0; i < sizeof blocks / sizeof blocks[0]; i++) {
        for (int large = 0; large <= blocks[i].values; large++) {
            uint32_t x = large ? 0xfffffff1 : 77, y = large ? 3 : 7;
            blocks[i].ram(cell, x, y);
            uint32_t ram = blocks[i].ram(cell, x, y);
            blocks[i].rom(cell, x, y);
            uint32_t rom = blocks[i].rom(cell, x, y);
            irq_on(before);
            hal_usb_puts(BOARD_HOST, large ? "large_" : "");
            hal_usb_puts(BOARD_HOST, "ram_");
            say(blocks[i].name, (int32_t)ram);
            hal_usb_puts(BOARD_HOST, large ? "large_" : "");
            hal_usb_puts(BOARD_HOST, "cached_");
            say(blocks[i].name, (int32_t)rom);
            before = irq_off();
        }
    }
    irq_on(before);
    /* Registers of units, and constants in flash, through the same instructions. */
    before = irq_off();
    uint32_t in = ram_lw((void *)&GPIO_IN, 0, 0), out = ram_sw((void *)&GPIO_OUT_W1TC, 0, 0);
    uint32_t timer = ram_lw((void *)0x60023000, 0, 0), rtc = ram_lw((void *)0x60008038, 0, 0);
    ram_lw((void *)table, 0, 0);
    uint32_t constant = ram_lw((void *)table, 0, 0);
    irq_on(before);
    say("ram_lw_gpio", (int32_t)in);
    say("ram_sw_gpio", (int32_t)out);
    say("ram_lw_systimer", (int32_t)timer);
    say("ram_lw_rtc", (int32_t)rtc);
    say("ram_lw_constant", (int32_t)constant);
}

static void cache(void) {
    uint32_t got[16];
    uint32_t before = irq_off();
    got[0] = flush(0, 0, 0);
    got[1] = line_code(0, 0, 0);
    got[2] = line_code(0, 0, 0);
    flush(0, 0, 0);
    got[3] = scattered_first();
    got[4] = scattered_first();
    flush(0, 0, 0);
    got[5] = scattered_last();
    got[6] = scattered_last();
    flush(0, 0, 0);
    got[7] = reads(1);
    got[8] = reads(1);
    flush(0, 0, 0);
    got[9] = reads(37);
    got[10] = reads(37);
    irq_on(before);
    static const char *const names[] = {
        "code_576_lines_cold", "code_64_lines_cold", "code_64_lines_warm", "jumps_64_lines_cold", "jumps_64_lines_warm",
        "jumps_to_line_ends_cold", "jumps_to_line_ends_warm", "reads_64_lines_cold", "reads_64_lines_warm",
        "reads_64_far_lines_cold", "reads_64_far_lines_warm",
    };
    for (size_t i = 0; i < sizeof names / sizeof names[0]; i++)
        say(names[i], (int32_t)got[i]);
    /* How the ROM has left the controller that fills the cache */
    say("spi0_ctrl", (int32_t)REG(0x60003008));
    say("spi0_clock", (int32_t)REG(0x60003014));
    say("spi0_user", (int32_t)REG(0x60003018));
    say("spi0_user1", (int32_t)REG(0x6000301c));
    say("spi0_user2", (int32_t)REG(0x60003020));
}

static volatile uint32_t entered;
HAL_IN_RAM static void on_edge(void) {
    entered = now();
}

static void times(void) {
    static const hal_pin pin = HAL_IO5;
    hal_pin_mode(pin, HAL_OUT);
    hal_pin_write(pin, false);
    hal_pin_watch(pin, HAL_EDGE_RISING, on_edge);
    for (int i = 0; i < 3; i++) {
        entered = 0;
        uint32_t from = now();
        hal_pin_write(pin, true);
        while (!entered) {
        }
        say("edge_to_handler", (int32_t)(entered - from));
        hal_pin_write(pin, false);
    }
    hal_pin_watch(pin, HAL_EDGE_NONE, NULL);
    hal_pin_mode(pin, HAL_IN);
    uint32_t from = now();
    hal_delay_us(1000);
    say("delay_1000us", (int32_t)(now() - from));
    from = now();
    hal_delay_us(1);
    say("delay_1us", (int32_t)(now() - from));
    from = now();
    (void)hal_micros();
    say("micros", (int32_t)(now() - from));
    from = now();
    (void)hal_millis();
    say("millis", (int32_t)(now() - from));
    static uint32_t buffer[256];
    from = now();
    __builtin_memset(buffer, 0x55, sizeof buffer);
    __asm__ volatile("" : : "r"(buffer) : "memory");
    say("memset_1024", (int32_t)(now() - from));
    from = now();
    __builtin_memcpy(buffer, buffer + 128, sizeof buffer / 2);
    __asm__ volatile("" : : "r"(buffer) : "memory");
    say("memcpy_512", (int32_t)(now() - from));
}

/* The code of the converter while the pulls of the pin are on, which hal_adc_mv() would switch off. */
static uint32_t code_with(hal_pin pin, uint8_t channel, uint32_t pulls) {
    GPIO_ENABLE_W1TC = BIT(pin);
    IO_MUX_GPIO(pin) = MCU_SEL_GPIO | FUN_DRV_DEFAULT | pulls;
    hal_delay_us(2000);
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++) {
        uint32_t sample = SARADC1_ONETIME | (uint32_t)channel << 25 | SARADC_ATTEN_12DB;
        SARADC_ONETIME = sample;
        SARADC_INT_CLR = SARADC1_DONE;
        hal_delay_us(2);
        SARADC_ONETIME = sample | SARADC_ONETIME_START;
        while (!(SARADC_INT_RAW & SARADC1_DONE)) {
        }
        sum += SARADC1_DATA & 0xfff;
        SARADC_ONETIME = 0;
    }
    return sum;
}

static void analog(void) {
    static const hal_pin pins[] = {HAL_IO0, HAL_IO1, HAL_IO3, HAL_IO4};
    static const uint8_t channels[] = {0, 1, 3, 4};
    say("efuse_calibration_version", (int32_t)(EFUSE_SYS_PART1(4) & 3));
    say("efuse_part1_5", (int32_t)EFUSE_SYS_PART1(5));
    say("efuse_part1_6", (int32_t)EFUSE_SYS_PART1(6));
    say("efuse_part1_7", (int32_t)EFUSE_SYS_PART1(7));
    for (size_t i = 0; i < sizeof pins; i++) {
        hal_adc in = {pins[i], channels[i]};
        say("pin", pins[i]);
        hal_pin_mode(pins[i], HAL_OUT);
        hal_pin_write(pins[i], false);
        hal_delay_us(100);
        uint32_t from = now();
        int mv = hal_adc_mv(in);
        uint32_t took = now() - from;
        say(" driven_low_then_left_mv", mv);
        say(" conversion_cycles", (int32_t)took);
        say(" code16_pulled_down", (int32_t)code_with(pins[i], channels[i], FUN_WPD));
        say(" code16_both_pulls", (int32_t)code_with(pins[i], channels[i], FUN_WPD | FUN_WPU));
        say(" code16_pulled_up", (int32_t)code_with(pins[i], channels[i], FUN_WPU));
        hal_pin_mode(pins[i], HAL_IN);
    }
}

static void serial(void) {
    static const uint32_t bauds[] = {9600, 115200, 1000000, 5000000};
    static const hal_uart port = {HAL_IO5, HAL_IO5, 1};
    for (size_t b = 0; b < sizeof bauds / sizeof bauds[0]; b++) {
        hal_uart_init(port, bauds[b]);
        hal_delay_us(300);
        while (hal_uart_get(port) >= 0) {
        }
        static const char text[] = "0123456789abcdefghijklmnopqrstuvwxyzABCD";
        uint32_t from = now(), right = 0;
        hal_uart_write(port, text, 40);
        for (uint32_t since = hal_micros(); right < 40 && hal_micros() - since < 100000;) {
            int c = hal_uart_get(port);
            if (c >= 0) {
                if (c != text[right])
                    break;
                right++;
            }
        }
        uint32_t took = now() - from;
        say("uart_baud", (int32_t)bauds[b]);
        say(" right_of_40", (int32_t)right);
        say(" cycles", (int32_t)took);
    }
    hal_pin_mode(HAL_IO5, HAL_IN);
}

static void spi(void) {
    static const uint32_t rates[] = {1000000, 10000000, 20000000, 40000000};
    static const hal_spi bus = {HAL_IO4, HAL_IO5, HAL_IO5};
    static uint8_t out[128], in[128];
    for (size_t i = 0; i < sizeof out; i++)
        out[i] = (uint8_t)(i * 73 + 5);
    hal_pin_mode(HAL_IO6, HAL_OUT);
    hal_pin_write(HAL_IO6, true);
    for (size_t r = 0; r < sizeof rates / sizeof rates[0]; r++) {
        say("spi_hertz", hal_spi_init(bus, rates[r], 0));
        __builtin_memset(in, 0, sizeof in);
        uint32_t from = now();
        hal_spi_exchange(bus, HAL_IO6, out, in, sizeof out);
        uint32_t took = now() - from, right = 0;
        while (right < sizeof out && in[right] == out[right])
            right++;
        say(" right_of_128", (int32_t)right);
        say(" cycles", (int32_t)took);
        from = now();
        hal_spi_exchange16(bus, HAL_IO6, 0x1234);
        say(" exchange16_cycles", (int32_t)(now() - from));
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO5, HAL_IN);
    hal_pin_mode(HAL_IO6, HAL_IN);
}

HAL_IN_RAM static uint32_t until(uint32_t mask, uint32_t level) {
    uint32_t since = now(), t;
    do {
        t = now();
    } while ((GPIO_IN & mask) != level && t - since < 80000000);
    return t;
}

static void pwm(void) {
    static const hal_pwm out = {HAL_IO6, HAL_LEDC0, 0};
    static const struct {
        uint32_t hertz, permille;
    } ask[] = {{1000, 250}, {20000, 333}, {100000, 500}, {50, 75}};
    const uint32_t mask = BIT(HAL_IO6);
    for (size_t i = 0; i < sizeof ask / sizeof ask[0]; i++) {
        hal_pwm_set(out, ask[i].hertz, ask[i].permille);
        IO_MUX_GPIO(HAL_IO6) |= FUN_IE;
        hal_delay_us(50000);
        uint32_t before = irq_off();
        until(mask, 0);
        uint32_t rise = until(mask, mask), fall = until(mask, 0), again = until(mask, mask);
        irq_on(before);
        say("pwm_hertz", (int32_t)ask[i].hertz);
        say(" period_cycles", (int32_t)(again - rise));
        say(" high_cycles", (int32_t)(fall - rise));
    }
    hal_pwm_set(out, 1000, 0);
    hal_pin_mode(HAL_IO6, HAL_IN);
}

static void store(void) {
    static uint8_t block[200];
    say("store_read_before", hal_store_read(block, sizeof block));
    say(" first_byte", block[0]);
    uint8_t next = (uint8_t)(block[0] + 1);
    for (size_t i = 0; i < sizeof block; i++)
        block[i] = (uint8_t)(next + i);
    uint32_t from = hal_micros();
    int r = hal_store_write(block, sizeof block);
    say("store_write", r);
    say(" micros", (int32_t)(hal_micros() - from));
    __builtin_memset(block, 0, sizeof block);
    say("store_read_after", hal_store_read(block, sizeof block));
    say(" first_byte", block[0]);
    say(" last_byte", block[sizeof block - 1]);
}

static void sleeping(void) {
    uint32_t from = hal_micros(), cycles = now();
    hal_sleep_ms(100);
    say("sleep_100ms_micros", (int32_t)(hal_micros() - from));
    say(" cycles_counted", (int32_t)(now() - cycles));
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    uint32_t started = hal_micros();
    for (;;) {
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        switch (c) {
        case '?':
            say("truth 1, reset", hal_reset_reason());
            say("main_at_micros", (int32_t)started);
            break;
        case 'i':
            instructions();
            break;
        case 'c':
            cache();
            break;
        case 't':
            times();
            break;
        case 'a':
            analog();
            break;
        case 'u':
            serial();
            break;
        case 's':
            spi();
            break;
        case 'p':
            pwm();
            break;
        case 'n':
            store();
            break;
        case 'z':
            sleeping();
            break;
        case 'b':
            hal_usb_puts(BOARD_HOST, "watchdog of 1000 ms, not fed\r\n");
            hal_watchdog_start(1000);
            for (;;) {
            }
        default:
            continue;
        }
        hal_usb_puts(BOARD_HOST, "done\r\n");
    }
}''')
out.close()
