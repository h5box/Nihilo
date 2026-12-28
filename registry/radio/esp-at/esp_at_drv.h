/* Driver for a module with Espressif's ESP-AT firmware on any hal.h: joins a wireless network and has one TCP
 * connection, which it opens or waits for, or one to a broker of MQTT.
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

/* The topic ends with a 0, the text does too, for convenience, and has `n` bytes without it. */
typedef void (*esp_at_message)(const char *topic, const char *text, size_t n);

typedef struct {
    hal_uart port;
    bool joined; /* it is in the network and has an address */
    bool open;   /* and connected */
    bool waits;  /* something may have come */
    bool serves; /* others open the connection, see esp_at_serve(); false again once the module has started anew */
    char link;   /* the digit that the module has given that one */
    bool online; /* and a broker of MQTT has let it in */
    char line[24];
    uint8_t length;
    /* A message of MQTT on its way in, see esp_at_mqtt_hear() */
    esp_at_message heard;
    char *inbox;
    uint16_t room, at, rest; /* of the inbox; filled; bytes that are still to come */
    uint8_t part;
    uint16_t lost; /* messages that did not fit */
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

/* The other way round: from now on somebody in the network may open the connection, at this port. `open` says when that
 * has happened: call esp_at_poll() to find out. One at a time; after esp_at_close() and after a loss the next may come.
 * It is in the clear, and whoever is in the network can come. No esp_at_open() and no MQTT besides until
 * esp_at_start().
 *
 * A computer that goes without a farewell keeps its place: close the connection when it has been silent for longer than
 * it should be. */
int esp_at_serve(esp_at *m, uint16_t port);

/* ------------------------------------------------------------------- MQTT
 * The module speaks MQTT 3.1.1 itself, without encryption: whoever listens in the network can read all of it, the
 * password included. It has one broker, comes back to it by itself, subscribes again then, and `online` says how things
 * are. No esp_at_open() besides. Strings with quotation marks, commas and backslashes are fine; the module takes no
 * command of more than 255 bytes, so topic, will and names together have to stay below. */

typedef struct {
    const char *host;            /* "192.168.3.102" or a name */
    uint16_t port;               /* 1883 as a rule */
    const char *id;              /* every device needs its own */
    const char *user, *password; /* "" without */
    /* What the broker tells everybody when this device vanishes without a farewell; NULL: nothing */
    const char *will_topic, *will;
    uint16_t alive_s; /* it notices that within one and a half times this; 0: 120 s */
} esp_at_broker;

/* ESP_AT_EREFUSED: not joined, nobody there, wrong password, or a name that is too long. */
int esp_at_mqtt_connect(esp_at *m, const esp_at_broker *to);

/* 0: the broker has it. After ESP_AT_EREFUSED it may have it or not. Up to 1024 bytes; `stays`: whoever
 * subscribes later gets it, too. */
int esp_at_mqtt_publish(esp_at *m, const char *topic, const void *text, size_t n, bool stays);

/* Messages arrive in the middle of every other call, in `inbox`, which has to hold topic and text with a 0 behind each.
 * `heard` must not use the module; it may look and remember. The module does not wait for the controller here: what
 * comes while nobody calls esp_at_poll() has to fit the receive buffer of the serial port. */
void esp_at_mqtt_hear(esp_at *m, esp_at_message heard, char *inbox, uint16_t room);
int esp_at_mqtt_subscribe(esp_at *m, const char *topic);

int esp_at_mqtt_close(esp_at *m);

/* Reads what the module has said by itself, and waits for nothing. To be called now and then, for the receive
 * buffer of the serial port is small. */
void esp_at_poll(esp_at *m);

#endif
