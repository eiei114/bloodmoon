# Builds the platform shim as a static library. Used by every language version.
UNAME := $(shell uname -s)
OUT := build
CFLAGS := -O2 -Wall -Wextra -Wno-unused-parameter -fPIC

ifeq ($(UNAME),Darwin)
SHIM_OBJS := $(OUT)/sk_common.o $(OUT)/monocypher.o $(OUT)/sk_cap.o $(OUT)/sk_input.o
FRAMEWORKS := -framework ApplicationServices -framework Foundation -framework ScreenCaptureKit -framework VideoToolbox -framework CoreMedia -framework CoreVideo -framework CoreFoundation
else
SHIM_OBJS := $(OUT)/sk_common.o $(OUT)/monocypher.o $(OUT)/sk_view.o
VIEW_CFLAGS := $(shell pkg-config --cflags sdl3 libavcodec libavutil)
endif

all: $(OUT)/libskshim.a $(OUT)/libskcore.a

$(OUT):
	mkdir -p $(OUT)

$(OUT)/sk_common.o: shim/sk_common.c shim/sk_shim.h | $(OUT)
	$(CC) $(CFLAGS) -c $< -o $@

$(OUT)/monocypher.o: shim/vendor/monocypher/monocypher.c | $(OUT)
	$(CC) -O3 -fPIC -c $< -o $@

$(OUT)/sk_cap.o: shim/mac/sk_cap.m shim/sk_shim.h | $(OUT)
	$(CC) $(CFLAGS) -fobjc-arc -c $< -o $@

$(OUT)/sk_input.o: shim/mac/sk_input.c shim/sk_shim.h | $(OUT)
	$(CC) $(CFLAGS) -Wno-initializer-overrides -c $< -o $@

$(OUT)/sk_view.o: shim/linux/sk_view.c shim/sk_shim.h | $(OUT)
	$(CC) $(CFLAGS) $(VIEW_CFLAGS) -c $< -o $@

$(OUT)/libskshim.a: $(SHIM_OBJS)
	rm -f $@ && ar rcs $@ $^

# Crypto and clocks only: what the launcher UI needs to ask a host whether it is up.
$(OUT)/sk_monitor.o: shim/sk_monitor.c shim/sk_shim.h | $(OUT)
	$(CC) $(CFLAGS) -c $< -o $@

$(OUT)/libskcore.a: $(OUT)/sk_common.o $(OUT)/monocypher.o $(OUT)/sk_monitor.o
	rm -f $@ && ar rcs $@ $^

capdump: $(OUT)/libskshim.a tools/capdump.c
	$(CC) $(CFLAGS) tools/capdump.c $(OUT)/libskshim.a $(FRAMEWORKS) -o $(OUT)/capdump

clean:
	rm -rf $(OUT)

.PHONY: all capdump clean
