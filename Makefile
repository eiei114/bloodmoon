# Builds the platform shim as a static library. Used by every language version.
UNAME := $(shell uname -s)
OUT := build
CFLAGS := -O2 -Wall -Wextra -Wno-unused-parameter -fPIC

ifeq ($(UNAME),Darwin)
SHIM_OBJS := $(OUT)/bm_common.o $(OUT)/monocypher.o $(OUT)/bm_cap.o $(OUT)/bm_input.o
FRAMEWORKS := -framework ApplicationServices -framework Foundation -framework ScreenCaptureKit -framework VideoToolbox -framework CoreMedia -framework CoreVideo -framework CoreFoundation
else
SHIM_OBJS := $(OUT)/bm_common.o $(OUT)/monocypher.o $(OUT)/bm_view.o
VIEW_CFLAGS := $(shell pkg-config --cflags sdl3 libavcodec libavutil)
endif

all: $(OUT)/libbmshim.a $(OUT)/libbmcore.a

$(OUT):
	mkdir -p $(OUT)

$(OUT)/bm_common.o: shim/bm_common.c shim/bm_shim.h | $(OUT)
	$(CC) $(CFLAGS) -c $< -o $@

$(OUT)/monocypher.o: shim/vendor/monocypher/monocypher.c | $(OUT)
	$(CC) -O3 -fPIC -c $< -o $@

$(OUT)/bm_cap.o: shim/mac/bm_cap.m shim/bm_shim.h | $(OUT)
	$(CC) $(CFLAGS) -fobjc-arc -c $< -o $@

$(OUT)/bm_input.o: shim/mac/bm_input.c shim/bm_shim.h | $(OUT)
	$(CC) $(CFLAGS) -Wno-initializer-overrides -c $< -o $@

$(OUT)/bm_view.o: shim/linux/bm_view.c shim/bm_shim.h | $(OUT)
	$(CC) $(CFLAGS) $(VIEW_CFLAGS) -c $< -o $@

$(OUT)/libbmshim.a: $(SHIM_OBJS)
	rm -f $@ && ar rcs $@ $^

# Crypto and clocks only: what the launcher UI needs to ask a host whether it is up.
$(OUT)/bm_monitor.o: shim/bm_monitor.c shim/bm_shim.h | $(OUT)
	$(CC) $(CFLAGS) -c $< -o $@

$(OUT)/libbmcore.a: $(OUT)/bm_common.o $(OUT)/monocypher.o $(OUT)/bm_monitor.o
	rm -f $@ && ar rcs $@ $^

capdump: $(OUT)/libbmshim.a tools/capdump.c
	$(CC) $(CFLAGS) tools/capdump.c $(OUT)/libbmshim.a $(FRAMEWORKS) -o $(OUT)/capdump

# A window-less check that input reaches a sender: build/probe HOST move X Y
probe: $(OUT)/libbmcore.a tools/probe.c
	$(CC) $(CFLAGS) tools/probe.c $(OUT)/libbmcore.a -o $(OUT)/probe

clean:
	rm -rf $(OUT)

.PHONY: all capdump probe clean
