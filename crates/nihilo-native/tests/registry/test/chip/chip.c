/* chip.c - the outside of the core of `Chip`.
 *
 * Interrupts: a cause that is both pending and enabled takes the core to
 * CHIP_VECTOR, unless it is in the handler already; MRET takes it back. WFI ends
 * with the next cause that is enabled. */
#include "chip.h"
#include "nh_cpu.h"

#include <string.h>

NH_SOC_DECLARE(chip);

enum { PINS = 8, TX = PIN_P2, RX = PIN_P3, SDA = PIN_P4, SCL = PIN_P5 };

typedef struct soc {
    nh_cpu cpu;
    uint8_t ram[CHIP_RAM];
    uint32_t out, dir, pull, pending, enable, repeat, baud, speed;
    uint32_t epc;
    bool handling;
    nh_time since;     /* the clock runs as it does */
    nh_time interrupt; /* taken then; NH_NEVER: none */
    nh_time alarm;
    nh_time send_at, receive_at;
    uint32_t send, receive; /* bits to come, a 1 behind the last; the frame so far */
    uint8_t received;
    nh_time bus_at;
    uint32_t command, bus; /* what was read, with the acknowledge */
    int32_t quarter;       /* of a bit, counted from the START */
} soc;

uint8_t *chip_ram(void *state) {
    return ((soc *)state)->ram;
}

static nh_time cycles(const soc *s, uint32_t count) {
    return (nh_time)((unsigned __int128)count * s->cpu.period_fs / 1000);
}

static void plan(nh_part *p, const soc *s) {
    const nh_time times[] = {s->interrupt, s->alarm, s->send_at, s->receive_at, s->bus_at};
    nh_time first = NH_NEVER;
    for (size_t i = 0; i < sizeof times / sizeof *times; i++) {
        first = times[i] < first ? times[i] : first;
    }
    nh_wake_at(p, first);
}

/* Registers are not up to date inside a read or a write, so an interrupt waits
 * for the wake-up. */
static void look_for_interrupt(nh_part *p, soc *s) {
    bool now = s->pending & s->enable && (!s->handling || s->cpu.asleep);
    s->interrupt = now ? nh_now(p) : NH_NEVER;
    plan(p, s);
}

static void cause(nh_part *p, soc *s, uint32_t what) {
    s->pending |= what;
    look_for_interrupt(p, s);
}

static void take_interrupt(nh_part *p, soc *s) {
    s->interrupt = NH_NEVER;
    if (!s->handling) {
        s->handling = true;
        s->epc = s->cpu.pc;
        s->cpu.pc = CHIP_VECTOR;
    }
    if (s->cpu.asleep) {
        nh_core_resume(p, 0);
    }
}

/* ----------------------------------------------------------------- pins */

/* The serial port and the bus have their pins while they are in use. */
static void show_pins(nh_part *p, const soc *s) {
    for (int i = 0; i < PINS; i++) {
        bool taken = (i == TX && s->baud) || ((i == SDA || i == SCL) && s->speed);
        if (!taken) {
            nh_drive(p, i, !(s->dir >> i & 1) ? NH_Z : s->out >> i & 1 ? NH_HIGH : NH_LOW);
        }
        nh_pull(p, i, s->pull >> i & 1 ? NH_HIGH : NH_Z);
    }
}

static uint32_t read_pins(nh_part *p) {
    uint32_t in = 0;
    for (int i = 0; i < PINS; i++) {
        in |= (uint32_t)nh_level(p, i) << i;
    }
    return in;
}

/* ---------------------------------------------------------- serial port */

static void send_bit(nh_part *p, soc *s) {
    if (s->send == 1) {
        s->send = 0;
        s->send_at = NH_NEVER;
        cause(p, s, SENT);
        return;
    }
    nh_drive(p, TX, s->send & 1 ? NH_HIGH : NH_LOW);
    s->send >>= 1;
    s->send_at = nh_now(p) + cycles(s, s->baud);
}

