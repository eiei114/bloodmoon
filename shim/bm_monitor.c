// Host monitor for the launcher UI: asks each known host "are you there" over the stream port and
// collects the answers, without blocking. Also the process hand-over used when a stream starts.
// Shared by every UI implementation, like the capture and decode glue.
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#include "bm_shim.h"

#define BM_SLOTS 32
static int g_fd = -1;
static uint8_t g_key[32];
static uint32_t g_session;
static uint64_t g_counter;
static uint64_t g_nonce[BM_SLOTS];
static struct sockaddr_in g_addr[BM_SLOTS];
static char g_addr_text[BM_SLOTS][128];
static int g_addr_ok[BM_SLOTS];

static int hexval(int c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

int bm_mon_open(const uint8_t *key_path_bytes, size_t key_path_len) {
    char path[512], given[512];
    snprintf(given, sizeof given, "%.*s", (int)key_path_len, (const char *)key_path_bytes);
    const char *key_path = given;
    if (!key_path[0]) {
        const char *home = getenv("HOME");
        snprintf(path, sizeof path, "%s/.config/bloodmoon/key", home ? home : "");
        key_path = path;
    }
    FILE *f = fopen(key_path, "r");
    if (!f) return -1;
    char hex[80] = {0};
    size_t n = fread(hex, 1, 64, f);
    fclose(f);
    if (n != 64) return -2;
    for (int i = 0; i < 32; i++) {
        int a = hexval(hex[i * 2]), b = hexval(hex[i * 2 + 1]);
        if (a < 0 || b < 0) return -2;
        g_key[i] = (uint8_t)(a * 16 + b);
    }
    if (g_fd >= 0) close(g_fd);
    g_fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (g_fd < 0) return -3;
    fcntl(g_fd, F_SETFL, fcntl(g_fd, F_GETFL, 0) | O_NONBLOCK);
    fcntl(g_fd, F_SETFD, FD_CLOEXEC);
    uint8_t r[4];
    if (bm_random(r, 4) != 0) return -4;
    memcpy(&g_session, r, 4);
    g_counter = 0;
    return 0;
}

// Resolves "host" or "host:port" (default port 47810). Numeric addresses never block.
static int resolve(const char *text, struct sockaddr_in *out) {
    char host[128];
    snprintf(host, sizeof host, "%s", text);
    int port = 47810;
    char *colon = strrchr(host, ':');
    if (colon) { *colon = 0; port = atoi(colon + 1); }
    if (port <= 0 || port > 65535 || !host[0]) return -1;
    memset(out, 0, sizeof *out);
    out->sin_family = AF_INET;
    out->sin_port = htons((uint16_t)port);
    if (inet_pton(AF_INET, host, &out->sin_addr) == 1) return 0;
    struct addrinfo hints = {0}, *res = NULL;
    hints.ai_family = AF_INET; hints.ai_socktype = SOCK_DGRAM;
    if (getaddrinfo(host, NULL, &hints, &res) != 0 || !res) return -1;
    out->sin_addr = ((struct sockaddr_in *)res->ai_addr)->sin_addr;
    freeaddrinfo(res);
    return 0;
}

void bm_mon_ping(int slot, const uint8_t *host_bytes, size_t host_len) {
    char host_port[128];
    snprintf(host_port, sizeof host_port, "%.*s", (int)host_len, (const char *)host_bytes);
    if (g_fd < 0 || slot < 0 || slot >= BM_SLOTS) return;
    if (strncmp(g_addr_text[slot], host_port, sizeof g_addr_text[slot]) != 0) {
        snprintf(g_addr_text[slot], sizeof g_addr_text[slot], "%s", host_port);
        g_addr_ok[slot] = resolve(host_port, &g_addr[slot]) == 0;
    }
    if (!g_addr_ok[slot]) return;
    uint8_t r[8];
    bm_random(r, 8);
    memcpy(&g_nonce[slot], r, 8);
    uint8_t plain[24], hdr[16] = {0}, out[16 + 24 + 16];
    uint64_t now = bm_now_us();
    memcpy(plain, "BM_PING_", 8);
    memcpy(plain + 8, &now, 8);
    memcpy(plain + 16, &g_nonce[slot], 8);
    g_counter++;
    hdr[0] = 5; hdr[1] = 1;
    memcpy(hdr + 4, &g_session, 4);
    memcpy(hdr + 8, &g_counter, 8);
    memcpy(out, hdr, 16);
    bm_seal(g_key, hdr, plain, 24, out + 16);
    sendto(g_fd, out, sizeof out, 0, (struct sockaddr *)&g_addr[slot], sizeof g_addr[slot]);
}

int bm_mon_poll(uint8_t *out, size_t cap_bytes) {
    size_t cap_records = cap_bytes / BM_MON_RECORD_SIZE;
    if (g_fd < 0) return 0;
    int n = 0;
    uint8_t in[512], plain[512];
    while ((size_t)n < cap_records) {
        ssize_t got = recv(g_fd, in, sizeof in, 0);
        if (got <= 0) break;
        if (got < 16 + 22 + 16 || in[0] != 6 || in[1] != 0) continue;
        if (bm_open(g_key, in, in + 16, (size_t)got - 16, plain) != 0) continue;
        size_t len = (size_t)got - 32;
        if (memcmp(plain, "BM_PONG_", 8) != 0) continue;
        uint64_t nonce;
        memcpy(&nonce, plain + 8, 8);
        int slot = -1;
        for (int i = 0; i < BM_SLOTS; i++) if (g_nonce[i] == nonce && nonce != 0) { slot = i; break; }
        if (slot < 0) continue;
        uint8_t *rec = out + (size_t)n * BM_MON_RECORD_SIZE;
        memset(rec, 0, BM_MON_RECORD_SIZE);
        rec[0] = (uint8_t)slot;
        rec[1] = plain[20];
        memcpy(rec + 2, plain + 16, 4);
        size_t name_len = plain[21];
        if (name_len > len - 22) name_len = len - 22;
        if (name_len > 64) name_len = 64;
        rec[6] = (uint8_t)name_len;
        memcpy(rec + 8, plain + 22, name_len);
        n++;
    }
    return n;
}

int bm_exec(const uint8_t *path_bytes, size_t path_len, const uint8_t *args, size_t len) {
    char path[1024];
    snprintf(path, sizeof path, "%.*s", (int)path_len, (const char *)path_bytes);
    char *argv[64];
    int argc = 0;
    size_t start = 0;
    for (size_t i = 0; i < len && argc < 63; i++) {
        if (args[i] == 0) { argv[argc++] = (char *)(args + start); start = i + 1; }
    }
    argv[argc] = NULL;
    if (argc == 0) return -1;
    execv(path, argv);
    return -errno;
}

void bm_sleep_ms(int ms) { if (ms > 0) usleep((useconds_t)ms * 1000); }
