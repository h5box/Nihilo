/* Third round: a CAN controller that is alone on its bus, and the signal for lamps as another unit sees it. Sent a
 * letter, it answers with lines `name value`, then `done`. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_can.h"
#include "hal_spi.h"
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

/* One pin is both, so the controller hears itself and nobody else: every frame lacks its acknowledge. */
static void alone(void) {
    static const hal_can bus = {HAL_IO5, HAL_IO5};
    static const uint32_t rates[] = {1000000, 250000};
    for (size_t r = 0; r < sizeof rates / sizeof rates[0]; r++) {
        say("can_init", hal_can_init(bus, rates[r], 0));
        say(" bit_rate", (int32_t)rates[r]);
        IO_MUX_GPIO(HAL_IO5) |= FUN_IE;
        hal_can_accept(bus, 0, 0, false);
        hal_delay_us(1000);
        static uint8_t errors[64];
        hal_can_frame f = {.id = 0x123, .length = 8, .data = {1, 2, 3, 4, 5, 6, 7, 8}};
        say(" send", hal_can_send(bus, &f));
        /* The counter grows by 8 with every attempt until 128. */
        uint32_t step = 80000000 / rates[r] * 40, from = now();
        for (size_t i = 0; i < sizeof errors; i++) {
            while (now() - from < step * i) {
            }
            errors[i] = (uint8_t)hal_can_status(bus).send_errors;
        }
        hal_usb_puts(BOARD_HOST, " errors_every_40_bits");
        for (size_t i = 0; i < sizeof errors; i++) {
            hal_usb_puts(BOARD_HOST, " ");
            number(errors[i]);
        }
        hal_usb_puts(BOARD_HOST, "\r\n");
        hal_delay_us(50000);
        hal_can_health h = hal_can_status(bus);
        say(" state_later", h.state);
        say(" send_errors", h.send_errors);
        say(" receive_errors", h.receive_errors);
        int room = 0;
        while (room < 20 && !hal_can_send(bus, &f))
            room++;
        say(" more_frames_queued", room);
        hal_can_frame got;
        say(" received", hal_can_get(bus, &got));
    }
    hal_pin_mode(HAL_IO5, HAL_IN);
}

static const hal_spi eye = {HAL_IO4, HAL_IO7, HAL_IO6};
static uint8_t samples[64];
static volatile int armed;

/* In the middle of the train: 512 looks at the pin, 25 ns apart. */
static void look(void *context) {
    static uint8_t none[64];
    (void)context;
    if (armed && --armed == 0)
        hal_spi_exchange(eye, HAL_NO_PIN, none, samples, sizeof samples);
}

static void lamps(void) {
    static const hal_pwm out = {HAL_IO6, HAL_LEDC0, 0};
    static const struct {
        uint16_t zero, one, period;
    } ask[] = {{300, 900, 1250}, {400, 800, 1250}, {250, 600, 900}};
    static uint8_t data[60];
    for (size_t i = 0; i < sizeof data; i++)
        data[i] = 0xc5;
    say("eye_hertz", hal_spi_init(eye, 40000000, 0));
    hal_every(10000, look, NULL);
    for (size_t k = 0; k < sizeof ask / sizeof ask[0]; k++) {
        hal_pulses(out, data, 0, ask[k].zero, ask[k].one, ask[k].period);
        IO_MUX_GPIO(HAL_IO6) |= FUN_IE;
        __builtin_memset(samples, 0, sizeof samples);
        armed = 3;
        uint32_t from = now();
        int e = hal_pulses(out, data, sizeof data, ask[k].zero, ask[k].one, ask[k].period);
        uint32_t took = now() - from;
        say("pulses", e);
        say(" zero_ns", ask[k].zero);
        say(" one_ns", ask[k].one);
        say(" period_ns", ask[k].period);
        say(" cycles_for_480", (int32_t)took);
        /* How long it was up and down, in looks of 25 ns, without the first, which began before. */
        hal_usb_puts(BOARD_HOST, " looks_up_and_down");
        int before = samples[0] >> 7, run = 0, told = -1;
        for (size_t i = 0; i < 512 && told < 20; i++) {
            int now_is = samples[i / 8] >> (7 - i % 8) & 1;
            if (now_is == before) {
                run++;
                continue;
            }
            if (told >= 0) {
                hal_usb_puts(BOARD_HOST, before ? " +" : " -");
                number(run);
            }
            told++;
            before = now_is;
            run = 1;
        }
        hal_usb_puts(BOARD_HOST, "\r\n");
        hal_delay_us(500);
    }
    hal_every(0, NULL, NULL);
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO6, HAL_IN);
    hal_pin_mode(HAL_IO7, HAL_IN);
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    for (;;) {
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        if (c == 'c')
            alone();
        else if (c == 'l')
            lamps();
        else
            continue;
        hal_usb_puts(BOARD_HOST, "done\r\n");
    }
}
