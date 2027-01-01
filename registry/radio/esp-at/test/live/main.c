/* Says two voltages and the time through a wireless network. Name and password are those of the simulated one; for a
 * real one leave them out of whatever is published. */
#include "board.h"
#include "esp_at_drv.h"
#include "hal.h"
#include "live.h"

#define NAME "espressif"
#define PASSWORD "1234567890"

enum {
    PORT = 3333,
    EVERY_MS = 50,
    /* `nihilo dev` says something every second. Whoever says nothing for so long has gone without a farewell, and
     * keeps the place of the next one. */
    SILENT_MS = 3000,
};

static const live_channel SAYS[] = {{"volts VSENSE", "V", 1000}, {"volts V3V3", "V", 1000}, {"callers", "", 1}};
static uint8_t room[512];
static live on_air;
static esp_at radio;

/* It waits until the module has it: whatever must not wait, such as the control of a motor, belongs into an interrupt.
 */
static void put(void *to, const uint8_t *bytes, size_t n) {
    (void)to;
    esp_at_send(&radio, bytes, n);
}

/* Again and again, until it is there and waits to be called. */
static void starts(void) {
    while (esp_at_start(&radio, BOARD_RADIO) || esp_at_join(&radio, NAME, PASSWORD) || esp_at_serve(&radio, PORT))
        hal_sleep_ms(1000);
}

int main(void) {
    hal_uart_init(BOARD_RADIO, 115200);
    /* Everybody in the network can come. */
    if (!live_begin(&on_air, &(live_setup){.says = SAYS,
                                           .channels = 3,
                                           .look_only = true,
                                           .room = room,
                                           .bytes = sizeof room,
                                           .at_once = 128,
                                           .put = put}))
        return 1;
    bool open = false;
    int32_t callers = 0;
    uint32_t next = 0, heard = 0;
    for (;;) {
        if (!radio.serves)
            starts();
        esp_at_poll(&radio);
        uint32_t now = hal_millis();
        if (radio.open && !open) {
            callers++;
            next = heard = now;
        }
        open = radio.open;
        if (!open) {
            hal_idle();
            continue;
        }
        uint8_t in[64];
        int n = esp_at_receive(&radio, in, sizeof in);
        for (int i = 0; i < n; i++)
            live_byte(&on_air, in[i]);
        if (n > 0)
            heard = now;
        if (now - heard > SILENT_MS) {
            esp_at_close(&radio);
            continue;
        }
        if ((int32_t)(now - next) >= 0) {
            next += EVERY_MS;
            uint32_t supply = hal_supply_mv(), sense = (uint32_t)hal_adc_read(BOARD_SENSE) * supply >> 16;
            live_row(&on_air, (int32_t[]){(int32_t)sense, (int32_t)supply, callers});
        }
        live_beat(&on_air);
        hal_idle();
    }
}
