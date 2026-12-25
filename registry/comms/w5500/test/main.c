/* What the caller says goes to the server, and back. */
#include "board.h"
#include "w5500_drv.h"

enum { CALLER = 0, SERVER = 1 };
static const uint8_t server[4] = {192, 168, 3, 102};

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

/* As much as there is, and as the other one takes. */
static void pass(w5500_chip *net, int from, int to) {
    static struct {
        uint8_t bytes[64];
        int n;
    } held[2];
    if (held[from].n <= 0)
        held[from].n = w5500_receive(net, from, held[from].bytes, sizeof held[from].bytes);
    if (held[from].n > 0 && w5500_send(net, to, held[from].bytes, (size_t)held[from].n) > 0)
        held[from].n = 0;
}

int main(void) {
    w5500_chip net = {
        .wires = {.cs = BOARD_NSS, .sck = BOARD_SCK, .mosi = BOARD_MOSI, .miso = BOARD_MISO},
        .reset = BOARD_RESET,
        .mac = {2, 0, 0, 0x4e, 0x49, 1},
        .ip = {192, 168, 3, 50},
        .mask = {255, 255, 255, 0},
        .gateway = {192, 168, 3, 1},
    };
    hal_uart_init(BOARD_SERIAL, 115200);
    while (w5500_start(&net) != HAL_OK) {
        say("ERR no chip\n");
        hal_sleep_ms(100);
    }
    say("ready\n");
    bool link = false;
    w5500_at was[2] = {W5500_CLOSED, W5500_CLOSED};
    for (;;) {
        if (w5500_link(&net) != link) {
            link = !link;
            say(link ? "link\n" : "no link\n");
        }
        for (int i = 0; i < 2; i++) {
            w5500_at is = w5500_state(&net, i);
            if (is == W5500_OPEN && was[i] != W5500_OPEN)
                say(i == CALLER ? "in\n" : "out\n");
            if (is == W5500_ENDED) {
                say("gone\n");
                w5500_close(&net, i);
            }
            if (is == W5500_CLOSED && link) {
                int e = i == CALLER ? w5500_listen(&net, i, 80) : w5500_connect(&net, i, server, 8080);
                if (e != HAL_OK)
                    say("ERR socket\n");
            }
            was[i] = is;
        }
        if (was[SERVER] == W5500_OPEN)
            pass(&net, CALLER, SERVER);
        if (was[CALLER] == W5500_OPEN)
            pass(&net, SERVER, CALLER);
        hal_sleep_ms(1);
    }
}
