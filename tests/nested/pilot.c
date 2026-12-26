// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// Both ends of the test: sends synthetic input to the nested KWin and is the window that input should arrive at.
// Reads one command per line from stdin, answers "ok" when KWin has processed it, and prints what the window receives.
// Started as "pilot greeter FILE" it stands in for the lock screen program and unlocks (exit 0) once FILE exists.
#define _GNU_SOURCE
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>
#include <wayland-cursor.h>
#include "cursor-shape.h"
#include "fake-input.h"
#include "pointer-constraints.h"
#include "xdg-activation.h"
#include "xdg-shell.h"

static struct wl_display *display;
static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct wl_seat *seat;
static struct wl_pointer *pointer;
static struct xdg_wm_base *shell;
static struct org_kde_kwin_fake_input *fake;
static struct wp_cursor_shape_manager_v1 *shapes;
static struct zwp_pointer_constraints_v1 *constraints;
static struct xdg_activation_v1 *activation;
static struct zwp_locked_pointer_v1 *lock;
static struct zwp_confined_pointer_v1 *confinement;
static struct wl_surface *surface, *cursor_surface;
static struct xdg_toplevel *toplevel;
static uint32_t color = 0xffcfe8d5, enter_serial;
static char launch_token[128];
static int width = 300, height = 200, wanted_width, wanted_height, inside;
static double x, y;
static char cursor[64] = "shape default";

static struct wl_buffer *plain_buffer(int w, int h, uint32_t argb)
{
    const size_t size = (size_t)w * h * 4;
    const int fd = memfd_create("pilot", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, size) < 0) exit(3);
    uint32_t *pixels = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (pixels == MAP_FAILED) exit(3);
    for (size_t i = 0; i < size / 4; ++i) pixels[i] = argb;
    munmap(pixels, size);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, size);
    struct wl_buffer *buffer = wl_shm_pool_create_buffer(pool, 0, w, h, w * 4, WL_SHM_FORMAT_ARGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    return buffer;
}

static void apply_cursor(void);
static struct wl_callback *cursor_frame;
static int cursor_outdated;
static void on_cursor_frame(void *d, struct wl_callback *callback, uint32_t time)
{
    wl_callback_destroy(callback);
    cursor_frame = NULL;
    if (cursor_outdated) apply_cursor();
}
static const struct wl_callback_listener cursor_frame_listener = {on_cursor_frame};

// Like Xwayland, sends no new picture before KWin has reported that it painted the last one.
static void set_cursor_buffer(struct wl_buffer *buffer, int hot_x, int hot_y)
{
    cursor_outdated = cursor_frame != NULL;
    if (cursor_outdated) return;
    if (!cursor_surface) cursor_surface = wl_compositor_create_surface(compositor);
    cursor_frame = wl_surface_frame(cursor_surface);
    wl_callback_add_listener(cursor_frame, &cursor_frame_listener, NULL);
    wl_pointer_set_cursor(pointer, enter_serial, cursor_surface, hot_x, hot_y);
    wl_surface_attach(cursor_surface, buffer, 0, 0);
    wl_surface_damage(cursor_surface, 0, 0, 1000, 1000);
    wl_surface_commit(cursor_surface);
}

