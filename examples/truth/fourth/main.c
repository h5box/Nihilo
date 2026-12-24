/* The fourth round of questions to the chip that it runs on. Sent a letter, it answers with lines `name value`, then
 * `done`. Nothing may be connected to the pins IO0 to IO7: they are driven here, and heard by the chip itself. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_spi.h"
#include "hal_store.h"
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

/* What a jump costs whose target is an instruction of `S2` or `S4`, 2 or 4 bytes, that stands `PAD` times 2 bytes
 * behind the start of a line of the cache. 1000 rounds; what is not asked about has 4 bytes. */
#define S2 ".option rvc\n c.addi a2, 1\n .option norvc\n"
#define S4 "addi a2, a2, 1\n"
#define PLACE(pad) " .balign 32\n .option rvc\n .rept " #pad "\n c.nop\n .endr\n .option norvc\n"
#define ROUNDS(name, where, body)                                                                                      \
    __attribute__((naked, noinline, used, aligned(32), section(where))) static uint32_t name(uint32_t rounds) {        \
        __asm__(".option push\n .option norvc\n mv a1, a0\n csrr a4, 0x7e2\n" body                                     \
                " addi a1, a1, -1\n bnez a1, 1b\n csrr a5, 0x7e2\n sub a0, a5, a4\n ret\n 3: jr t0\n .option pop");    \
    }

#define BRANCH(pad, first) " j 1f\n" PLACE(pad) "1: " first
#define JUMP(pad, first) " .option rvc\n .balign 4\n .option norvc\n1: nop\n j 2f\n" PLACE(pad) "2: " first
#define JUMP_REGISTER(pad, first)                                                                                      \
    " la t1, 2f\n .option rvc\n .balign 4\n .option norvc\n1: nop\n jr t1\n" PLACE(pad) "2: " first
/* The call itself stands across two words, too, where its return does. */
#define RETURN(pad, first) " j 1f\n" PLACE(pad) "1: nop\n jal t0, 3f\n" first
#define HANDLER(pad, first)                                                                                            \
    " la t1, 2f\n li t2, 0x1800\n .option rvc\n .balign 4\n .option norvc\n1: csrw mepc, t1\n csrs mstatus, t2\n "     \
    "mret\n" PLACE(pad) "2: " first

