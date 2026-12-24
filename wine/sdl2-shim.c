// padkit's pad inside Wine on the Mac, without a virtual HID device (which
// needs SIP and AMFI off). Wine's winebus loads "libSDL2-2.0.0.dylib" by leaf
// name; scripts/install-wine-pad.sh puts this library where it is found first.
// It re-exports the real SDL2 and replaces only SDL_Init, which then also:
//   - hides the Steam Controller and macOS Steam's virtual Xbox 360 pad, so a
//     game sees padkit's pad and nothing twice
//   - starts a thread that connects to padkit's socket and, once padkit
//     answers, adds one SDL virtual gamepad and keeps it up to date
// The pad stays attached (at rest) if padkit goes away: games may log out or
// pause when a controller disconnects.
//
// Protocol (crates/padkit/src/platform/wine_pad.rs), little endian:
//   padkit -> shim, 20 bytes: "PKP1", u16 buttons (bit n = SDL_GameControllerButton n),
//     u16 zero, i16 LX LY RX RY LT RT (triggers rest at -32768)
//   shim -> padkit, 12 bytes: "PKR1", u16 low, u16 high, u32 ms
#include <errno.h>
#include <pthread.h>
#include <pwd.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

// The few SDL2 declarations used, so building needs no SDL headers.
typedef struct SDL_Joystick SDL_Joystick;
typedef struct {
    uint16_t version, type, naxes, nbuttons, nhats, vendor_id, product_id, padding;
    uint32_t button_mask, axis_mask;
    const char *name;
    void *userdata;
    void (*Update)(void *);
    void (*SetPlayerIndex)(void *, int);
    int (*Rumble)(void *, uint16_t, uint16_t);
    int (*RumbleTriggers)(void *, uint16_t, uint16_t);
    int (*SetLED)(void *, uint8_t, uint8_t, uint8_t);
    int (*SendEffect)(void *, const void *, int);
} VirtualDesc;
extern int SDL_InitSubSystem(uint32_t);
extern uint32_t SDL_WasInit(uint32_t);
extern int SDL_SetHint(const char *, const char *);
extern const char *SDL_GetError(void);
extern int SDL_JoystickAttachVirtualEx(const VirtualDesc *);
extern SDL_Joystick *SDL_JoystickOpen(int);
extern int SDL_JoystickSetVirtualAxis(SDL_Joystick *, int, int16_t);
extern int SDL_JoystickSetVirtualButton(SDL_Joystick *, int, uint8_t);
extern void SDL_LockJoysticks(void);
extern void SDL_UnlockJoysticks(void);

#define INIT_JOYSTICK 0x200u
#define INIT_GAMECONTROLLER 0x2000u
#define NBUTTONS 15
#define NAXES 6

static const int16_t REST[NAXES] = {0, 0, 0, 0, -32768, -32768};
static SDL_Joystick *pad;
static pthread_mutex_t sock_lock = PTHREAD_MUTEX_INITIALIZER;
static int sock = -1;

static int rumble(void *u, uint16_t low, uint16_t high) {
    (void)u;
    uint8_t m[12] = {'P', 'K', 'R', '1'};
    // SDL calls again with zeros when the effect ends; the time is a backstop.
    uint32_t ms = (low || high) ? 5000 : 0;
    memcpy(m + 4, &low, 2);
    memcpy(m + 6, &high, 2);
    memcpy(m + 8, &ms, 4);
    pthread_mutex_lock(&sock_lock);
    if (sock >= 0) (void)send(sock, m, sizeof m, MSG_DONTWAIT);
    pthread_mutex_unlock(&sock_lock);
    // Not SDL2's 0: the wrappers' SDL2 is sdl2-compat, which hands this to
    // SDL3 as a bool. winebus offers rumble only if a first call succeeds.
    return 1;
}