/* `receive` begins with a 1 that is pushed out by eight bits. */
static void receive_bit(nh_part *p, soc *s) {
    s->receive = s->receive << 1 | nh_level(p, RX);
    s->receive_at = nh_now(p) + cycles(s, s->baud);
    if (s->receive >> 9) {
        uint8_t byte = 0;
        for (int i = 0; i < 8; i++) {
            byte = (uint8_t)(byte | (s->receive >> (8 - i) & 1) << i);
        }
        s->receive = 0;
        s->receive_at = NH_NEVER;
        s->received = byte;
        cause(p, s, RECEIVED);
    }
}

/* ------------------------------------------------------------------ bus */

static void line(nh_part *p, int pin, bool high) {
    nh_drive(p, pin, high ? NH_Z : NH_LOW);
}

/* Bits of a byte, most significant first, then the acknowledge. */
static bool bus_bit(const soc *s, int bit) {
    if (s->command & BUS_READ) {
        return bit < 8 || s->command & BUS_LAST;
    }
    return bit == 8 || s->command >> (7 - bit) & 1;
}

/* START, if asked for, takes four quarters, every bit four, STOP three. SDA
 * changes in the middle of the low half, so the target has a quarter to act. */
static void bus_step(nh_part *p, soc *s) {
    int quarter = s->quarter++, bit = quarter / 4;
    s->bus_at = nh_now(p) + cycles(s, s->speed);
    if (quarter < 0) {
        static const struct {
            int pin;
            bool high;
        } start[4] = {{SDA, true}, {SCL, true}, {SDA, false}, {SCL, false}};
        line(p, start[quarter + 4].pin, start[quarter + 4].high);
    } else if (bit < 9 && quarter % 4 == 0) {
        line(p, SDA, bus_bit(s, bit));
    } else if (bit < 9 && quarter % 4 == 1) {
        line(p, SCL, true);
    } else if (bit < 9 && quarter % 4 == 2) {
        s->bus = s->bus << 1 | nh_level(p, SDA);
    } else if (bit < 9) {
        line(p, SCL, false);
    } else if (s->command & BUS_STOP && quarter < 39) {
        line(p, quarter == 37 ? SCL : SDA, quarter != 36);
    } else {
        /* The byte with the acknowledge in front, as IO_BUS shows it. */
        s->bus = (s->bus >> 1 & 0xff) | (s->bus & 1) << 8;
        s->bus_at = NH_NEVER;
        cause(p, s, BUS_DONE);
    }
}

static void command_bus(nh_part *p, soc *s, uint32_t command) {
    s->command = command;
    s->quarter = command & BUS_START ? -4 : 0;
    s->bus = 0;
    s->bus_at = nh_now(p);
}

/* ------------------------------------------------------------ registers */

uint32_t chip_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    soc *s = state;
    (void)bytes;
    switch (addr - CHIP_IO) {
    case IO_OUT:
        return s->out;
    case IO_DIR:
        return s->dir;
    case IO_IN:
        return read_pins(p);
    case IO_TICKS:
        return (uint32_t)((unsigned __int128)(nh_now(p) - s->since) * 1000 / s->cpu.period_fs);
    case IO_PENDING:
        return s->pending;
    case IO_SERIAL:
        return s->received;
    case IO_BUS:
        return s->bus;
    case IO_KEEP: {
        uint32_t kept;
        nh_flash_load(p, CHIP_FLASH - sizeof kept, &kept, sizeof kept);
        return kept;
    }
    case IO_MEASURE:
        nh_note(p, "%.9f V, %.9f C", nh_volts(p, PIN_VDD), nh_ambient(p));
        return 0;
    default:
        nh_fault(p, "reads from 0x%08x", (unsigned)addr);
        return 0;
    }
}

