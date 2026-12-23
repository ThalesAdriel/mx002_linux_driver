/* LD_PRELOAD stand-in for libusb, /dev/uinput and the monotonic clock. It feeds
 * recorded reports to the real binary and logs whatever the kernel would get.
 *
 * SHIM_IN      input records, see struct record
 * SHIM_TRACE   where to log USB calls, ioctls and input events
 * SHIM_PROFILE replay the input this many times and print timings instead */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <libusb-1.0/libusb.h>
#include <linux/input.h>
#include <linux/uinput.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

struct record {
    uint32_t dt_us;
    int32_t result; /* bytes read, or a libusb error */
    int32_t fail_writes;
    unsigned char data[64];
};

static FILE *trace;
static struct record *records;
static size_t count, position, writes, writes_before;
static long loops, loop;
static int devices[2] = {-1, -1}, opened, fail_writes;
static uint64_t now_us = 1000000, started;
static uint32_t *samples;

#define LOG(...) do { if (trace) fprintf(trace, __VA_ARGS__); } while (0)
#define REAL(name) ((__typeof__(&name))dlsym(RTLD_NEXT, #name))

static uint64_t real_ns(void) {
    static int (*clock)(clockid_t, struct timespec *);
    struct timespec t;
    if (!clock) clock = REAL(clock_gettime);
    clock(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000ull + t.tv_nsec;
}

__attribute__((constructor)) static void setup(void) {
    const char *in = getenv("SHIM_IN"), *out = getenv("SHIM_TRACE");
    const char *profile = getenv("SHIM_PROFILE");
    if (!in) return;
    FILE *f = fopen(in, "rb");
    fseek(f, 0, SEEK_END);
    count = ftell(f) / sizeof *records;
    rewind(f);
    records = malloc(count * sizeof *records + 1);
    if (fread(records, sizeof *records, count, f) != count) abort();
    fclose(f);
    if (out) trace = fopen(out, "w");
    if (profile) {
        loops = atol(profile);
        samples = malloc(loops * count * sizeof *samples);
    }
}

int clock_gettime(clockid_t id, struct timespec *t) {
    if (!records || id != CLOCK_MONOTONIC) return REAL(clock_gettime)(id, t);
    t->tv_sec = now_us / 1000000;
    t->tv_nsec = now_us % 1000000 * 1000;
    return 0;
}

int open64(const char *path, int flags, ...) {
    va_list args;
    va_start(args, flags);
    int mode = va_arg(args, int);
    va_end(args);
    if (records && !strcmp(path, "/dev/uinput")) {
        if (opened == 2) abort();
        return devices[opened++] = REAL(open64)("/dev/null", O_RDWR | O_CLOEXEC);
    }
    return REAL(open64)(path, flags, mode);
}

/* Match duplicated descriptors too: the driver may keep only a copy. */
static int device_of(int fd) {
    for (int i = 0; i < 2; i++)
        if (devices[i] == fd) return i;
    return -1;
}

int fcntl64(int fd, int cmd, ...) {
    va_list args;
    va_start(args, cmd);
    long arg = va_arg(args, long);
    va_end(args);
    int result = REAL(fcntl64)(fd, cmd, arg), device = device_of(fd);
    if (device >= 0 && result >= 0 && (cmd == F_DUPFD || cmd == F_DUPFD_CLOEXEC))
        devices[device] = result;
    return result;
}

int fcntl(int fd, int cmd, ...) {
    va_list args;
    va_start(args, cmd);
    long arg = va_arg(args, long);
    va_end(args);
    return fcntl64(fd, cmd, arg);
}

int ioctl(int fd, unsigned long request, ...) {
    va_list args;
    va_start(args, request);
    unsigned char *arg = va_arg(args, unsigned char *);
    va_end(args);
    int device = device_of(fd);
    if (device < 0) return REAL(ioctl)(fd, request, arg);
    /* struct uinput_abs_setup has two bytes of uninitialized padding. */
    if (request == UI_ABS_SETUP) memset(arg + 2, 0, 2);
    LOG("ioctl %d %lx", device, request);
    if (_IOC_SIZE(request) == sizeof(int)) LOG(" %d", (int)(long)arg);
    else for (size_t i = 0; i < _IOC_SIZE(request); i++) LOG(" %02x", arg[i]);
    LOG("\n");
    return 0;
}

ssize_t write(int fd, const void *data, size_t size) {
    static ssize_t (*real)(int, const void *, size_t);
    if (!real) real = REAL(write);
    int device = device_of(fd);
    if (device < 0) return real(fd, data, size);
    if (fail_writes) {
        errno = EIO;
        return -1;
    }
    writes++;
    const struct input_event *event = data;
    for (size_t i = 0; trace && i < size / sizeof *event; i++)
        LOG("event %d %d %d %d\n", device, event[i].type, event[i].code, event[i].value);
    return real(fd, data, size);
}

static int by_value(const void *a, const void *b) {
    uint32_t x = *(const uint32_t *)a, y = *(const uint32_t *)b;
    return (x > y) - (x < y);
}

static void finish(void) {
    if (samples) {
        size_t n = loops * count;
        uint64_t total = 0;
        for (size_t i = 0; i < n; i++) total += samples[i];
        qsort(samples, n, sizeof *samples, by_value);
        fprintf(stderr, "profile reports=%zu mean=%.1f p50=%u p99=%u writes=%.4f\n", n,
                (double)total / n, samples[n / 2], samples[n * 99 / 100], (double)writes / n);
        fflush(stderr);
    }
    if (trace) fflush(trace);
    raise(SIGTERM);
}

int libusb_interrupt_transfer(libusb_device_handle *h, unsigned char endpoint,
                              unsigned char *data, int length, int *read, unsigned timeout) {
    if (started) samples[loop * count + position - 1] = real_ns() - started;
    if (position == count && ++loop < loops) position = 0;
    if (position == count) {
        started = 0;
        finish();
        return LIBUSB_ERROR_TIMEOUT;
    }
    const struct record *r = &records[position++];
    now_us += r->dt_us;
    fail_writes = r->fail_writes;
    LOG("read %zu ep=%02x len=%d timeout=%u\n", position, endpoint, length, timeout);
    *read = r->result > 0 ? r->result : 0;
    memcpy(data, r->data, *read);
    if (samples) started = real_ns();
    return r->result < 0 ? r->result : 0;
}

/* One HID interface with a small endpoint, then the one that has the reports. */
static const struct libusb_endpoint_descriptor endpoints[2] = {
    {.bLength = 7, .bDescriptorType = 5, .bEndpointAddress = 0x81, .bmAttributes = 3, .wMaxPacketSize = 8},
    {.bLength = 7, .bDescriptorType = 5, .bEndpointAddress = 0x82, .bmAttributes = 3, .wMaxPacketSize = 64},
};
static const struct libusb_interface_descriptor settings[2] = {
    {.bInterfaceNumber = 0, .bNumEndpoints = 1, .bInterfaceClass = 3, .endpoint = &endpoints[0]},
    {.bInterfaceNumber = 1, .bNumEndpoints = 1, .bInterfaceClass = 3, .endpoint = &endpoints[1]},
};
static const struct libusb_interface interfaces[2] = {
    {.altsetting = &settings[0], .num_altsetting = 1},
    {.altsetting = &settings[1], .num_altsetting = 1},
};
static struct libusb_config_descriptor config = {.bNumInterfaces = 2, .interface = interfaces};
static int token;
#define TOKEN ((void *)&token)

int libusb_init(libusb_context **c) { *c = TOKEN; return 0; }
void libusb_exit(libusb_context *c) {}
ssize_t libusb_get_device_list(libusb_context *c, libusb_device ***list) {
    static libusb_device *found[2];
    found[0] = getenv("SHIM_NO_DEVICE") ? NULL : TOKEN;
    *list = found;
    return found[0] != NULL;
}
void libusb_free_device_list(libusb_device **list, int unref) {}
libusb_device *libusb_ref_device(libusb_device *d) { return d; }
void libusb_unref_device(libusb_device *d) {}
int libusb_get_device_descriptor(libusb_device *d, struct libusb_device_descriptor *out) {
    *out = (struct libusb_device_descriptor){
        .idVendor = 0x08f2, .idProduct = 0x6811, .bNumConfigurations = 1};
    return 0;
}
int libusb_get_config_descriptor(libusb_device *d, uint8_t i, struct libusb_config_descriptor **out) {
    *out = &config;
    return 0;
}
void libusb_free_config_descriptor(struct libusb_config_descriptor *c) {}
int libusb_open(libusb_device *d, libusb_device_handle **h) {
    *h = TOKEN;
    return getenv("SHIM_NO_ACCESS") ? LIBUSB_ERROR_ACCESS : 0;
}
void libusb_close(libusb_device_handle *h) { LOG("close\n"); }
int libusb_set_auto_detach_kernel_driver(libusb_device_handle *h, int on) { LOG("detach %d\n", on); return 0; }
int libusb_claim_interface(libusb_device_handle *h, int i) { LOG("claim %d\n", i); return 0; }
int libusb_release_interface(libusb_device_handle *h, int i) { LOG("release %d\n", i); return 0; }
int libusb_reset_device(libusb_device_handle *h) { LOG("reset\n"); return 0; }
int libusb_control_transfer(libusb_device_handle *h, uint8_t type, uint8_t request, uint16_t value,
                            uint16_t index, unsigned char *data, uint16_t length, unsigned timeout) {
    LOG("control %02x %02x %04x %d %u:", type, request, value, index, timeout);
    for (int i = 0; i < length; i++) LOG(" %02x", data[i]);
    LOG("\n");
    return length;
}
