/*
 * menu-drive: lazymkv's menu driver. It plays a Blu-ray's Java menu headlessly through libbluray, pressing the
 * keys of a key script, and writes a log and pictures of what the menu shows.
 *
 * What it does while it plays:
 *  - virtual blank clips: every open of .../BDMV/STREAM/<name>.m2ts returns a synthetic read-only
 *    file of the stand-in's real size whose bytes are valid 192-byte BDAV null packets
 *    (00 00 00 00 47 1F FF 10 FF..) at every offset. Nothing is written anywhere. -realclips turns it off.
 *  - player options -region A|B|C, -country xx, -lang xxx, -menulang/-audiolang/-pglang xxx
 *  - PIC lines (composed picture hash + changed area) after every key press and every shot
 *  - keyshot KEY NAME [QUIETMS] [MAXMS], settlepic QUIETMS MAXMS [MINPX], pic LABEL
 *  - REG lines decoding every write of PSR1 (audio) and PSR2 (subtitle), with the writer
 *
 * Usage: menu_drive <disc-folder> <out-dir> <script-file> [options]
 *   -speed X  -maxsec N  -mask HEX  -rate MBps  -persist DIR  -realclips
 *   -region A|B|C  -country xx  -lang xxx  -menulang xxx  -audiolang xxx  -pglang xxx
 *
 * This file is part of lazymkv and is under lazymkv's MIT licence. The program is linked statically with
 * libbluray, which is under the GNU Lesser General Public License. packaging/menu-runtime/build.sh builds it.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <stdint.h>
#include <stdarg.h>
#include <unistd.h>
#include <pthread.h>
#include <time.h>
#include <sys/time.h>
#include <sys/stat.h>

#include <libbluray/bluray.h>
#include <libbluray/overlay.h>
#include <libbluray/keys.h>
#include <libbluray/player_settings.h>
#include <libbluray/log_control.h>
#include <libbluray/filesystem.h>
#ifdef _WIN32
/* Windows (built by packaging/menu-runtime/build.sh): jvmprep() before anything else, mkdir without a mode,
   session paths joined with \, the log and the streams in binary mode (line feeds only). */
#include <direct.h>
#include <fcntl.h>
#include <io.h>
#include "jvmprep.h"
#define EXIT_JVMPREP 66
#define mkdir(path, mode) _mkdir(path)
#endif

static FILE *g_log;
static double g_t0;
static pthread_mutex_t g_log_mx = PTHREAD_MUTEX_INITIALIZER;
static const char *g_out;
static pthread_t g_main_thread;
static int g_play_started;
static double g_deadline = 1e18;
static int g_deadline_hit;

static double now_s(void)
{
    struct timeval tv;
    gettimeofday(&tv, NULL);
    return tv.tv_sec + tv.tv_usec / 1e6;
}

static void logf_(const char *fmt, ...)
{
    va_list ap;
    pthread_mutex_lock(&g_log_mx);
    fprintf(g_log, "[%9.3f] ", now_s() - g_t0);
    va_start(ap, fmt);
    vfprintf(g_log, fmt, ap);
    va_end(ap);
    fflush(g_log);
    pthread_mutex_unlock(&g_log_mx);
}

/* A failed allocation ends the run at once with a status of its own and the log line "out of memory" (the log is
   flushed by logf_; nothing else runs, since the failure may be on any thread, Java's included). */
#define EXIT_NOMEM 6
static void out_of_memory(void)
{
    if (g_log) logf_("out of memory\n");
    _Exit(EXIT_NOMEM);
}

/* ---- virtual blank clips (file hook) ---- */
typedef struct { int64_t size, pos; } VFILE;
static uint8_t g_unit[6144];             /* 32 null packets = one aligned unit */
static BD_FILE_OPEN g_orig_open;
static long g_vopens;

static void v_close(BD_FILE_H *f) { if (f) { free(f->internal); free(f); } }
static int64_t v_seek(BD_FILE_H *f, int64_t off, int32_t origin)
{
    VFILE *v = f->internal;
    int64_t np;
    switch (origin) {
    case SEEK_SET: np = off; break;
    case SEEK_CUR: np = v->pos + off; break;
    case SEEK_END: np = v->size + off; break;
    default: return -1;
    }
    if (np < 0) return -1;
    v->pos = np;
    return np;
}
static int64_t v_tell(BD_FILE_H *f) { return ((VFILE *)f->internal)->pos; }
static int v_eof(BD_FILE_H *f) { VFILE *v = f->internal; return v->pos >= v->size; }
static int64_t v_read(BD_FILE_H *f, uint8_t *buf, int64_t size)
{
    VFILE *v = f->internal;
    if (size <= 0 || v->pos >= v->size) return 0;
    int64_t n = v->size - v->pos;
    if (n > size) n = size;
    int64_t off = v->pos % 6144, done = 0;
    while (done < n) {
        int64_t k = 6144 - off;
        if (k > n - done) k = n - done;
        memcpy(buf + done, g_unit + off, (size_t)k);
        done += k;
        off = 0;
    }
    v->pos += n;
    return n;
}
static int64_t v_write(BD_FILE_H *f, const uint8_t *buf, int64_t size) { (void)f; (void)buf; (void)size; return -1; }

#ifdef _WIN32
static int is_sep(char c) { return c == '/' || c == '\\'; }

/* the last / or \ in S, or NULL */
static const char *last_sep(const char *s)
{
    const char *b = NULL;
    for (; *s; s++) if (is_sep(*s)) b = s;
    return b;
}

/* true for "...\BDMV\STREAM\<name>.m2ts" with / or \ for each separator (case-insensitive) */
static int is_stream_clip(const char *fn)
{
    size_t L = strlen(fn);
    if (L < 5 || strcasecmp(fn + L - 5, ".m2ts")) return 0;
    const char *b = last_sep(fn);
    if (!b) return 0;
    size_t pre = (size_t)(b - fn);
    if (pre < 11 || (pre > 11 && !is_sep(b[-12]))) return 0;
    const char *d = b - 11;
    return !strncasecmp(d, "BDMV", 4) && is_sep(d[4]) && !strncasecmp(d + 5, "STREAM", 6);
}
#else
/* true for ".../BDMV/STREAM/<name>.m2ts" (case-insensitive) */
static int is_stream_clip(const char *fn)
{
    size_t L = strlen(fn);
    if (L < 5 || strcasecmp(fn + L - 5, ".m2ts")) return 0;
    const char *b = strrchr(fn, '/');
    if (!b) return 0;
    size_t pre = (size_t)(b - fn);
    if (pre >= 12 && !strncasecmp(b - 12, "/BDMV/STREAM", 12)) return 1;
    if (pre == 11 && !strncasecmp(fn, "BDMV/STREAM", 11)) return 1;
    return 0;
}
#endif

