#include "board.h"
#include "expander_drv.h"
#include "hal.h"
#include "tca9548a_drv.h"

/* All four have the address that belongs to low address pins. */
#define ADDRESS 0x20

typedef struct {
    const char *name;
    uint8_t branch;
    int (*inputs)(uint16_t which);
    int (*write)(uint16_t pins);
    int (*read)(uint16_t *pins);
    uint16_t out, in, key;
} expander;

/* A pin of the PCF8574 is read after a 1 has been written to it. */
enum { PCF_INPUTS = 0xfe };
static int pcf_inputs(uint16_t which) {
    return (uint8_t)which == PCF_INPUTS ? 0 : HAL_ERANGE;
}
static int pcf_write(uint16_t pins) {
    return pcf8574_write(BOARD_BUS, ADDRESS, (uint8_t)(pins | PCF_INPUTS));
}
static int pcf_read(uint16_t *pins) {
    uint8_t low = 0;
    int e = pcf8574_read(BOARD_BUS, ADDRESS, &low);
    *pins = low;
    return e;
}

static int tca_inputs(uint16_t which) {
    return tca9555_inputs(BOARD_BUS, ADDRESS, which);
}
static int tca_write(uint16_t pins) {
    return tca9555_write(BOARD_BUS, ADDRESS, pins);
}
static int tca_read(uint16_t *pins) {
    return tca9555_read(BOARD_BUS, ADDRESS, pins);
}

static int mcp_inputs(uint16_t which) {
    which &= (uint16_t)~MCP23017_OUTPUTS;
    int e = mcp23017_inputs(BOARD_BUS, ADDRESS, which, 0x3ffe & which);
    return e ? e : mcp23017_interrupts(BOARD_BUS, ADDRESS, 0x4000);
}
static int mcp_write(uint16_t pins) {
    return mcp23017_write(BOARD_BUS, ADDRESS, pins);
}
static int mcp_read(uint16_t *pins) {
    return mcp23017_read(BOARD_BUS, ADDRESS, pins);
}

static const expander all[] = {
    {"pcf8574", 0x01, pcf_inputs, pcf_write, pcf_read, 0x01, 0x02, 0x80},
    {"tca9535", 0x02, tca_inputs, tca_write, tca_read, 0x0001, 0x0100, 0x8000},
    {"tca9555", 0x04, tca_inputs, tca_write, tca_read, 0x0001, 0x0100, 0x8000},
    {"mcp23017", 0x08, mcp_inputs, mcp_write, mcp_read, 0x0001, 0x0100, 0x4000},
};
enum { COUNT = sizeof all / sizeof all[0] };

/* What the input sees of the output, once low and once high. */
static const char *loop(const expander *e) {
    uint16_t low, high;
    if (tca9548a_choose(BOARD_BUS, BOARD_SW_ADDRESS, e->branch))
        return " no branch";
    if (e->write(0) || e->inputs((uint16_t)~e->out) || e->read(&low))
        return " no answer";
    if (e->write(e->out) || e->read(&high))
        return " no answer";
    return !(low & (e->in | e->out)) && (high & (e->in | e->out)) == (e->in | e->out) ? " ok" : " wrong";
}

/* Reading each of them lets go of its line. */
static bool keys(bool pressed) {
    bool good = true;
    for (int i = 0; i < COUNT; i++) {
        uint16_t pins = 0;
        good &= !tca9548a_choose(BOARD_BUS, BOARD_SW_ADDRESS, all[i].branch) && !all[i].read(&pins);
        good &= !(pins & all[i].key) == pressed;
    }
    return good;
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_IRQ, HAL_IN);
    hal_pin_mode(BOARD_IRQ_MCP, HAL_IN);
    hal_uart_init(BOARD_SERIAL, 115200);
    /* BOARD_BUS_HERTZ knows of the switch, not of the PCF8574 behind it. */
    hal_i2c_init(BOARD_BUS, 100000);
    hal_sleep_ms(2);
    for (int i = 0; i < COUNT; i++) {
        hal_uart_puts(BOARD_SERIAL, all[i].name);
        hal_uart_puts(BOARD_SERIAL, loop(&all[i]));
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
    hal_sleep_ms(1);
    keys(false);
    for (bool pressed = true;; pressed = !pressed) {
        hal_uart_puts(BOARD_SERIAL,
                      hal_pin_read(BOARD_IRQ) && hal_pin_read(BOARD_IRQ_MCP) ? "quiet\n" : "irq too early\n");
        while (hal_pin_read(BOARD_IRQ) || hal_pin_read(BOARD_IRQ_MCP))
            hal_sleep_ms(1);
        bool good = keys(pressed);
        hal_sleep_ms(1);
        hal_uart_puts(BOARD_SERIAL, pressed ? "pressed" : "released");
        hal_uart_puts(BOARD_SERIAL, good ? " ok " : " wrong ");
    }
}