void chip_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    soc *s = state;
    (void)bytes;
    switch (addr - CHIP_IO) {
    case IO_OUT:
        s->out = value;
        show_pins(p, s);
        break;
    case IO_DIR:
        s->dir = value;
        show_pins(p, s);
        break;
    case IO_PULL:
        s->pull = value;
        show_pins(p, s);
        break;
    case IO_ALARM:
        s->alarm = value ? nh_now(p) + cycles(s, value) : NH_NEVER;
        break;
    case IO_REPEAT:
        s->repeat = value;
        break;
    case IO_PENDING:
        s->pending &= ~value;
        break;
    case IO_ENABLE:
        s->enable = value;
        break;
    case IO_CYCLE:
        nh_core_clock(p, value, 0);
        s->since = nh_now(p);
        break;
    case IO_BAUD:
        s->baud = value;
        nh_drive(p, TX, NH_HIGH);
        break;
    case IO_SERIAL:
        /* Start bit, eight bits, stop bit. */
        s->send = (value & 0xff) << 1 | 0x600;
        s->send_at = nh_now(p);
        break;
    case IO_SPEED:
        s->speed = value;
        break;
    case IO_BUS:
        command_bus(p, s, value);
        break;
    case IO_KEEP:
        nh_note(p, "keeps %u", (unsigned)value);
        nh_flash_store(p, CHIP_FLASH - sizeof value, &value, sizeof value);
        nh_flash_waits(p, nh_now(p) + 100 * NH_US);
        nh_note(p, "waits from %llu", (unsigned long long)nh_now(p));
        break;
    case IO_LEAP:
        nh_core_resume(p, value * NH_US);
        break;
    case IO_PRINT:
        nh_console(p, (uint8_t)value);
        break;
    case IO_LOAD:
        nh_load(p, PIN_VDD, value * 1e-6);
        break;
    default:
        nh_fault(p, "writes to 0x%08x", (unsigned)addr);
    }
    look_for_interrupt(p, s);
}

uint32_t chip_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    (void)state, (void)op, (void)value, (void)write;
    nh_fault(p, "has no register 0x%03x", (unsigned)csr);
    return 0;
}

void chip_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    soc *s = state;
    if (event == NH_CPU_MRET) {
        s->cpu.pc = s->epc;
        s->handling = false;
        look_for_interrupt(p, s);
    } else if (event == NH_CPU_WFI) {
        s->cpu.asleep = !(s->pending & s->enable);
    } else {
        nh_fault(p, "event %d (0x%08x)", (int)event, (unsigned)arg);
        s->cpu.asleep = 1;
        s->enable = 0;
    }
}

/* ------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    soc *s = state;
    if (!on) {
        return;
    }
    const nh_firmware *f = nh_firmware_of(p);
    nh_core_lags(p);
    nh_core_clock(p, 125000000, 0); /* 8 MHz */
    s->since = nh_now(p);
    s->interrupt = s->alarm = s->send_at = s->receive_at = s->bus_at = NH_NEVER;
    if (f) {
        s->cpu.pc = f->flash_base;
        nh_core_resume(p, 10 * NH_US);
    }
}

static void wake(nh_part *p, void *state) {
    soc *s = state;
    nh_time now = nh_now(p);
    if (s->interrupt == now) {
        take_interrupt(p, s);
    }
    if (s->alarm == now) {
        s->alarm = s->repeat ? now + cycles(s, s->repeat) : NH_NEVER;
        nh_note(p, "alarm at %llu", (unsigned long long)now);
        cause(p, s, TIMER);
    }
    if (s->send_at == now) {
        send_bit(p, s);
    }
    if (s->receive_at == now) {
        receive_bit(p, s);
    }
    if (s->bus_at == now) {
        bus_step(p, s);
    }
    plan(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    soc *s = state;
    /* For one of the pins without need, so that some edges have to come again. */
    if (pin == PIN_P1 && !nh_core_ready(p)) {
        return;
    }
    if (pin == PIN_P0) {
        cause(p, s, PIN0);
    }
    if (pin == RX && !high && s->baud && s->receive_at == NH_NEVER) {
        s->receive = 1;
        s->receive_at = nh_now(p) + cycles(s, s->baud + s->baud / 2);
    }
    plan(p, s);
}

const nh_model chip = {
    .name = "chip",
    .state_size = sizeof(soc),
    .power = power,
    .wake = wake,
    .edge = edge,
};