// "shape NAME" asks by name, "theme NAME" and "large NAME" send a picture like older toolkits, "none" and "clear" are the
// two ways to hide the pointer.
static void apply_cursor(void)
{
    static const struct { const char *name; uint32_t shape; } names[] = {
        {"default", WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_DEFAULT}, {"text", WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_TEXT},
        {"wait", WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_WAIT}, {"progress", WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_PROGRESS},
        {"ew-resize", WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_EW_RESIZE}, {"pointer", WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_POINTER},
    };
    if (!inside) return;
    const char *name = strchr(cursor, ' ') ? strchr(cursor, ' ') + 1 : "";
    if ((!strncmp(cursor, "shape", 5) || !strcmp(cursor, "none")) && cursor_frame) {
        wl_callback_destroy(cursor_frame);   // the picture is no longer on the screen
        cursor_frame = NULL;
    }
    if (!strncmp(cursor, "shape", 5)) {
        struct wp_cursor_shape_device_v1 *device = wp_cursor_shape_manager_v1_get_pointer(shapes, pointer);
        for (size_t i = 0; i < sizeof names / sizeof *names; ++i)
            if (!strcmp(names[i].name, name)) wp_cursor_shape_device_v1_set_shape(device, enter_serial, names[i].shape);
        wp_cursor_shape_device_v1_destroy(device);
    } else if (!strncmp(cursor, "theme", 5) || !strncmp(cursor, "large", 5)) {
        static struct wl_cursor_theme *themes[2];
        const int large = *cursor == 'l';
        if (!themes[large]) themes[large] = wl_cursor_theme_load("breeze_cursors", large ? 48 : 24, shm);
        struct wl_cursor *found = themes[large] ? wl_cursor_theme_get_cursor(themes[large], name) : NULL;
        if (!found) { printf("missing %s\n", name); return; }
        struct wl_cursor_image *image = found->images[found->image_count / 2];
        set_cursor_buffer(wl_cursor_image_get_buffer(image), image->hotspot_x, image->hotspot_y);
    } else if (!strcmp(cursor, "clear")) {
        set_cursor_buffer(plain_buffer(16, 16, 0), 0, 0);
    } else {
        wl_pointer_set_cursor(pointer, enter_serial, NULL, 0, 0);
    }
}

// Sends cursors without ever waiting for KWin, as a broken program might.
static void flood(int count, int size)
{
    struct wl_surface *victim = wl_compositor_create_surface(compositor);
    struct wl_buffer *buffers[] = {plain_buffer(size, size, 0xff204060), plain_buffer(size, size, 0xff604020)};
    wl_pointer_set_cursor(pointer, enter_serial, victim, 0, 0);
    for (int i = 0; i < count; ++i) {
        wl_surface_attach(victim, buffers[i % 2], 0, 0);
        wl_surface_damage(victim, 0, 0, size, size);
        wl_surface_commit(victim);
    }
    wl_display_roundtrip(display);
    wl_surface_destroy(victim);
    for (int i = 0; i < 2; ++i) wl_buffer_destroy(buffers[i]);
}

static void on_enter(void *d, struct wl_pointer *p, uint32_t serial, struct wl_surface *s, wl_fixed_t sx, wl_fixed_t sy)
{
    enter_serial = serial; inside = 1; x = wl_fixed_to_double(sx); y = wl_fixed_to_double(sy);
    printf("enter %g %g\n", x, y);
    apply_cursor();
}
static void on_leave(void *d, struct wl_pointer *p, uint32_t serial, struct wl_surface *s)
{
    inside = 0;
    if (cursor_frame) wl_callback_destroy(cursor_frame);
    cursor_frame = NULL;
    puts("leave");
}
static void on_motion(void *d, struct wl_pointer *p, uint32_t t, wl_fixed_t sx, wl_fixed_t sy)
{
    x = wl_fixed_to_double(sx); y = wl_fixed_to_double(sy);
    printf("motion %g %g\n", x, y);
}
static void on_button(void *d, struct wl_pointer *p, uint32_t serial, uint32_t t, uint32_t button, uint32_t state)
{
    printf("button %u %u %g %g\n", button, state, x, y);
}
static void on_axis(void *d, struct wl_pointer *p, uint32_t t, uint32_t axis, wl_fixed_t value)
{
    printf("axis %u %g\n", axis, wl_fixed_to_double(value));
}
static const struct wl_pointer_listener pointer_listener = {
    .enter = on_enter, .leave = on_leave, .motion = on_motion, .button = on_button, .axis = on_axis};

static void on_capabilities(void *d, struct wl_seat *s, uint32_t capabilities)
{
    if ((capabilities & WL_SEAT_CAPABILITY_POINTER) && !pointer) {
        pointer = wl_seat_get_pointer(s);
        wl_pointer_add_listener(pointer, &pointer_listener, NULL);
    }
}
static const struct wl_seat_listener seat_listener = {.capabilities = on_capabilities};

static void on_ping(void *d, struct xdg_wm_base *b, uint32_t serial) { xdg_wm_base_pong(b, serial); }
static const struct xdg_wm_base_listener shell_listener = {on_ping};

