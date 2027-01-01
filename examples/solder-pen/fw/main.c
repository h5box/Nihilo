/* A soldering iron: it heats while somebody holds it, waits at 150 C when it has lain still for half a minute, and is
 * off two minutes later. */
#include "board.h"
#include "button.h"
#include "hal_store.h"
#include "heat.h"
#include "lis2dw12_drv.h"
#include "oled32.h"

enum {
    COLDEST = 150, /* the lead-free solders melt at 217 C; less than this no solder does */
    HOTTEST = 420, /* the circuit beside this program cuts off from 460 C on */
    USUAL = 320,
    STEP = 10,
    WAITING = 150,
    WAITS_MS = 30000,
    OFF_MS = 150000,
    MOVED_MILLI_G = 60,
    HELD_MS = 500,   /* a button that is held goes on by itself */
    KEEPS_MS = 3000, /* a setting that has stayed so long is worth a page of the flash */
    WATCHDOG_MS = 1000,
    AGAIN_MS = 500, /* between two tries to reach a display that did not answer */
};

typedef enum { WORKS, WAITS, OFF } mode;

/* What stands on the display: less than 0, or nothing, is not known. */
static int shown, set, watts;
static const char *said;
/* It has not heard something. */
static bool lost;

static void show(uint8_t x, uint8_t page, uint8_t scale, const char *text) {
    if (!lost && oled_text(BOARD_BUS, BOARD_SCREEN_ADDRESS, x, page, scale, text))
        lost = true;
}

/* Starts the display with nothing on it but what never changes. */
static void fresh(void) {
    lost = oled32_init(BOARD_BUS, BOARD_SCREEN_ADDRESS) != 0;
    shown = set = watts = -1;
    said = NULL;
    show(84, 0, 1, "to");
}

/* `places` wide, blanks in front. */
static void number(char *to, int n, int places) {
    to[places] = 0;
    for (int i = places - 1; i >= 0; i--, n /= 10)
        to[i] = n || i == places - 1 ? (char)('0' + n % 10) : ' ';
}

/* 16 letters, or what was there before shines through. */
static const char *message(const heat_view *v, mode m, int wanted) {
    switch (v->state) {
    case HEAT_NO_TIP:
        return "No tip: unplug  ";
    case HEAT_WEAK:
        return "Charger too weak";
    case HEAT_SWITCH:
        return "Broken switch   ";
    case HEAT_BLIND:
        return "No sense of heat";
    case HEAT_CUT_OFF:
        return "Cut off: unplug ";
    default:
        break;
    }
    if (m == OFF)
        return "Off: press      ";
    if (m == WAITS)
        return "Waits: move it  ";
    return v->celsius > wanted - 8 && v->celsius < wanted + 8 ? "Ready           " : "Heating         ";
}

static void picture(const heat_view *v, mode m, int wanted) {
    char text[8];
    int celsius = v->celsius < 0 ? 0 : v->celsius;
    /* What somebody solders with is steady: one degree up and down tells nothing. */
    if (celsius > wanted - 3 && celsius < wanted + 3)
        celsius = wanted;
    if (celsius != shown) {
        number(text, shown = celsius, 3);
        show(0, 0, 3, text);
    }
    if (wanted != set) {
        number(text, set = wanted, 3);
        show(104, 0, 1, text);
    }
    if (v->watts != watts) {
        number(text, watts = v->watts, 2);
        text[2] = 'W';
        text[3] = 0;
        show(104, 2, 1, text);
    }
    if (message(v, m, wanted) != said)
        show(0, 3, 1, said = message(v, m, wanted));
}

static bool moved(void) {
    static int16_t was[3];
    int16_t now[3] = {was[0], was[1], was[2]};
    bool any = false;
    /* A chip that is silent leaves the iron still, and that ends with the heat off. */
    if (lis2dw12_read(BOARD_BUS, BOARD_MOTION_ADDRESS, now))
        return false;
    for (int i = 0; i < 3; i++) {
        any = any || now[i] - was[i] > MOVED_MILLI_G || was[i] - now[i] > MOVED_MILLI_G;
        was[i] = now[i];
    }
    return any;
}

int main(void) {
    static button_state more, less;
    hal_init();
    hal_i2c_init(BOARD_BUS, 400000);
    hal_sleep_ms(20); /* the display comes out of its reset */
    lis2dw12_start(BOARD_BUS, BOARD_MOTION_ADDRESS);
    button_init(&more, BOARD_MORE, HAL_IN_PULLUP);
    button_init(&less, BOARD_LESS, HAL_IN_PULLUP);
    int16_t wanted = USUAL, kept;
    if (!hal_store_read(&kept, sizeof kept) && kept >= COLDEST && kept <= HOTTEST)
        wanted = kept;
    kept = wanted;
    fresh();
    heat_init();
    moved();
    hal_watchdog_start(WATCHDOG_MS);

    uint32_t touched = hal_millis(), changed = touched, turn = touched, tried = touched;
    for (;;) {
        hal_watchdog_feed();
        uint32_t still = hal_millis() - touched;
        mode m = still > OFF_MS ? OFF : still > WAITS_MS ? WAITS : WORKS;
        heat_view v = heat_turn(m == OFF ? 0 : m == WAITS && wanted > WAITING ? WAITING : wanted);
        /* A spark or a loose wire may take the bus away; each try costs up to 55 ms. */
        if (lost && hal_millis() - tried > AGAIN_MS) {
            tried = hal_millis();
            fresh();
        }
        picture(&v, m, wanted);
        bool any = moved();
        while (hal_millis() - turn < HEAT_TURN_MS) {
            int by = (int)button_pressed(&more) - (int)button_pressed(&less);
            any = any || by;
            /* The press that wakes it changes nothing else. */
            if (by && m == WORKS) {
                int next = wanted + by * STEP;
                wanted = (int16_t)(next < COLDEST ? COLDEST : next > HOTTEST ? HOTTEST : next);
                changed = hal_millis();
            }
            hal_sleep_ms(2);
        }
        turn += HEAT_TURN_MS;
        static uint8_t again;
        bool up = button_held(&more) > HELD_MS, down = button_held(&less) > HELD_MS;
        if (m == WORKS && (up || down) && ++again == 2) {
            int next = wanted + (up ? STEP : 0) - (down ? STEP : 0);
            wanted = (int16_t)(next < COLDEST ? COLDEST : next > HOTTEST ? HOTTEST : next);
            changed = hal_millis();
        }
        again %= 2;
        if (any)
            touched = hal_millis();
        if (wanted != kept && hal_millis() - changed > KEEPS_MS) {
            /* The core stands still for that long, and nothing would end a pulse. */
            heat_turn(0);
            hal_store_write(&wanted, sizeof wanted);
            kept = wanted;
        }
    }
}