static BD_FILE_H *hook_open(const char *fn, const char *mode)
{
    if (fn && mode && !strchr(mode, 'w') && !strchr(mode, 'a') && !strchr(mode, '+') && is_stream_clip(fn)) {
        struct stat st;
        if (stat(fn, &st) != 0) {
            logf_("VCLIP open %s: no such stand-in (stat failed) -> NULL\n", fn);
            return NULL;
        }
        BD_FILE_H *f = calloc(1, sizeof *f);
        VFILE *v = calloc(1, sizeof *v);
        if (!f || !v) out_of_memory();
        v->size = (int64_t)st.st_size;
        f->internal = v;
        f->close = v_close; f->seek = v_seek; f->tell = v_tell; f->eof = v_eof;
        f->read = v_read; f->write = v_write;
        g_vopens++;
#ifdef _WIN32
        const char *b = last_sep(fn);
#else
        const char *b = strrchr(fn, '/');
#endif
        logf_("VCLIP open %s size=%lld (virtual null packets, open #%ld)\n", b ? b + 1 : fn, (long long)v->size, g_vopens);
        return f;
    }
    return g_orig_open(fn, mode);
}

/* ---- PSR1 / PSR2 decoding from libbluray's log ---- */
static __thread int t_auto_pending;     /* "Selected stream" seen on this thread: next PSR1/2 write is libbluray's */
static uint32_t g_psr_last[3] = { 0xffffffff, 0xffffffff, 0xffffffff };
static int g_psr_known[3];

static void psr_desc(char *o, size_t n, unsigned reg, uint32_t v)
{
    if (reg == 1) {
        unsigned s = v & 0xff;
        if (s == 0xff || s == 0) snprintf(o, n, "audio stream none(%u)", s);
        else snprintf(o, n, "audio stream %u", s);
    } else {
        unsigned s = v & 0xfff;
        const char *disp = (v & 0x80000000u) ? "on" : "off";
        if (s == 0xfff || s == 0) snprintf(o, n, "subtitle stream none(%u) display %s", s, disp);
        else snprintf(o, n, "subtitle stream %u display %s", s, disp);
    }
}

static void psr_line(const char *kind, unsigned reg, uint32_t v)
{
    const char *by;
    if (!strcmp(kind, "restore")) by = "restore";
    else if (t_auto_pending) { by = "player-auto(language)"; t_auto_pending = 0; }
    else if (!g_play_started) by = "init";
    else if (!pthread_equal(pthread_self(), g_main_thread)) by = "disc-java";
    else by = "main-thread(hdmv-or-player)";
    char now[96], was[96];
    psr_desc(now, sizeof now, reg, v);
    if (g_psr_known[reg]) psr_desc(was, sizeof was, reg, g_psr_last[reg]);
    else snprintf(was, sizeof was, "unknown");
    int changed = !g_psr_known[reg] || g_psr_last[reg] != v;
    g_psr_last[reg] = v; g_psr_known[reg] = 1;
    pthread_mutex_lock(&g_log_mx);
    fprintf(g_log, "[%9.3f] REG PSR%u %s (raw 0x%08x) by=%s %s; was %s\n", now_s() - g_t0, reg, now, v, by,
            changed ? "CHANGED" : "same", was);
    fflush(g_log);
    pthread_mutex_unlock(&g_log_mx);
}

/* ---- one library message, one log line: begin ---- */
/* A library message reaches lib_log with the disc's own Java text in it (libbluray sends an applet's
   System.out and System.err there), line breaks included. log_escape writes MSG as exactly one line: a final
   line break is dropped and one is always added; inside, \n, \r, every other byte below 0x20 and 0x7f are written
   as the visible escapes \n, \r and \xNN, and a backslash as two, so no text can start a line of its own or forge
   an escape. A message without control bytes or backslashes comes out as before. */
static void log_escape(FILE *f, const char *msg)
{
    size_t n = strlen(msg);
    if (n && msg[n - 1] == '\n') n--;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)msg[i];
        if (c == '\\') fputs("\\\\", f);
        else if (c == '\n') fputs("\\n", f);
        else if (c == '\r') fputs("\\r", f);
        else if (c < 0x20 || c == 0x7f) fprintf(f, "\\x%02x", c);
        else fputc(c, f);
    }
    fputc('\n', f);
}

/* Digits at *P (no sign, no space, at most 19, no leading zero when NONZERO): the number, *P moved past them. */
static int read_number(const char **p, int nonzero, unsigned long long *v)
{
    const char *s = *p;
    int n = 0;
    *v = 0;
    while (*s >= '0' && *s <= '9' && n < 20) { *v = *v * 10 + (unsigned)(*s - '0'); s++; n++; }
    if (n == 0 || n > 19 || (nonzero && **p == '0')) return 0;
    *p = s;
    return 1;
}

/* A register message counts only when libbluray's own bluray.c wrote it: the whole message is
   "bluray.c:LINE: PSR change|write|restore: psrREG = VALUE" and at most one final line break, LINE a number
   that is not 0, VALUE at most 32 bits. Every message from Java starts with its own file name and has more in
   front ("Name.java:class.method:LINE: " or "NAME:0: "), so a disc's text never makes a REG line.
   *KIND is 0 change, 1 write, 2 restore. */
static int psr_message(const char *msg, int *kind, unsigned *reg, unsigned long *val)
{
    static const char *kinds[3] = { "change", "write", "restore" };
    const char *p = msg;
    unsigned long long line, r, v;
    if (strncmp(p, "bluray.c:", 9)) return 0;
    p += 9;
    if (!read_number(&p, 1, &line) || strncmp(p, ": PSR ", 6)) return 0;
    p += 6;
    int k;
    for (k = 0; k < 3; k++) {
        size_t n = strlen(kinds[k]);
        if (!strncmp(p, kinds[k], n) && !strncmp(p + n, ": psr", 5)) { p += n + 5; break; }
    }
    if (k == 3) return 0;
    if (!read_number(&p, 0, &r) || strncmp(p, " = ", 3)) return 0;
    p += 3;
    if (!read_number(&p, 0, &v) || v > 0xffffffffULL || r > 0xffffffffULL) return 0;
    if (*p == '\n') p++;
    if (*p) return 0;
    *kind = k; *reg = (unsigned)r; *val = (unsigned long)v;
    return 1;
}

/* 1 when libbluray's own bluray.c wrote MSG and it says TEXT: MSG is "bluray.c:LINE: " followed directly by TEXT,
   LINE a number that is not 0 (as psr_message reads it). A disc's Java text that says the same starts with its
   own file name, so it is never counted. */
