/* Driver for a module with Espressif's ESP-AT firmware on any hal.h: joins a wireless network and has one TCP
 * connection.
 *
 * Every call but esp_at_poll() waits for the module. The module keeps what has come until esp_at_receive()
 * fetches it, up to 5760 bytes, and holds the other side off then, so a controller with little memory
 * loses nothing. Whatever of that takes longer than expected returns a negative code; the network may be
 * gone at any time, and joined and open say what the module has reported last. */
#ifndef ESP_AT_DRV_H
#define ESP_AT_DRV_H

#include "hal.h"

#include <stdbool.h>

enum {
    ESP_AT_ESILENT = -20,  /* the module does not answer: no power, no firmware, wrong pins */
    ESP_AT_ENETWORK = -21, /* there is no network of this name */
    ESP_AT_EWORD = -22,    /* the network does not take this password */
    ESP_AT_EREFUSED = -23, /* the module answered ERROR: not joined, nobody listens there, no such name */
    ESP_AT_ECLOSED = -24,  /* the connection has ended */
};

typedef struct {
    hal_uart port;
    bool joined; /* it is in the network and has an address */
    bool open;   /* and connected */
    bool waits;  /* something may have come */
    char line[24];
    uint8_t length;
} esp_at;

/* `port` has been set to 115200 baud with hal_uart_init(). Starts the module anew, whatever it was doing, and forgets
 * all connections. It writes nothing to its flash: the name of the network and the password stay with the controller.
 * Takes 1 s, up to 5 s without a module. */
int esp_at_start(esp_at *m, hal_uart port);

/* Up to 32 and 64 bytes, "" for a network without a password. Takes seconds. Afterwards the module goes back into
 * the network by itself when it has lost it; the connection then has to be opened again. */
int esp_at_join(esp_at *m, const char *name, const char *password);

/* `host` is an address like "192.168.3.102" or a name. */
int esp_at_open(esp_at *m, const char *host, uint16_t port);

/* 0: the module has all of it, which does not say that the other side has. */
int esp_at_send(esp_at *m, const void *data, size_t n);

/* The number of bytes that it has put into `data`, 0 if none have come; ESP_AT_ECLOSED after the last ones. */
int esp_at_receive(esp_at *m, void *data, size_t room);

int esp_at_close(esp_at *m);

/* Reads what the module has said by itself, and waits for nothing. To be called now and then, for the receive
 * buffer of the serial port is small. */
void esp_at_poll(esp_at *m);

#endif
