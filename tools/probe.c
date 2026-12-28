// Sends keyboard and mouse events to a sender without opening a window, to check that input arrives.
// usage: probe HOST[:PORT] move X Y | key USAGE | click     (X and Y are 0..65535 across the picture)
// build: make probe
#include <arpa/inet.h>
#include <netdb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#include "../shim/bm_shim.h"

static uint8_t key[32], session[4];
static uint64_t counter;
static int sock;

static void put(uint8_t *p, uint64_t v, int bytes) { for (int i = 0; i < bytes; i++) p[i] = (uint8_t)(v >> (8 * i)); }

// header(16) | ciphertext | tag(16), from a viewer (direction 1)
static void send_sealed(uint8_t type, const uint8_t *plain, size_t n) {
    uint8_t out[512] = {0};
    out[0] = type; out[1] = 1;
    memcpy(out + 4, session, 4);
    put(out + 8, ++counter, 8);
    bm_seal(key, out, plain, n, out + 16);
    send(sock, out, 16 + n + 16, 0);
}

static uint32_t seq;
static void event(uint8_t kind, uint8_t a, uint16_t code, int32_t x, int32_t y) {
    uint8_t p[8 + 12] = {0};
    put(p, ++seq, 4); p[4] = 1;
    p[8] = kind; p[9] = a; put(p + 10, code, 2); put(p + 12, (uint32_t)x, 4); put(p + 16, (uint32_t)y, 4);
    send_sealed(7, p, sizeof p);
}

int main(int argc, char **argv) {
    if (argc < 3) { fprintf(stderr, "usage: probe HOST[:PORT] move X Y | key USAGE | click\n"); return 2; }
    char path[512], hex[80] = {0}, host[256];
    snprintf(path, sizeof path, "%s/.config/bloodmoon/key", getenv("HOME"));
    FILE *f = fopen(path, "r");
    if (!f || !fgets(hex, sizeof hex, f) || strlen(hex) < 64) { fprintf(stderr, "%s: missing, or not 64 hex characters\n", path); return 2; }
    fclose(f);
    for (int i = 0; i < 32; i++) { unsigned v; sscanf(hex + 2 * i, "%2x", &v); key[i] = (uint8_t)v; }
    snprintf(host, sizeof host, "%s", argv[1]);
    char *port = strrchr(host, ':');
    if (port) *port++ = 0;
    struct addrinfo hints = {.ai_family = AF_INET, .ai_socktype = SOCK_DGRAM}, *to;
    if (getaddrinfo(host, port ? port : "47810", &hints, &to) != 0) { fprintf(stderr, "%s: no such host\n", host); return 2; }
    sock = socket(AF_INET, SOCK_DGRAM, 0);
    connect(sock, to->ai_addr, to->ai_addrlen);
    bm_random(session, 4);
    // Input is taken only from the session that said hello.
    uint8_t hello[16];
    memcpy(hello, "BM_HELLO", 8);
    put(hello + 8, bm_now_us(), 8);
    send_sealed(2, hello, sizeof hello);
    usleep(150000);
    int32_t x = 32768, y = 32768;
    for (int i = 2; i < argc; i++) {
        if (!strcmp(argv[i], "move") && i + 2 < argc) { x = atoi(argv[i + 1]); y = atoi(argv[i + 2]); event(2, 0, 0, x, y); i += 2; }
        else if (!strcmp(argv[i], "key") && i + 1 < argc) { uint16_t u = (uint16_t)atoi(argv[++i]); event(1, 1, u, 0, 0); usleep(30000); event(1, 0, u, 0, 0); }
        else if (!strcmp(argv[i], "click")) { event(3, 1, 1, x, y); usleep(30000); event(3, 1, 0, x, y); }
        usleep(30000);
    }
    usleep(100000);
    send_sealed(4, (const uint8_t *)"", 0); // bye
    return 0;
}