static int library_says(const char *msg, const char *text)
{
    const char *p = msg;
    unsigned long long line;
    if (strncmp(p, "bluray.c:", 9)) return 0;
    p += 9;
    if (!read_number(&p, 1, &line) || strncmp(p, ": ", 2)) return 0;
    p += 2;
    return !strncmp(p, text, strlen(text));
}
/* ---- one library message, one log line: end ---- */
#ifdef _WIN32
/* ---- Windows: the file part of a library message: begin ---- */
/* libbluray cuts the folder off a message's file name at its last \ only (DIR_SEP_CHAR), and the cross-build's
   __FILE__ has / ("../libbluray-1.5.0/src/libbluray/bluray.c"). win_message returns MSG from just after the
   last / or \ before its first ':', so the file part is the bare name, as libbluray writes it on other systems ("bluray.c:");
   the rest is unchanged. Only libbluray's own C code has a / there. A message without one is the disc's Java text
   that libbluray already cut at its last \ (a Java method name may hold a \, which could leave
   "bluray.c:LINE: ..."): it is logged as it came, but library_says and psr_message never count it on this thread. */
static __thread int t_from_library;
static const char *win_message(const char *msg)
{
    const char *colon = strchr(msg, ':'), *base = msg;
    t_from_library = 0;
    if (colon)
        for (const char *p = msg; p < colon; p++) {
            if (*p == '/') t_from_library = 1;
            if (*p == '/' || *p == '\\') base = p + 1;
        }
    return base;
}
#define library_says(msg, text) (t_from_library && library_says(msg, text))
#define psr_message(msg, kind, reg, val) (t_from_library && psr_message(msg, kind, reg, val))
/* ---- Windows: the file part of a library message: end ---- */
#endif

/* ---- libbluray log, with flood control for per-unit messages ---- */
static long g_broken_units;
static long g_suppressed;
static void lib_log(const char *msg)
{
#ifdef _WIN32
    msg = win_message(msg);
#endif
    /* Only libbluray's own messages count (bluray.c:787 and bluray.c:354): a disc's Java text saying the same
       would otherwise mark a session's effect broken or change the next REG line's by= word. */
    if (library_says(msg, "Skipping broken unit at ")) {
        g_broken_units++;
        if (g_broken_units > 5) { g_suppressed++; return; }
    }
    if (library_says(msg, "Selected stream ")) t_auto_pending = 1;
    if (strstr(msg, "no change in value") || strstr(msg, "sync() ignored") || strstr(msg, "Ixc TRACE")) return;
    pthread_mutex_lock(&g_log_mx);
    fprintf(g_log, "[%9.3f] LIB ", now_s() - g_t0);
    log_escape(g_log, msg);
    fflush(g_log);
    pthread_mutex_unlock(&g_log_mx);

    static const char *names[3] = { "change", "write", "restore" };
    int kind; unsigned reg; unsigned long val;
    if (psr_message(msg, &kind, &reg, &val) && (reg == 1 || reg == 2))
        psr_line(names[kind], reg, (uint32_t)val);
}

/* ---- planes ---- */
typedef struct {
    int w, h;
    uint32_t *px;   /* ARGB, working */
    long draws, flushes;
} PLANE;

static PLANE g_argb[3];       /* PG, IG, BG from ARGB (BD-J) */
static PLANE g_yuv[2];        /* PG, IG from YUV overlay (HDMV), converted to ARGB */
static pthread_mutex_t g_pl_mx = PTHREAD_MUTEX_INITIALIZER;
static volatile double g_last_change;
static volatile long g_change_count;

static void plane_init(PLANE *p, int w, int h)
{
    if (p->w != w || p->h != h || !p->px) {
        free(p->px);
        p->px = calloc((size_t)w * h, 4);
        if (!p->px && (size_t)w * h != 0) out_of_memory();
        p->w = w; p->h = h;
    } else {
        memset(p->px, 0, (size_t)w * h * 4);
    }
}

static void argb_cb(void *handle, const BD_ARGB_OVERLAY *const ov)
{
    (void)handle;
    if (ov->plane > 2) return;
    PLANE *p = &g_argb[ov->plane];
    pthread_mutex_lock(&g_pl_mx);
    switch (ov->cmd) {
    case BD_ARGB_OVERLAY_INIT:
        plane_init(p, ov->w, ov->h);
        logf_("ARGB INIT plane=%d %dx%d at %d,%d\n", ov->plane, ov->w, ov->h, ov->x, ov->y);
        break;
    case BD_ARGB_OVERLAY_CLOSE:
        logf_("ARGB CLOSE plane=%d\n", ov->plane);
        if (p->px) memset(p->px, 0, (size_t)p->w * p->h * 4);
        break;
    case BD_ARGB_OVERLAY_DRAW:
        if (p->px && ov->argb) {
            for (int y = 0; y < ov->h; y++) {
                int dy = ov->y + y;
                if (dy < 0 || dy >= p->h) continue;
                int w = ov->w;
                if (ov->x + w > p->w) w = p->w - ov->x;
                if (w <= 0) continue;
                memcpy(p->px + (size_t)dy * p->w + ov->x, ov->argb + (size_t)y * ov->stride, (size_t)w * 4);
            }
        }
        p->draws++;
        if (p->draws <= 3 || p->draws % 50 == 0)
            logf_("ARGB DRAW plane=%d #%ld rect %d,%d %dx%d\n", ov->plane, p->draws, ov->x, ov->y, ov->w, ov->h);
        g_last_change = now_s();
        g_change_count++;
        break;
    case BD_ARGB_OVERLAY_FLUSH:
        p->flushes++;
        break;
    }
    pthread_mutex_unlock(&g_pl_mx);
}

static uint32_t yuv2argb(const BD_PG_PALETTE_ENTRY *e)
{
    double Y = e->Y - 16, Cb = e->Cb - 128, Cr = e->Cr - 128;
    int r = (int)(1.164 * Y + 1.793 * Cr);
    int g = (int)(1.164 * Y - 0.213 * Cb - 0.533 * Cr);
    int b = (int)(1.164 * Y + 2.112 * Cb);
    if (r < 0) r = 0;
    if (r > 255) r = 255;
    if (g < 0) g = 0;
    if (g > 255) g = 255;
    if (b < 0) b = 0;
    if (b > 255) b = 255;
    return ((uint32_t)e->T << 24) | (r << 16) | (g << 8) | b;
}