static void on_toplevel(void *d, struct xdg_toplevel *t, int32_t w, int32_t h, struct wl_array *states)
{
    wanted_width = w; wanted_height = h;
}
static void on_close(void *d, struct xdg_toplevel *t) { exit(0); }
static const struct xdg_toplevel_listener toplevel_listener = {.configure = on_toplevel, .close = on_close};

static void on_surface(void *d, struct xdg_surface *s, uint32_t serial)
{
    xdg_surface_ack_configure(s, serial);
    wl_surface_attach(surface, plain_buffer(wanted_width ? wanted_width : width, wanted_height ? wanted_height : height, color), 0, 0);
    wl_surface_damage(surface, 0, 0, 100000, 100000);
    wl_surface_commit(surface);
    printf("configured %d %d\n", wanted_width, wanted_height);
}
static const struct xdg_surface_listener surface_listener = {on_surface};

static void on_locked(void *d, struct zwp_locked_pointer_v1 *l) { puts("locked"); }
static void on_unlocked(void *d, struct zwp_locked_pointer_v1 *l) { puts("unlocked"); }
static const struct zwp_locked_pointer_v1_listener lock_listener = {on_locked, on_unlocked};
static void on_confined(void *d, struct zwp_confined_pointer_v1 *c) { puts("confined"); }
static void on_unconfined(void *d, struct zwp_confined_pointer_v1 *c) { puts("unconfined"); }
static const struct zwp_confined_pointer_v1_listener confinement_listener = {on_confined, on_unconfined};

static void on_global(void *d, struct wl_registry *r, uint32_t id, const char *name, uint32_t version)
{
#define BIND(variable, interface, highest) \
    if (!strcmp(name, interface.name)) variable = wl_registry_bind(r, id, &interface, version < highest ? version : highest)
    BIND(compositor, wl_compositor_interface, 4);
    BIND(shm, wl_shm_interface, 1);
    BIND(seat, wl_seat_interface, 1);
    BIND(shell, xdg_wm_base_interface, 1);
    BIND(fake, org_kde_kwin_fake_input_interface, 4);
    BIND(shapes, wp_cursor_shape_manager_v1_interface, 1);
    BIND(constraints, zwp_pointer_constraints_v1_interface, 1);
    BIND(activation, xdg_activation_v1_interface, 1);
}
static void on_global_removed(void *d, struct wl_registry *r, uint32_t id) {}
static const struct wl_registry_listener registry_listener = {on_global, on_global_removed};

static void on_token(void *d, struct xdg_activation_token_v1 *t, const char *token)
{
    snprintf(launch_token, sizeof launch_token, "%s", token);
    xdg_activation_token_v1_destroy(t);
}
static const struct xdg_activation_token_v1_listener token_listener = {on_token};