#define FOUR(kind, KIND, where)                                                                                        \
    ROUNDS(kind##_even_2, where, KIND(0, S2))                                                                          \
    ROUNDS(kind##_even_4, where, KIND(0, S4))                                                                          \
    ROUNDS(kind##_odd_2, where, KIND(1, S2))                                                                           \
    ROUNDS(kind##_odd_4, where, KIND(1, S4))
#define TELL(kind, run) run(kind##_even_2) run(kind##_even_4) run(kind##_odd_2) run(kind##_odd_4)

FOUR(ram_branch, BRANCH, ".ramcode")
FOUR(ram_jump, JUMP, ".ramcode")
FOUR(ram_jump_register, JUMP_REGISTER, ".ramcode")
FOUR(ram_return, RETURN, ".ramcode")
FOUR(ram_mret, HANDLER, ".ramcode")
FOUR(flash_branch, BRANCH, ".text.asked")
FOUR(flash_jump, JUMP, ".text.asked")
ROUNDS(flash_branch_to_28_4, ".text.asked", BRANCH(14, S4))
ROUNDS(flash_branch_to_30_2, ".text.asked", BRANCH(15, S2))
ROUNDS(flash_branch_to_30_4, ".text.asked", BRANCH(15, S4))
ROUNDS(ram_branch_to_30_4, ".ramcode", BRANCH(15, S4))
/* Straight on: 32 instructions, all across two words, or every second one of 2 bytes */
ROUNDS(ram_32_even, ".ramcode", " j 1f\n" PLACE(0) "1: .rept 32\n" S4 " .endr\n")
ROUNDS(ram_32_odd, ".ramcode", " j 1f\n" PLACE(1) "1: .rept 32\n" S4 " .endr\n")
ROUNDS(ram_16_of_2_16_of_4, ".ramcode", " j 1f\n" PLACE(0) "1: .rept 16\n" S2 S4 " .endr\n")
ROUNDS(ram_16_of_4_16_of_2, ".ramcode", " j 1f\n" PLACE(0) "1: .rept 16\n" S4 S2 " .endr\n")
/* A load in front of the jump, and one behind its target */
ROUNDS(ram_branch_odd_load, ".ramcode", " j 1f\n" PLACE(1) "1: lw a3, 0(sp)\n")
ROUNDS(ram_branch_odd_load_use, ".ramcode", " j 1f\n" PLACE(1) "1: lw a3, 0(sp)\n add a3, a3, a2\n")

static void rounds(const char *name, uint32_t (*run)(uint32_t)) {
    uint32_t before = irq_off();
    (void)run(4); /* so that the cache holds it */
    uint32_t took = run(1000);
    irq_on(before);
    say(name, (int32_t)took);
}
#define RUN(name) rounds(#name, name);

static void jumps(void) {
    TELL(ram_branch, RUN)
    TELL(ram_jump, RUN)
    TELL(ram_jump_register, RUN)
    TELL(ram_return, RUN)
    TELL(ram_mret, RUN)
    TELL(flash_branch, RUN)
    TELL(flash_jump, RUN)
    RUN(flash_branch_to_28_4)
    RUN(flash_branch_to_30_2)
    RUN(flash_branch_to_30_4)
    RUN(ram_branch_to_30_4)
    RUN(ram_32_even)
    RUN(ram_32_odd)
    RUN(ram_16_of_2_16_of_4)
    RUN(ram_16_of_4_16_of_2)
    RUN(ram_branch_odd_load)
    RUN(ram_branch_odd_load_use)
}

/* The code of the converter with a pin as `mux` and the outputs make it, while hal_adc_mv() would take away the weak
 * resistors. */
static int32_t code(uint32_t pin) {
    hal_delay_us(200);
    uint32_t sample = SARADC1_ONETIME | pin << 25 | SARADC_ATTEN_12DB;
    SARADC_ONETIME = sample;
    SARADC_INT_CLR = SARADC1_DONE;
    hal_delay_us(1);
    SARADC_ONETIME = sample | SARADC_ONETIME_START;
    while (!(SARADC_INT_RAW & SARADC1_DONE)) {
    }
    uint32_t got = SARADC1_DATA & 0xfff;
    SARADC_ONETIME = 0;
    return (int32_t)got;
}

static void levels(void) {
    for (uint8_t pin = 0; pin < 5; pin++) {
        hal_adc in = {pin, pin};
        say("adc_pin", pin);
        say(" open_mv", hal_adc_mv(in));
        uint32_t from = now();
        for (int i = 0; i < 100; i++)
            (void)hal_adc_mv(in);
        say(" cycles_for_100", (int32_t)(now() - from));
        uint32_t mux = IO_MUX_GPIO(pin);
        say(" open", code(pin));
        IO_MUX_GPIO(pin) = mux | FUN_WPD;
        say(" pulled_down", code(pin));
        IO_MUX_GPIO(pin) = mux | FUN_WPU;
        say(" pulled_up", code(pin));
        IO_MUX_GPIO(pin) = mux;
        hal_pin_write(pin, false);
        GPIO_ENABLE_W1TS = BIT(pin);
        say(" driven_low", code(pin));
        hal_pin_write(pin, true);
        say(" driven_high", code(pin));
        GPIO_ENABLE_W1TC = BIT(pin);
        hal_pin_write(pin, false);
    }
}

/* A pin with both of its weak resistors: they divide the supply. The simulation calls that a fault. */
static void both(void) {
    for (uint8_t pin = 0; pin < 5; pin++) {
        hal_adc in = {pin, pin};
        (void)hal_adc_mv(in);
        IO_MUX_GPIO(pin) |= FUN_WPU | FUN_WPD;
        say("pulled_both_ways", code(pin));
        hal_pin_mode(pin, HAL_IN);
    }
}

/* One pin that hears itself */
static uint32_t rest_of_greeting, first_of_greeting;
static void listen_to_the_greeting(void) {
    static const hal_uart port = {HAL_IO4, HAL_IO4, HAL_UART0};
    hal_uart_init(port, 115200);
    for (uint32_t from = now(); now() - from < 80000 * 15;) {
        int c = hal_uart_get(port);
        if (c >= 0 && !rest_of_greeting++)
            first_of_greeting = (uint32_t)c;
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
}

static void serial(void) {
    static const hal_uart ports[] = {{HAL_IO4, HAL_IO4, HAL_UART0}, {HAL_IO4, HAL_IO4, HAL_UART1}};
    static const uint32_t rates[] = {9600, 115200, 1000000, 5000000};
    say("greeting_bytes_behind_init", (int32_t)rest_of_greeting);
    say("greeting_first_byte", (int32_t)first_of_greeting);
    for (size_t u = 0; u < 2; u++)
        for (size_t r = 0; r < sizeof rates / sizeof rates[0]; r++) {
            hal_uart port = ports[u];
            hal_delay_us(200); /* the last stop bit */
            hal_uart_init(port, rates[r]);
            hal_delay_us(3000);
            while (hal_uart_get(port) >= 0) {
            }
            static uint8_t out[200];
            for (size_t i = 0; i < sizeof out; i++)
                out[i] = (uint8_t)(i * 37 + r);
            uint32_t from = now(), last = from;
            hal_uart_write(port, out, sizeof out);
            size_t got = 0, wrong = 0;
            while (now() - last < 80000 * 80) {
                int c = hal_uart_get(port);
                if (c < 0)
                    continue;
                wrong += got >= sizeof out || out[got] != c;
                got++;
                last = now();
            }
            hal_delay_us(200);
            say("uart", (int32_t)u);
            say(" baud", (int32_t)rates[r]);
            say(" got_of_200", (int32_t)got);
            say(" wrong", (int32_t)wrong);
            say(" cycles_until_last", (int32_t)(last - from));
            /* One byte: how late the program hears of it */
            from = now();
            hal_uart_write(port, out, 1);
            while (hal_uart_get(port) < 0 && now() - from < 80000 * 20) {
            }
            say(" cycles_for_one", (int32_t)(now() - from));
        }
    hal_pin_mode(HAL_IO4, HAL_IN);
}

static void words(void) {
    static const hal_spi bus = {HAL_IO4, HAL_IO6, HAL_IO6};
    static const uint32_t rates[] = {100000, 1000000, 10000000, 40000000};
    static uint8_t out[130], in[130];
    for (int mode = 0; mode < 4; mode++)
        for (size_t r = 0; r < sizeof rates / sizeof rates[0]; r++) {
            for (size_t i = 0; i < sizeof out; i++)
                out[i] = (uint8_t)(i * 73 + 11 * mode + r), in[i] = 0;
            say("spi_mode", mode);
            say(" init", hal_spi_init(bus, rates[r], mode));
            say(" hertz", (int32_t)rates[r]);
            uint32_t from = now();
            hal_spi_exchange(bus, HAL_IO5, out, in, sizeof out);
            uint32_t took = now() - from;
            size_t wrong = 0;
            for (size_t i = 0; i < sizeof out; i++)
                wrong += in[i] != out[i];
            say(" wrong_of_130", (int32_t)wrong);
            say(" cycles", (int32_t)took);
            hal_pin_mode(HAL_IO5, HAL_OUT);
            hal_pin_write(HAL_IO5, true);
            from = now();
            uint16_t word = hal_spi_exchange16(bus, HAL_IO5, 0xa53c);
            took = now() - from;
            say(" word", word);
            say(" cycles_for_word", (int32_t)took);
        }
    for (uint8_t pin = 4; pin < 7; pin++)
        hal_pin_mode(pin, HAL_IN);
}

/* I2C with nobody there: only the weak resistors of the pins hold the lines up, or one of them down. */
static void wires(void) {
    static const hal_i2c bus = {HAL_IO4, HAL_IO5};
    static const uint32_t rates[] = {100000, 400000};
    uint8_t byte = 0;
    for (size_t r = 0; r < 2; r++) {
        for (int k = 0; k < 3; k++) {
            hal_i2c_init(bus, rates[r]);
            IO_MUX_GPIO(HAL_IO4) = (IO_MUX_GPIO(HAL_IO4) & ~(FUN_WPU | FUN_WPD)) | (k == 1 ? FUN_WPD : FUN_WPU);
            IO_MUX_GPIO(HAL_IO5) = (IO_MUX_GPIO(HAL_IO5) & ~(FUN_WPU | FUN_WPD)) | (k == 2 ? FUN_WPD : FUN_WPU);
            hal_delay_us(200);
            uint32_t from = now();
            int e = hal_i2c_read(bus, 0x44, &byte, 1);
            uint32_t took = now() - from;
            say(k == 0 ? "i2c_nobody" : k == 1 ? "i2c_sda_low" : "i2c_scl_low", e);
            say(" hertz", (int32_t)rates[r]);
            say(" cycles", (int32_t)took);
        }
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO5, HAL_IN);
}

/* Cycles between the changes of a pin */
static uint32_t changes[40];
HAL_IN_RAM static uint32_t watch(uint32_t pin, uint32_t most, uint32_t cycles) {
    uint32_t before = irq_off(), from = now(), last = from, n = 0, was = GPIO_IN >> pin & 1;
    while (n < most) {
        uint32_t t = now(), is = GPIO_IN >> pin & 1;
        if (t - from > cycles)
            break;
        if (is != was) {
            changes[n++] = is ? t - last : last - t; /* negative: it has been up */
            last = t, was = is;
        }
    }
    irq_on(before);
    return n;
}
static void say_changes(const char *name, uint32_t n) {
    hal_usb_puts(BOARD_HOST, name);
    for (uint32_t i = 1; i < n; i++) {
        hal_usb_puts(BOARD_HOST, (int32_t)changes[i] < 0 ? " +" : " -");
        int32_t took = (int32_t)changes[i];
        number(took < 0 ? -took : took);
    }
    hal_usb_puts(BOARD_HOST, "\r\n");
}

static void duty(void) {
    /* The first call has no frequency; then one comes: how long until the first pulse? */
    static const hal_pwm late = {HAL_IO5, HAL_LEDC2, 2};
    hal_pwm_set(late, 0, 0);
    IO_MUX_GPIO(HAL_IO5) |= FUN_IE;
    hal_delay_us(20000);
    uint32_t from = now();
    hal_pwm_set(late, 10000, 300);
    while (!hal_pin_read(HAL_IO5) && now() - from < 80000 * 200) {
    }
    say("first_pulse_after_cycles", (int32_t)(now() - from));
    /* Two outputs with one timer: the second one changes the frequency, and the first keeps its duty. */
    static const hal_pwm one = {HAL_IO6, HAL_LEDC0, 0}, other = {HAL_IO7, HAL_LEDC0, 4};
    hal_pwm_set(one, 1000, 250);
    IO_MUX_GPIO(HAL_IO6) |= FUN_IE;
    hal_delay_us(5000);
    say_changes("pwm_1k_250", watch(HAL_IO6, 8, 80000 * 20));
    hal_pwm_set(other, 4000, 500);
    say_changes("pwm_4k_by_the_other", watch(HAL_IO6, 24, 80000 * 20));
    hal_pwm_set(one, 20000, 250);
    say_changes("pwm_20k_250", watch(HAL_IO6, 24, 80000 * 20));
    hal_pwm_set(one, 20000, 750);
    say_changes("pwm_20k_750", watch(HAL_IO6, 24, 80000 * 20));
    hal_pwm_set(one, 10, 500);
    say_changes("pwm_10_500", watch(HAL_IO6, 5, 80000 * 450));
    hal_pwm_set(one, 5000000, 500);
    hal_delay_us(120000);
    say_changes("pwm_5M_500", watch(HAL_IO6, 12, 80000 * 20));
    hal_pwm_set(one, 0, 0);
    hal_delay_us(1000);
    say("off_level", hal_pin_read(HAL_IO6));
    for (uint8_t pin = 5; pin < 8; pin++)
        hal_pin_mode(pin, HAL_IN);
}

/* The last 8 KiB of the flash, which are for this */
static void settings(void) {
    static uint8_t out[HAL_STORE_BYTES], in[HAL_STORE_BYTES];
    static const size_t sizes[] = {8, 200, 2040};
    for (size_t k = 0; k < 3; k++) {
        int kept = 0, refused = 0, lost = 0;
        uint32_t longest = 0;
        for (int round = 0; round < 4; round++) {
            for (size_t i = 0; i < sizes[k]; i++)
                out[i] = (uint8_t)(now() >> 3) ^ (uint8_t)i, in[i] = 0;
            uint32_t from = now();
            int e = hal_store_write(out, sizes[k]);
            uint32_t took = now() - from;
            longest = took > longest ? took : longest;
            hal_sleep_ms(60);
            bool same = !hal_store_read(in, sizes[k]) && !__builtin_memcmp(in, out, sizes[k]);
            kept += !e && same, refused += e != 0, lost += !e && !same;
        }
        say("store_bytes", (int32_t)sizes[k]);
        say(" kept_of_4", kept);
        say(" refused", refused);
        say(" lost", lost);
        say(" longest_us", (int32_t)(longest / 80));
    }
}

int main(void) {
    listen_to_the_greeting();
    hal_usb_init(BOARD_HOST);
    static const struct {
        char key;
        void (*asks)(void);
    } all[] = {{'j', jumps}, {'a', levels}, {'b', both}, {'u', serial},
               {'s', words}, {'i', wires},  {'p', duty}, {'t', settings}};
    for (;;) {
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        for (size_t i = 0; i < sizeof all / sizeof all[0]; i++)
            if (c == all[i].key) {
                all[i].asks();
                hal_usb_puts(BOARD_HOST, "done\r\n");
            }
    }
}