static long g_yuv_events;
static void yuv_cb(void *handle, const BD_OVERLAY *const ov)
{
    (void)handle;
    if (!ov) { logf_("YUV overlay closed (NULL)\n"); return; }
    if (ov->plane > 1) return;
    PLANE *p = &g_yuv[ov->plane];
    pthread_mutex_lock(&g_pl_mx);
    g_yuv_events++;
    switch (ov->cmd) {
    case BD_OVERLAY_INIT:
        plane_init(p, ov->w, ov->h);
        logf_("YUV INIT plane=%d %dx%d\n", ov->plane, ov->w, ov->h);
        break;
    case BD_OVERLAY_CLOSE:
        logf_("YUV CLOSE plane=%d\n", ov->plane);
        if (p->px) memset(p->px, 0, (size_t)p->w * p->h * 4);
        break;
    case BD_OVERLAY_CLEAR:
    case BD_OVERLAY_HIDE:
        if (p->px) memset(p->px, 0, (size_t)p->w * p->h * 4);
        g_last_change = now_s(); g_change_count++;
        break;
    case BD_OVERLAY_WIPE:
        if (p->px)
            for (int y = ov->y; y < ov->y + ov->h && y < p->h; y++)
                for (int x = ov->x; x < ov->x + ov->w && x < p->w; x++) p->px[(size_t)y * p->w + x] = 0;
        g_last_change = now_s(); g_change_count++;
        break;
    case BD_OVERLAY_DRAW:
        if (p->px && ov->img && ov->palette) {
            const BD_PG_RLE_ELEM *r = ov->img;
            int x = 0, y = 0;
            while (y < ov->h) {
                if (r->len == 0) { y++; x = 0; r++; continue; }
                uint32_t c = yuv2argb(&ov->palette[r->color & 0xff]);
                for (int i = 0; i < r->len; i++, x++) {
                    int px = ov->x + x, py = ov->y + y;
                    if (px < p->w && py < p->h && x < ov->w) p->px[(size_t)py * p->w + px] = c;
                }
                r++;
            }
        }
        p->draws++;
        logf_("YUV DRAW plane=%d #%ld rect %d,%d %dx%d\n", ov->plane, p->draws, ov->x, ov->y, ov->w, ov->h);
        g_last_change = now_s(); g_change_count++;
        break;
    case BD_OVERLAY_FLUSH:
        p->flushes++;
        break;
    }
    pthread_mutex_unlock(&g_pl_mx);
}

static void blend(uint8_t *rgb, uint32_t c)
{
    unsigned a = c >> 24;
    if (!a) return;
    unsigned r = (c >> 16) & 0xff, g = (c >> 8) & 0xff, b = c & 0xff;
    rgb[0] = (uint8_t)((r * a + rgb[0] * (255 - a)) / 255);
    rgb[1] = (uint8_t)((g * a + rgb[1] * (255 - a)) / 255);
    rgb[2] = (uint8_t)((b * a + rgb[2] * (255 - a)) / 255);
}

/* ---- composed picture ---- */
typedef struct {
    int W, H;
    uint8_t *rgb;
    long nonblack;
    int bx0, by0, bx1, by1;
    uint64_t hash;
    long d_pg, d_ig, d_bg;
} PIC;

static PIC compose(void)
{
    PIC P;
    memset(&P, 0, sizeof P);
    int W = 1920, H = 1080;
    pthread_mutex_lock(&g_pl_mx);
    for (int i = 0; i < 3; i++) if (g_argb[i].px && g_argb[i].w > W) { W = g_argb[i].w; H = g_argb[i].h; }
    uint8_t *rgb = calloc((size_t)W * H, 3);
    if (!rgb) out_of_memory();
    PLANE *order[5] = { &g_argb[2], &g_yuv[0], &g_argb[0], &g_yuv[1], &g_argb[1] };
    for (int k = 0; k < 5; k++) {
        PLANE *p = order[k];
        if (!p->px) continue;
        for (int y = 0; y < p->h && y < H; y++) {
            const uint32_t *row = p->px + (size_t)y * p->w;
            for (int x = 0; x < p->w && x < W; x++) {
                uint32_t c = row[x];
                if (c >> 24) blend(rgb + ((size_t)y * W + x) * 3, c);
            }
        }
    }
    P.d_ig = g_argb[1].draws; P.d_bg = g_argb[2].draws; P.d_pg = g_argb[0].draws;
    pthread_mutex_unlock(&g_pl_mx);

    int bx0 = W, by0 = H, bx1 = -1, by1 = -1;
    long nb = 0;
    uint64_t h = 1469598103934665603ULL;
    for (int y = 0; y < H; y++) {
        const uint8_t *q = rgb + (size_t)y * W * 3;
        for (int x = 0; x < W; x++, q += 3) {
            if (q[0] | q[1] | q[2]) {
                nb++;
                if (x < bx0) bx0 = x;
                if (x > bx1) bx1 = x;
                if (y < by0) by0 = y;
                if (y > by1) by1 = y;
            }
        }
    }
    /* FNV-1a over 64-bit words (fast; collisions irrelevant here) */
    size_t nbytes = (size_t)W * H * 3, nw = nbytes / 8;
    const uint64_t *w64 = (const uint64_t *)rgb;
    for (size_t i = 0; i < nw; i++) { h ^= w64[i]; h *= 1099511628211ULL; }
    for (size_t i = nw * 8; i < nbytes; i++) { h ^= rgb[i]; h *= 1099511628211ULL; }
    h ^= (uint64_t)W << 32 | (uint64_t)H;
    P.W = W; P.H = H; P.rgb = rgb; P.nonblack = nb;
    P.bx0 = bx0; P.by0 = by0; P.bx1 = bx1; P.by1 = by1; P.hash = h;
    return P;
}

static PIC g_prev;            /* picture at the previous check (key press or shot) */
static char g_prev_label[200];

/* log one PIC line comparing p with the previous check, then make p the reference (takes ownership) */
static void pic_check(const char *label, PIC p)
{
    char bb[64];
    if (p.bx1 >= 0) snprintf(bb, sizeof bb, "%d,%d-%d,%d", p.bx0, p.by0, p.bx1, p.by1);
    else snprintf(bb, sizeof bb, "none");
    if (!g_prev.rgb) {
        logf_("PIC %s: FIRST hash=%016llx nonblack=%ld content=%s\n", label, (unsigned long long)p.hash, p.nonblack, bb);
    } else if (g_prev.W != p.W || g_prev.H != p.H) {
        logf_("PIC %s: CHANGED hash=%016llx nonblack=%ld size %dx%d->%dx%d (whole frame) since [%s]\n", label,
              (unsigned long long)p.hash, p.nonblack, g_prev.W, g_prev.H, p.W, p.H, g_prev_label);
    } else if (g_prev.hash == p.hash && !memcmp(g_prev.rgb, p.rgb, (size_t)p.W * p.H * 3)) {
        logf_("PIC %s: SAME hash=%016llx nonblack=%ld since [%s]\n", label, (unsigned long long)p.hash, p.nonblack, g_prev_label);
    } else {
        int x0 = p.W, y0 = p.H, x1 = -1, y1 = -1;
        long nd = 0;
        size_t rowb = (size_t)p.W * 3;
        for (int y = 0; y < p.H; y++) {
            const uint8_t *a = g_prev.rgb + y * rowb, *b = p.rgb + y * rowb;
            if (!memcmp(a, b, rowb)) continue;
            for (int x = 0; x < p.W; x++)
                if (a[x * 3] != b[x * 3] || a[x * 3 + 1] != b[x * 3 + 1] || a[x * 3 + 2] != b[x * 3 + 2]) {
                    nd++;
                    if (x < x0) x0 = x;
                    if (x > x1) x1 = x;
                    if (y < y0) y0 = y;
                    if (y > y1) y1 = y;
                }
        }
        logf_("PIC %s: CHANGED hash=%016llx nonblack=%ld changed_area=%d,%d-%d,%d (%dx%d, %ld px) since [%s]\n", label,
              (unsigned long long)p.hash, p.nonblack, x0, y0, x1, y1, x1 - x0 + 1, y1 - y0 + 1, nd, g_prev_label);
    }
    free(g_prev.rgb);
    g_prev = p;
    snprintf(g_prev_label, sizeof g_prev_label, "%s", label);
}