static void apply(uint16_t buttons, const int16_t *axes) {
    if (!pad) return;
    SDL_LockJoysticks();
    for (int i = 0; i < NBUTTONS; i++) SDL_JoystickSetVirtualButton(pad, i, (buttons >> i) & 1);
    for (int i = 0; i < NAXES; i++) SDL_JoystickSetVirtualAxis(pad, i, axes[i]);
    SDL_UnlockJoysticks();
}

static int attach(void) {
    static VirtualDesc d;
    d = (VirtualDesc){.version = 1, .type = 1 /* gamecontroller */, .naxes = NAXES, .nbuttons = NBUTTONS,
                      .vendor_id = 0x045e, .product_id = 0x0b13, .button_mask = (1u << NBUTTONS) - 1,
                      .axis_mask = (1u << NAXES) - 1, .name = "Xbox Wireless Controller (padkit)", .Rumble = rumble};
    SDL_LockJoysticks();
    int index = SDL_JoystickAttachVirtualEx(&d);
    if (index >= 0) pad = SDL_JoystickOpen(index);
    SDL_UnlockJoysticks();
    if (!pad) fprintf(stderr, "padkit: no virtual pad in Wine: %s\n", SDL_GetError());
    return pad != NULL;
}

static int dial(void) {
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    const char *path = getenv("PADKIT_WINE_SOCK");
    if (path) {
        snprintf(a.sun_path, sizeof a.sun_path, "%s", path);
    } else {
        // Not $HOME: a wrapper may have changed it.
        struct passwd pw, *res = NULL;
        char buf[4096];
        if (getpwuid_r(getuid(), &pw, buf, sizeof buf, &res) || !res) return -1;
        snprintf(a.sun_path, sizeof a.sun_path, "%s/Library/Application Support/padkit/wine-pad.sock", pw.pw_dir);
    }
    int s = socket(AF_UNIX, SOCK_STREAM, 0), one = 1;
    if (s < 0) return -1;
    setsockopt(s, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
    if (connect(s, (struct sockaddr *)&a, sizeof a)) {
        close(s);
        return -1;
    }
    return s;
}

static int read_full(int s, uint8_t *b, size_t n) {
    for (size_t at = 0; at < n;) {
        ssize_t r = read(s, b + at, n - at);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) return 0;
        at += (size_t)r;
    }
    return 1;
}

static void *feed(void *u) {
    (void)u;
    pthread_setname_np("padkit-pad");
    for (;;) {
        int s = dial();
        if (s < 0) {
            sleep(1);
            continue;
        }
        pthread_mutex_lock(&sock_lock);
        sock = s;
        pthread_mutex_unlock(&sock_lock);
        uint8_t m[20];
        while (read_full(s, m, sizeof m) && !memcmp(m, "PKP1", 4)) {
            uint16_t buttons;
            int16_t axes[NAXES];
            memcpy(&buttons, m + 4, 2);
            memcpy(axes, m + 8, sizeof axes);
            if (!pad && !attach()) break;
            apply(buttons, axes);
        }
        apply(0, REST);
        pthread_mutex_lock(&sock_lock);
        sock = -1;
        pthread_mutex_unlock(&sock_lock);
        close(s);
        sleep(1);
    }
    return NULL;
}

static void start(void) {
    pthread_t t;
    if (!pthread_create(&t, NULL, feed, NULL)) pthread_detach(t);
}

// Same contract as SDL2's, whose SDL_Init is SDL_InitSubSystem.
__attribute__((visibility("default"))) int SDL_Init(uint32_t flags) {
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    SDL_SetHint("SDL_JOYSTICK_HIDAPI_STEAM", "0");
    SDL_SetHint("SDL_JOYSTICK_BLACKLIST_DEVICES",
                "0x28de/0x1302,0x28de/0x1303,0x28de/0x1304,0x28de/0x1305,0x045e/0x028e");
    int r = SDL_InitSubSystem(flags);
    if (r == 0 && SDL_WasInit(INIT_JOYSTICK | INIT_GAMECONTROLLER)) pthread_once(&once, start);
    return r;
}