static void run(char *line)
{
    double a, b, c;
    if (sscanf(line, "move %lf %lf", &a, &b) == 2) {
        org_kde_kwin_fake_input_pointer_motion_absolute(fake, wl_fixed_from_double(a), wl_fixed_from_double(b));
    } else if (sscanf(line, "rel %lf %lf", &a, &b) == 2) {
        org_kde_kwin_fake_input_pointer_motion(fake, wl_fixed_from_double(a), wl_fixed_from_double(b));
    } else if (sscanf(line, "button %lf %lf", &a, &b) == 2) {
        org_kde_kwin_fake_input_button(fake, (uint32_t)a, (uint32_t)b);
    } else if (sscanf(line, "axis %lf %lf", &a, &b) == 2) {
        org_kde_kwin_fake_input_axis(fake, (uint32_t)a, wl_fixed_from_double(b));
    } else if (sscanf(line, "touch %lf %lf %lf", &a, &b, &c) == 3) {
        org_kde_kwin_fake_input_touch_down(fake, (uint32_t)a, wl_fixed_from_double(b), wl_fixed_from_double(c));
        org_kde_kwin_fake_input_touch_frame(fake);
        org_kde_kwin_fake_input_touch_up(fake, (uint32_t)a);
        org_kde_kwin_fake_input_touch_frame(fake);
    } else if (!strncmp(line, "cursor ", 7)) {
        snprintf(cursor, sizeof cursor, "%s", line + 7);
        apply_cursor();
    } else if (sscanf(line, "flood %lf %lf", &a, &b) == 2) {
        flood((int)a, (int)b);
    } else if (!strncmp(line, "launch ", 7)) {   // announces that the program is about to open a window
        struct xdg_activation_token_v1 *token = xdg_activation_v1_get_activation_token(activation);
        xdg_activation_token_v1_add_listener(token, &token_listener, NULL);
        xdg_activation_token_v1_set_app_id(token, line + 7);
        xdg_activation_token_v1_set_surface(token, surface);
        xdg_activation_token_v1_commit(token);
    } else if (!strcmp(line, "launched")) {
        xdg_activation_v1_activate(activation, launch_token, surface);
    } else if (!strcmp(line, "maximize")) {
        xdg_toplevel_set_maximized(toplevel);
    } else if (!strcmp(line, "fullscreen")) {
        xdg_toplevel_set_fullscreen(toplevel, NULL);
    } else if (!strcmp(line, "windowed")) {
        xdg_toplevel_unset_fullscreen(toplevel);
    } else if (!strcmp(line, "lock")) {
        lock = zwp_pointer_constraints_v1_lock_pointer(constraints, surface, pointer, NULL, ZWP_POINTER_CONSTRAINTS_V1_LIFETIME_PERSISTENT);
        zwp_locked_pointer_v1_add_listener(lock, &lock_listener, NULL);
    } else if (!strcmp(line, "confine")) {
        confinement = zwp_pointer_constraints_v1_confine_pointer(constraints, surface, pointer, NULL, ZWP_POINTER_CONSTRAINTS_V1_LIFETIME_PERSISTENT);
        zwp_confined_pointer_v1_add_listener(confinement, &confinement_listener, NULL);
    } else if (!strcmp(line, "release")) {
        if (lock) zwp_locked_pointer_v1_destroy(lock);
        if (confinement) zwp_confined_pointer_v1_destroy(confinement);
        lock = NULL; confinement = NULL;
    } else {
        printf("unknown command %s\n", line);
    }
    wl_display_roundtrip(display);
    puts("ok");
}

int main(int argc, char **argv)
{
    setvbuf(stdout, NULL, _IOLBF, 0);
    const char *unlock_file = argc == 3 && !strcmp(argv[1], "greeter") ? argv[2] : NULL;
    if (!unlock_file && argc > 1) color = strtoul(argv[1], NULL, 16);
    display = wl_display_connect(NULL);
    if (!display) return 1;
    wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!compositor || !shm || !shell) return 2;
    xdg_wm_base_add_listener(shell, &shell_listener, NULL);
    if (seat) wl_seat_add_listener(seat, &seat_listener, NULL);
    if (fake && !unlock_file) org_kde_kwin_fake_input_authenticate(fake, "pilot", "test");
    surface = wl_compositor_create_surface(compositor);
    struct xdg_surface *role = xdg_wm_base_get_xdg_surface(shell, surface);
    xdg_surface_add_listener(role, &surface_listener, NULL);
    toplevel = xdg_surface_get_toplevel(role);
    xdg_toplevel_add_listener(toplevel, &toplevel_listener, NULL);
    xdg_toplevel_set_title(toplevel, unlock_file ? "greeter" : "pilot");
    wl_surface_commit(surface);
    wl_display_roundtrip(display);
    wl_display_roundtrip(display);
    puts("ok");

    char input[4096];
    size_t used = 0;
    for (;;) {
        if (unlock_file && !access(unlock_file, F_OK)) return 0;
        while (wl_display_prepare_read(display)) wl_display_dispatch_pending(display);
        wl_display_flush(display);
        struct pollfd ready[] = {{wl_display_get_fd(display), POLLIN, 0}, {unlock_file ? -1 : 0, POLLIN, 0}};
        poll(ready, 2, 100);
        if (ready[0].revents) wl_display_read_events(display); else wl_display_cancel_read(display);
        if (wl_display_dispatch_pending(display) < 0) return 4;
        if (!ready[1].revents) continue;
        const ssize_t got = read(0, input + used, sizeof input - used - 1);
        if (got <= 0) return 0;
        used += got;
        input[used] = 0;
        char *line = input, *end;
        for (; (end = strchr(line, '\n')); line = end + 1) { *end = 0; run(line); }
        used = strlen(line);
        memmove(input, line, used + 1);
    }
}