static void screenshot(const char *name, const char *pic_label)
{
    PIC p = compose();
    char path[1024];
#ifdef _WIN32
    snprintf(path, sizeof path, "%s\\%s.ppm", g_out, name);
#else
    snprintf(path, sizeof path, "%s/%s.ppm", g_out, name);
#endif
    FILE *f = fopen(path, "wb");
    if (f) {
        fprintf(f, "P6\n%d %d\n255\n", p.W, p.H);
        fwrite(p.rgb, 3, (size_t)p.W * p.H, f);
        fclose(f);
    }
    logf_("SHOT %s.ppm %dx%d nonblack=%ld bbox=%d,%d-%d,%d (argb draws pg=%ld ig=%ld bg=%ld, yuv events=%ld)\n",
          name, p.W, p.H, p.nonblack, p.bx0, p.by0, p.bx1, p.by1, p.d_pg, p.d_ig, p.d_bg, g_yuv_events);
    char lab[200];
    snprintf(lab, sizeof lab, "%s", pic_label ? pic_label : "");
    if (!pic_label) snprintf(lab, sizeof lab, "shot %s", name);
    pic_check(lab, p);
}

/* ---- state ---- */
typedef struct {
    int title, playlist, playitem, chapter, angle;
    int audio, pg, pg_on, ig, sec_audio, sec_audio_on;
    int menu, popup, still;
    uint32_t uo_mask, kit;
    int end_of_title, errors, idle;
    long read_errors;
} STATE;
static STATE S = { -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0, 0, 0, 0, 0, 0 };

static BLURAY *g_bd;
static double g_speed = 1.0;
static double g_rate_cap = -1;

/* pacing anchors */
static double g_anchor_wall;
static uint64_t g_anchor_tt;
static double g_anchor_bytes_wall;
static double g_consumed;     /* bytes consumed since byte anchor (incl. skipped units) */
static int g_still_infinite;
static double g_still_until;
static int g_idle;

static void reset_anchor(void)
{
    g_anchor_wall = now_s();
    g_anchor_tt = bd_tell_time(g_bd);
    g_anchor_bytes_wall = g_anchor_wall;
    g_consumed = 0;
}

static void print_state(const char *why)
{
    logf_("STATE(%s) title=%d playlist=%05d playitem=%d chapter=%d audio=%d pg=%d pg_on=%d ig=%d secaudio=%d/%d "
          "menu=%d popup=%d still=%d uo=0x%x kit=0x%x tell_time=%.3fs cur_title=%u eot=%d read_errors=%ld broken_units=%ld\n",
          why, S.title, S.playlist, S.playitem, S.chapter, S.audio, S.pg, S.pg_on, S.ig, S.sec_audio, S.sec_audio_on,
          S.menu, S.popup, S.still, S.uo_mask, S.kit, bd_tell_time(g_bd) / 90000.0, bd_get_current_title(g_bd),
          S.end_of_title, S.read_errors, g_broken_units);
}

static long g_last_event_count[64];
static int g_wait_ev = -1, g_wait_param = -1, g_wait_hit;

static void handle_event(const BD_EVENT *ev)
{
    if (ev->event == BD_EVENT_NONE) return;
    uint32_t e = ev->event, p = ev->param;
    if (e < 64) g_last_event_count[e]++;
    if ((int)e == g_wait_ev && (g_wait_param < 0 || (uint32_t)g_wait_param == p)) g_wait_hit = 1;
    switch (e) {
    case BD_EVENT_READ_ERROR:
        S.read_errors++;
        g_consumed += 6144;
        if (S.read_errors <= 3 || S.read_errors % 20000 == 0)
            logf_("EVENT READ_ERROR %u (count %ld)\n", p, S.read_errors);
        return;
    case BD_EVENT_IDLE:
        g_idle = 1;
        if (g_last_event_count[e] <= 3 || g_last_event_count[e] % 2000 == 0)
            logf_("EVENT IDLE %u (count %ld)\n", p, g_last_event_count[e]);
        return;
    case BD_EVENT_TITLE: S.title = p; S.end_of_title = 0; break;
    case BD_EVENT_PLAYLIST: S.playlist = p; S.end_of_title = 0; g_still_infinite = 0; g_still_until = 0; reset_anchor(); break;
    case BD_EVENT_PLAYITEM: S.playitem = p; reset_anchor(); break;
    case BD_EVENT_CHAPTER: S.chapter = p; break;
    case BD_EVENT_ANGLE: S.angle = p; break;
    case BD_EVENT_AUDIO_STREAM: S.audio = p; break;
    case BD_EVENT_PG_TEXTST_STREAM: S.pg = p; break;
    case BD_EVENT_PG_TEXTST: S.pg_on = p; break;
    case BD_EVENT_IG_STREAM: S.ig = p; break;
    case BD_EVENT_SECONDARY_AUDIO_STREAM: S.sec_audio = p; break;
    case BD_EVENT_SECONDARY_AUDIO: S.sec_audio_on = p; break;
    case BD_EVENT_MENU: S.menu = p; break;
    case BD_EVENT_POPUP: S.popup = p; break;
    case BD_EVENT_STILL: S.still = p; break;
    case BD_EVENT_STILL_TIME:
        if (p == 0) g_still_infinite = 1;
        else if (g_still_until == 0) g_still_until = now_s() + p / g_speed;
        break;
    case BD_EVENT_UO_MASK_CHANGED: S.uo_mask = p; break;
    case BD_EVENT_KEY_INTEREST_TABLE: S.kit = p; break;
    case BD_EVENT_END_OF_TITLE: S.end_of_title = 1; break;
    case BD_EVENT_SEEK: reset_anchor(); break;
    case BD_EVENT_DISCONTINUITY: reset_anchor(); break;
    case BD_EVENT_PLAYLIST_STOP: break;
    case BD_EVENT_ERROR: S.errors++; break;
    default: break;
    }
    if (e == BD_EVENT_STILL_TIME && g_last_event_count[e] > 3 && g_last_event_count[e] % 500) return;
    if (e == BD_EVENT_END_OF_TITLE && g_last_event_count[e] > 3 && g_last_event_count[e] % 500) return;
    const char *n = bd_event_name(e);
    logf_("EVENT %s %u (0x%x)\n", n ? n : "?", p, p);
    if (e == BD_EVENT_TITLE || e == BD_EVENT_PLAYLIST || e == BD_EVENT_AUDIO_STREAM ||
        e == BD_EVENT_PG_TEXTST_STREAM || e == BD_EVENT_PG_TEXTST || e == BD_EVENT_ERROR)
        print_state(n ? n : "?");
}

static unsigned char g_buf[6144 * 32];
static long g_bytes_total;

/* one scheduler tick: poll events, read stream if playback is behind schedule */
static void tick(void)
{
    BD_EVENT ev;
    g_idle = 0;
    do {
        ev.event = BD_EVENT_NONE;
        bd_read_ext(g_bd, g_buf, 0, &ev);
        handle_event(&ev);
    } while (ev.event != BD_EVENT_NONE);
    while (bd_get_event(g_bd, &ev)) handle_event(&ev);

    if (g_still_until > 0 && now_s() >= g_still_until) {
        logf_("still time over -> bd_read_skip_still\n");
        g_still_until = 0;
        bd_read_skip_still(g_bd);
    }
    if (g_still_infinite) return;

    double t = now_s();
    int loops = 0;
    while (loops++ < 64) {
        uint64_t tt = bd_tell_time(g_bd);
        double clock_due = (t - g_anchor_wall) * 90000.0 * g_speed + 45000.0; /* 0.5 s pre-roll */
        double bytes_due = (t - g_anchor_bytes_wall) * g_rate_cap * g_speed + 6144 * 64;
        if ((double)((int64_t)tt - (int64_t)g_anchor_tt) > clock_due) break;
        if (g_consumed > bytes_due) break;
        ev.event = BD_EVENT_NONE;
        int r = bd_read_ext(g_bd, g_buf, sizeof g_buf, &ev);
        handle_event(&ev);
        while (bd_get_event(g_bd, &ev)) handle_event(&ev);
        if (r > 0) { g_consumed += r; g_bytes_total += r; continue; }
        if (r < 0) { logf_("bd_read_ext error %d\n", r); S.errors++; break; }
        if (g_idle || g_still_infinite || g_still_until > 0) break;
        if (S.end_of_title) break;
    }
}

static void run_for(double sec)
{
    double end = now_s() + sec;
    while (now_s() < end) {
        if (now_s() > g_deadline) { g_deadline_hit = 1; return; }
        tick();
        usleep(4000);
    }
}

/* wait until the composed picture is unchanged for QUIET s (and has >= minpx non-black pixels) */
static int settle_pic(double quiet, double mx, long minpx, double *took, long *nb)
{
    double st = now_s(), last_change = st;
    uint64_t last = 0;
    int have = 0, ok = 0;
    for (;;) {
        PIC p = compose();
        if (!have || p.hash != last) { last = p.hash; have = 1; last_change = now_s(); }
        *nb = p.nonblack;
        free(p.rgb);
        if (p.nonblack >= minpx && now_s() - last_change >= quiet) { ok = 1; break; }
        if (now_s() - st >= mx || g_deadline_hit) break;
        run_for(0.1);
    }
    *took = now_s() - st;
    return ok;
}

/* A picture's name (shot NAME, keyshot KEY NAME) becomes a file name in the out folder: 1 to 64 characters of
   A-Z a-z 0-9 . _ -, not starting with a dot, so that no name reaches outside the out folder. */
static int picture_name_ok(const char *s)
{
    size_t n = strlen(s);
    if (n < 1 || n > 64 || s[0] == '.') return 0;
    for (size_t i = 0; i < n; i++) {
        char c = s[i];
        if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '.' || c == '_' ||
              c == '-'))
            return 0;
    }
    return 1;
}

static int key_code(const char *n)
{
    struct { const char *n; int k; } t[] = {
        {"UP", BD_VK_UP}, {"DOWN", BD_VK_DOWN}, {"LEFT", BD_VK_LEFT}, {"RIGHT", BD_VK_RIGHT},
        {"ENTER", BD_VK_ENTER}, {"POPUP", BD_VK_POPUP}, {"ROOT_MENU", BD_VK_ROOT_MENU},
        {"RED", BD_VK_RED}, {"GREEN", BD_VK_GREEN}, {"YELLOW", 405}, {"BLUE", BD_VK_BLUE},
    };
    for (size_t i = 0; i < sizeof t / sizeof t[0]; i++) if (!strcmp(t[i].n, n)) return t[i].k;
    if (n[0] >= '0' && n[0] <= '9' && !n[1]) return BD_VK_0 + (n[0] - '0');
    return -1;
}

static int event_code(const char *n)
{
    for (int i = 0; i < 40; i++) {
        const char *en = bd_event_name(i);
        if (!en) continue;
        if (!strcmp(en, n)) return i;
        if (!strncmp(en, "BD_EVENT_", 9) && !strcmp(en + 9, n)) return i;
    }
    return -1;
}

static int parse_region(const char *s)
{
    if (!strcasecmp(s, "A")) return BLURAY_REGION_A;
    if (!strcasecmp(s, "B")) return BLURAY_REGION_B;
    if (!strcasecmp(s, "C")) return BLURAY_REGION_C;
    return -1;
}

int main(int argc, char **argv)
{
#ifdef _WIN32
    /* jvmprep writes over two function entries: only safe before any thread exists and before libbluray can load
       jvm.dll. Its lines go to the error stream, never the log. */
    _setmode(_fileno(stdout), _O_BINARY);
    _setmode(_fileno(stderr), _O_BINARY);
    if (jvmprep(stderr) != 0) return EXIT_JVMPREP;
#endif
    if (argc < 4) {
        fprintf(stderr, "usage: menu_drive <disc> <outdir> <script> [-speed X] [-maxsec N] [-mask HEX] [-rate MBps] "
                        "[-persist DIR] [-realclips] [-region A|B|C] [-country xx] [-lang xxx] [-menulang xxx] "
                        "[-audiolang xxx] [-pglang xxx]\n");
        return 64;
    }
    const char *disc = argv[1];
    g_out = argv[2];
    const char *script = argv[3];
    double maxsec = 600;
    uint32_t mask = 0x3840;
    const char *persist = NULL;
    int virtual_clips = 1;
    const char *region_s = "A", *country = "us", *menulang = "eng", *audiolang = "eng", *pglang = "eng";
    for (int i = 4; i < argc; i++) {
        const char *o = argv[i];
        if (!strcmp(o, "-realclips")) { virtual_clips = 0; continue; }
        if (i + 1 >= argc) { fprintf(stderr, "option %s needs a value\n", o); return 64; }
        const char *v = argv[++i];
        if (!strcmp(o, "-speed")) g_speed = atof(v);
        else if (!strcmp(o, "-maxsec")) maxsec = atof(v);
        else if (!strcmp(o, "-mask")) mask = (uint32_t)strtoul(v, NULL, 16);
        else if (!strcmp(o, "-rate")) g_rate_cap = atof(v) * 1e6;
        else if (!strcmp(o, "-persist")) persist = v;
        else if (!strcmp(o, "-region")) region_s = v;
        else if (!strcmp(o, "-country")) country = v;
        else if (!strcmp(o, "-lang")) menulang = audiolang = pglang = v;
        else if (!strcmp(o, "-menulang")) menulang = v;
        else if (!strcmp(o, "-audiolang")) audiolang = v;
        else if (!strcmp(o, "-pglang")) pglang = v;
        else { fprintf(stderr, "unknown option %s\n", o); return 64; }
    }
    int region = parse_region(region_s);
    if (region < 0) { fprintf(stderr, "bad -region %s (A, B or C)\n", region_s); return 64; }
    if (strlen(country) != 2 || strlen(menulang) != 3 || strlen(audiolang) != 3 || strlen(pglang) != 3) {
        fprintf(stderr, "country must be 2 letters, languages 3 letters (ISO 639-2)\n");
        return 64;
    }
    if (g_rate_cap < 0) g_rate_cap = virtual_clips ? 64e6 : 8e6;
    mask |= DBG_BLURAY;   /* REG lines are decoded from DBG_BLURAY messages */

    mkdir(g_out, 0755);
    char lp[1024];
#ifdef _WIN32
    snprintf(lp, sizeof lp, "%s\\log.txt", g_out);
    g_log = fopen(lp, "wb");
#else
    snprintf(lp, sizeof lp, "%s/log.txt", g_out);
    g_log = fopen(lp, "w");
#endif
    if (!g_log) { perror(lp); return 65; }
    g_t0 = now_s();
    g_deadline = g_t0 + maxsec;
    g_main_thread = pthread_self();

    /* one aligned unit of 32 BDAV null packets */
    for (int k = 0; k < 32; k++) {
        uint8_t *q = g_unit + k * 192;
        memset(q, 0xff, 192);
        q[0] = q[1] = q[2] = q[3] = 0x00;
        q[4] = 0x47; q[5] = 0x1f; q[6] = 0xff; q[7] = 0x10;
    }

    bd_set_debug_handler(lib_log);
    bd_set_debug_mask(mask);

    int maj, min, mic;
    bd_get_version(&maj, &min, &mic);
    logf_("menu_drive start: libbluray %d.%d.%d disc=%s speed=%.2f mask=0x%x rate_cap=%.1fMB/s clips=%s maxsec=%.0f\n",
          maj, min, mic, disc, g_speed, mask, g_rate_cap / 1e6, virtual_clips ? "VIRTUAL(null packets)" : "REAL(files on disk)",
          maxsec);

    if (virtual_clips) {
        g_orig_open = bd_register_file(hook_open);
        if (!g_orig_open) { logf_("bd_register_file returned no previous opener\n"); return 5; }
        logf_("file hook registered: BDMV/STREAM/*.m2ts are virtual null-packet clips\n");
    }

    BLURAY *bd = bd_init();
    g_bd = bd;
    if (!bd) { logf_("bd_init failed\n"); return 1; }

    struct { int idx; uint32_t v; const char *n; } ints[] = {
        { BLURAY_PLAYER_SETTING_REGION_CODE, (uint32_t)region, "REGION_CODE" },
        { BLURAY_PLAYER_SETTING_PARENTAL, 99, "PARENTAL" },
        { BLURAY_PLAYER_SETTING_DECODE_PG, 1, "DECODE_PG" },
        { BLURAY_PLAYER_SETTING_PERSISTENT_STORAGE, 1, "PERSISTENT_STORAGE" },
        { BLURAY_PLAYER_SETTING_OUTPUT_PREFER, BLURAY_OUTPUT_PREFER_2D, "OUTPUT_PREFER(2D)" },
        { BLURAY_PLAYER_SETTING_AUDIO_CAP, 0xffff, "AUDIO_CAP(all)" },
    };
    for (size_t i = 0; i < sizeof ints / sizeof ints[0]; i++) {
        int ok = bd_set_player_setting(bd, ints[i].idx, ints[i].v);
        logf_("setting %s=%u -> %s\n", ints[i].n, ints[i].v, ok ? "ok" : "FAILED");
    }
    logf_("setting region letter %s\n", region_s);
    struct { int idx; const char *v; const char *n; } strs[] = {
        { BLURAY_PLAYER_SETTING_AUDIO_LANG, audiolang, "AUDIO_LANG" },
        { BLURAY_PLAYER_SETTING_PG_LANG, pglang, "PG_LANG" },
        { BLURAY_PLAYER_SETTING_MENU_LANG, menulang, "MENU_LANG" },
        { BLURAY_PLAYER_SETTING_COUNTRY_CODE, country, "COUNTRY_CODE" },
    };
    for (size_t i = 0; i < sizeof strs / sizeof strs[0]; i++) {
        int ok = bd_set_player_setting_str(bd, strs[i].idx, strs[i].v);
        logf_("setting %s=%s -> %s\n", strs[i].n, strs[i].v, ok ? "ok" : "FAILED");
    }

    if (persist) {
        char pp[1024], cp[1024];
#ifdef _WIN32
        snprintf(pp, sizeof pp, "%s\\persist", persist);
        snprintf(cp, sizeof cp, "%s\\cache", persist);
#else
        snprintf(pp, sizeof pp, "%s/persist", persist);
        snprintf(cp, sizeof cp, "%s/cache", persist);
#endif
        mkdir(persist, 0755); mkdir(pp, 0755); mkdir(cp, 0755);
        logf_("setting PERSISTENT_ROOT=%s -> %d\n", pp, bd_set_player_setting_str(bd, BLURAY_PLAYER_PERSISTENT_ROOT, pp));
        logf_("setting CACHE_ROOT=%s -> %d\n", cp, bd_set_player_setting_str(bd, BLURAY_PLAYER_CACHE_ROOT, cp));
    }

    bd_get_event(bd, NULL);   /* init event queue */

    double t_open = now_s();
    if (!bd_open_disc(bd, disc, NULL)) { logf_("bd_open_disc failed\n"); return 2; }
    const BLURAY_DISC_INFO *di = bd_get_disc_info(bd);
    logf_("opened in %.3fs: bluray=%d first_play=%d top_menu=%d titles=%u hdmv=%u bdj=%u jvm=%d bdj_handled=%d aacs=%d\n",
          now_s() - t_open, di->bluray_detected, di->first_play_supported, di->top_menu_supported, di->num_titles,
          di->num_hdmv_titles, di->num_bdj_titles, di->libjvm_detected, di->bdj_handled, di->aacs_detected);
    if (di->first_play) logf_("first play: bdj=%d id_ref=%u\n", di->first_play->bdj, di->first_play->id_ref);
    if (di->top_menu) logf_("top menu: bdj=%d id_ref=%u\n", di->top_menu->bdj, di->top_menu->id_ref);
    for (uint32_t i = 1; i <= di->num_titles; i++)
        logf_("title %u: bdj=%d id_ref=%u interactive=%d accessible=%d hidden=%d\n", i, di->titles[i]->bdj,
              di->titles[i]->id_ref, di->titles[i]->interactive, di->titles[i]->accessible, di->titles[i]->hidden);

    bd_register_overlay_proc(bd, NULL, yuv_cb);
    bd_register_argb_overlay_proc(bd, NULL, argb_cb, NULL);

    double t_play = now_s();
    g_play_started = 1;
    int pr = bd_play(bd);
    logf_("bd_play -> %d (%.3fs)\n", pr, now_s() - t_play);
    if (!pr) return 3;
    reset_anchor();

    FILE *sf = fopen(script, "r");
    if (!sf) { logf_("cannot open script %s\n", script); return 4; }
    char line[512];
    int lineno = 0;
    while (fgets(line, sizeof line, sf)) {
        lineno++;
        char *c = strchr(line, '#'); if (c) *c = 0;
        char cmd[64] = "", a1[128] = "", a2[128] = "", a3[128] = "", a4[128] = "";
        int n = sscanf(line, "%63s %127s %127s %127s %127s", cmd, a1, a2, a3, a4);
        if (n < 1) continue;
        if (g_deadline_hit || now_s() > g_deadline) { logf_("maxsec reached (%.0f s): stopping the script\n", maxsec); break; }
        logf_("SCRIPT %d: %s %s %s %s %s\n", lineno, cmd, a1, a2, a3, a4);
        if (!strcmp(cmd, "wait")) run_for(atof(a1) / 1000.0);
        else if (!strcmp(cmd, "key")) {
            int k = key_code(a1);
            int cnt = n >= 3 ? atoi(a2) : 1;
            int gap = n >= 4 ? atoi(a3) : 400;
            if (k < 0) { logf_("unknown key %s\n", a1); continue; }
            for (int i = 0; i < cnt; i++) {
                int r = bd_user_input(bd, -1, (uint32_t)k);
                logf_("KEY %s -> %d\n", a1, r);
                run_for(gap / 1000.0);
                char lab[200];
                snprintf(lab, sizeof lab, "line %d key %s %d/%d +%dms", lineno, a1, i + 1, cnt, gap);
                pic_check(lab, compose());
            }
        }
        else if (!strcmp(cmd, "keyshot")) {
            int k = key_code(a1);
            if (k < 0 || n < 3) { logf_("keyshot needs KEY NAME [QUIETMS] [MAXMS] (got %s %s)\n", a1, a2); continue; }
            if (!picture_name_ok(a2)) { logf_("bad picture name\n"); continue; }
            double quiet = n >= 4 ? atof(a3) / 1000.0 : 1.0;
            double mx = n >= 5 ? atof(a4) / 1000.0 : 8.0;
            int r = bd_user_input(bd, -1, (uint32_t)k);
            logf_("KEY %s -> %d\n", a1, r);
            double took; long nb;
            run_for(0.1);
            int ok = settle_pic(quiet, mx, 0, &took, &nb);
            logf_("SETTLEPIC %s after %.2fs (quiet %.1fs, nonblack=%ld)\n", ok ? "settled" : "TIMEOUT(still changing)", took + 0.1, quiet, nb);
            char lab[200];
            snprintf(lab, sizeof lab, "line %d keyshot %s -> shot %s", lineno, a1, a2);
            screenshot(a2, lab);
        }
        else if (!strcmp(cmd, "shot")) {
            if (!picture_name_ok(a1)) { logf_("bad picture name\n"); continue; }
            char lab[200];
            snprintf(lab, sizeof lab, "line %d shot %s", lineno, a1);
            screenshot(a1, lab);
        }
        else if (!strcmp(cmd, "pic")) {
            char lab[200];
            snprintf(lab, sizeof lab, "line %d pic %s", lineno, a1);
            pic_check(lab, compose());
        }
        else if (!strcmp(cmd, "state")) print_state("script");
        else if (!strcmp(cmd, "settle")) {
            double quiet = atof(a1) / 1000.0, mx = atof(a2) / 1000.0, st = now_s();
            long c0 = g_change_count;
            g_last_change = now_s();
            while (now_s() - st < mx && !g_deadline_hit) {
                run_for(0.05);
                if (now_s() - g_last_change >= quiet) break;
            }
            logf_("settled after %.2fs (%ld overlay changes)\n", now_s() - st, g_change_count - c0);
        }
        else if (!strcmp(cmd, "settlepic")) {
            double quiet = atof(a1) / 1000.0, mx = n >= 3 ? atof(a2) / 1000.0 : 15.0;
            long minpx = n >= 4 ? atol(a3) : 0;
            double took; long nb;
            int ok = settle_pic(quiet, mx, minpx, &took, &nb);
            logf_("SETTLEPIC %s after %.2fs (quiet %.1fs, minpx %ld, nonblack=%ld)\n",
                  ok ? "settled" : "TIMEOUT", took, quiet, minpx, nb);
        }
        else if (!strcmp(cmd, "until")) {
            g_wait_ev = event_code(a1);
            if (g_wait_ev < 0) { logf_("unknown event %s\n", a1); continue; }
            double mx;
            if (n >= 4) { g_wait_param = atoi(a2); mx = atof(a3) / 1000.0; }
            else { g_wait_param = -1; mx = atof(a2) / 1000.0; }
            g_wait_hit = 0;
            double st = now_s();
            while (!g_wait_hit && now_s() - st < mx && !g_deadline_hit) run_for(0.02);
            logf_("until %s%s%s: %s after %.2fs\n", a1, n >= 4 ? " " : "", n >= 4 ? a2 : "",
                  g_wait_hit ? "HIT" : "TIMEOUT", now_s() - st);
            g_wait_ev = -1;
        }
        else if (!strcmp(cmd, "speed")) { g_speed = atof(a1); reset_anchor(); }
        else if (!strcmp(cmd, "title")) logf_("bd_play_title(%s) -> %d\n", a1, bd_play_title(bd, atoi(a1)));
        else if (!strcmp(cmd, "menu")) logf_("bd_menu_call -> %d\n", bd_menu_call(bd, -1));
        else if (!strcmp(cmd, "quit")) break;
        else logf_("unknown command %s\n", cmd);
    }
    fclose(sf);
    print_state("end");
    logf_("bytes read ok=%ld broken_units=%ld (suppressed log lines %ld) virtual_opens=%ld wall=%.1fs\n",
          g_bytes_total, g_broken_units, g_suppressed, g_vopens, now_s() - g_t0);
    bd_close(bd);
    logf_("closed\n");
    return 0;
}
