/* 墨见的平台薄壳：GTK3 窗口 + WebKitGTK 页面 + 打印/右键菜单/拖拽/按键。
 *
 * 这里不做任何业务逻辑，也绝不回调 Rattle：GTK 信号处理函数只把事件推进队列，
 * Rattle 主循环调用 shim_wait_event 取走事件后再调用本文件里的动作函数。
 */

#include "gtk_shim.h"

#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <webkit2/webkit2.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define QUEUE_CAP 64

static int gtk_ready = 0;
static GtkWidget *window = NULL;
static GtkWidget *webview = NULL;
static GtkWidget *print_menu = NULL;
static int quitting = 0;
static int allow_next_navigation = 0;

/* 最近一次非最大化时的几何，供最大化关闭时落盘。 */
static double normal_w = 0.0, normal_h = 0.0, normal_x = 0.0, normal_y = 0.0;
static int has_normal_pos = 0;

/* 当前文档的目录监视器：只监听打开的那一个文件，文件保存/原子替换/删除时入队 RELOAD。 */
static GFileMonitor *watch_monitor = NULL;
static char *watch_path = NULL;
static guint reload_timer = 0;

static MojEvent queue[QUEUE_CAP];
static int q_head = 0;
static int q_tail = 0;
static int q_count = 0;

static int debug_enabled(void) {
    static int cached = -1;
    if (cached < 0) {
        const char *v = getenv("MOJIAN_DEBUG");
        cached = (v != NULL && v[0] != '\0' && strcmp(v, "0") != 0) ? 1 : 0;
    }
    return cached;
}

static void push_event(int32_t tag, const char *path) {
    if (q_count >= QUEUE_CAP) {
        if (debug_enabled()) fprintf(stderr, "[shim] event queue full, drop tag=%d\n", (int)tag);
        return;
    }
    MojEvent *e = &queue[q_tail];
    e->tag = tag;
    e->path_len = 0;
    if (path != NULL) {
        size_t len = strlen(path);
        if (len > MOJ_EVENT_PATH_CAP - 1) len = MOJ_EVENT_PATH_CAP - 1;
        memcpy(e->path, path, len);
        e->path[len] = '\0';
        e->path_len = (int32_t)len;
    }
    q_tail = (q_tail + 1) % QUEUE_CAP;
    q_count++;
    if (debug_enabled()) fprintf(stderr, "[shim] push tag=%d path=%s\n", (int)tag, path ? path : "");
}

static int pop_event(MojEvent *out) {
    if (q_count <= 0) return 0;
    *out = queue[q_head];
    queue[q_head].tag = MOJ_EVENT_NONE;
    queue[q_head].path_len = 0;
    q_head = (q_head + 1) % QUEUE_CAP;
    q_count--;
    return 1;
}

/* ---------- GTK 信号处理：只入队 ---------- */

static gboolean on_configure_event(GtkWidget *widget, GdkEvent *event, gpointer user_data) {
    (void)event; (void)user_data;
    if (window == NULL || gtk_window_is_maximized(GTK_WINDOW(window))) return FALSE;
    gint w = 0, h = 0;
    gtk_window_get_size(GTK_WINDOW(widget), &w, &h);
    normal_w = (double)w;
    normal_h = (double)h;
    GdkDisplay *display = gdk_display_get_default();
    if (display != NULL && GDK_IS_X11_DISPLAY(display)) {
        gint x = 0, y = 0;
        gtk_window_get_position(GTK_WINDOW(widget), &x, &y);
        normal_x = (double)x;
        normal_y = (double)y;
        has_normal_pos = 1;
    }
    return FALSE;
}

static gboolean on_delete_event(GtkWidget *widget, GdkEvent *event, gpointer user_data) {
    (void)widget; (void)event; (void)user_data;
    push_event(MOJ_EVENT_CLOSE, NULL);
    return TRUE; /* 由 Rattle 保存状态后再调 shim_quit */
}

static gboolean on_key_press(GtkWidget *widget, GdkEventKey *event, gpointer user_data) {
    (void)widget; (void)user_data;
    guint mods = event->state & gtk_accelerator_get_default_mod_mask();
    if ((mods & (GDK_CONTROL_MASK | GDK_META_MASK)) != 0 &&
        (event->keyval == GDK_KEY_p || event->keyval == GDK_KEY_P)) {
        push_event(MOJ_EVENT_PRINT, NULL);
        return TRUE;
    }
    return FALSE;
}

static void on_print_activate(GtkMenuItem *item, gpointer user_data) {
    (void)item; (void)user_data;
    if (debug_enabled()) fprintf(stderr, "[shim] menu print activate\n");
    push_event(MOJ_EVENT_PRINT, NULL);
}

static void ensure_print_menu(void) {
    if (print_menu != NULL) return;
    print_menu = gtk_menu_new();
    GtkWidget *item = gtk_menu_item_new_with_label("打印");
    g_signal_connect(item, "activate", G_CALLBACK(on_print_activate), NULL);
    gtk_menu_shell_append(GTK_MENU_SHELL(print_menu), item);
    gtk_widget_show_all(print_menu);
}

static gboolean on_context_menu(WebKitWebView *view, WebKitContextMenu *menu,
                                GdkEvent *event, WebKitHitTestResult *hit, gpointer user_data) {
    (void)view; (void)menu; (void)hit; (void)user_data;
    if (debug_enabled()) fprintf(stderr, "[shim] context-menu signal\n");
    ensure_print_menu();
    gtk_menu_popup_at_pointer(GTK_MENU(print_menu), event);
    return TRUE; /* 不要 WebKit 默认菜单 */
}

static gboolean on_decide_policy(WebKitWebView *view, WebKitPolicyDecision *decision,
                                 WebKitPolicyDecisionType type, gpointer user_data) {
    (void)view; (void)user_data;
    if (type == WEBKIT_POLICY_DECISION_TYPE_NAVIGATION_ACTION ||
        type == WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION) {
        if (allow_next_navigation) {
            allow_next_navigation = 0;
            if (debug_enabled()) fprintf(stderr, "[shim] allow navigation decision %d\n", (int)type);
            webkit_policy_decision_use(decision);
            return TRUE;
        }
        if (debug_enabled()) fprintf(stderr, "[shim] ignore navigation decision %d\n", (int)type);
        webkit_policy_decision_ignore(decision);
        return TRUE;
    }
    return FALSE;
}

static void on_load_changed(WebKitWebView *view, WebKitLoadEvent event, gpointer user_data) {
    (void)view; (void)user_data;
    if (debug_enabled()) fprintf(stderr, "[shim] load event %d\n", (int)event);
}

/* ---------- 拖拽 ---------- */

enum {
    TARGET_URI_LIST = 0,
    TARGET_TEXT_UTF8 = 1,
    TARGET_TEXT = 2,
};

static const GtkTargetEntry drop_targets[] = {
    {"text/uri-list", 0, TARGET_URI_LIST},
    {"text/plain;charset=utf-8", 0, TARGET_TEXT_UTF8},
    {"text/plain", 0, TARGET_TEXT},
};

static void extract_dropped_path(GtkSelectionData *data, gint info) {
    if (info == TARGET_URI_LIST) {
        gchar **uris = gtk_selection_data_get_uris(data);
        if (uris != NULL) {
            if (uris[0] != NULL) {
                gchar *filename = g_filename_from_uri(uris[0], NULL, NULL);
                if (filename != NULL) {
                    push_event(MOJ_EVENT_OPEN_PATH, filename);
                    g_free(filename);
                } else if (debug_enabled()) {
                    fprintf(stderr, "[shim] drop uri not local: %s\n", uris[0]);
                }
            }
            g_strfreev(uris);
            return;
        }
    }
    const guchar *raw = gtk_selection_data_get_data(data);
    gint len = gtk_selection_data_get_length(data);
    if (raw != NULL && len > 0) {
        char *text = g_strndup((const char *)raw, (gsize)len);
        g_strstrip(text);
        if (text[0] != '\0') {
            if (g_str_has_prefix(text, "file://")) {
                gchar *filename = g_filename_from_uri(text, NULL, NULL);
                if (filename != NULL) {
                    push_event(MOJ_EVENT_OPEN_PATH, filename);
                    g_free(filename);
                }
            } else if (text[0] == '/' || g_file_test(text, G_FILE_TEST_EXISTS)) {
                /* 纯文本只有像本地路径（绝对路径或确实存在的文件）才打开 */
                push_event(MOJ_EVENT_OPEN_PATH, text);
            } else if (debug_enabled()) {
                fprintf(stderr, "[shim] drop text ignored: %s\n", text);
            }
        }
        g_free(text);
    }
}

static void on_drag_data_received(GtkWidget *widget, GdkDragContext *context, gint x, gint y,
                                  GtkSelectionData *data, guint info, guint time, gpointer user_data) {
    (void)widget; (void)x; (void)y; (void)user_data;
    if (debug_enabled()) fprintf(stderr, "[shim] drag-data-received info=%u\n", info);
    extract_dropped_path(data, (gint)info);
    gtk_drag_finish(context, TRUE, FALSE, time);
}

/* 让 WebView 内部不要自己处理文件拖入（避免导航到本地文件）。 */
static void disable_webview_drag_handling(void) {
    /* WebKitGTK 的 WebView 若收到 uri-list 拖放会尝试加载该文件，decide-policy 已拦截导航；
       这里再在 WebView 上注册我们自己的拖放目标，信号处理顺序上用户处理器先于类处理器。 */
    gtk_drag_dest_set(webview, GTK_DEST_DEFAULT_ALL, drop_targets,
                      (gint)G_N_ELEMENTS(drop_targets), GDK_ACTION_COPY);
    g_signal_connect(webview, "drag-data-received", G_CALLBACK(on_drag_data_received), NULL);
    gtk_drag_dest_set(window, GTK_DEST_DEFAULT_ALL, drop_targets,
                      (gint)G_N_ELEMENTS(drop_targets), GDK_ACTION_COPY);
    g_signal_connect(window, "drag-data-received", G_CALLBACK(on_drag_data_received), NULL);
}

/* ---------- 对外接口 ---------- */

/* ---------- 当前文件监视 ---------- */

static gboolean on_reload_timeout(gpointer user_data) {
    (void)user_data;
    reload_timer = 0;
    push_event(MOJ_EVENT_RELOAD, NULL);
    return G_SOURCE_REMOVE;
}

static void schedule_reload(void) {
    /* 编辑器一次保存常触发多个事件，80ms 去抖合并成一次重新加载 */
    if (reload_timer != 0) g_source_remove(reload_timer);
    reload_timer = g_timeout_add(80, on_reload_timeout, NULL);
}

static void cancel_reload_timer(void) {
    if (reload_timer != 0) {
        g_source_remove(reload_timer);
        reload_timer = 0;
    }
}

static void on_watched_file_event(GFileMonitor *monitor, GFile *file, GFile *other,
                                  GFileMonitorEvent event_type, gpointer user_data) {
    (void)monitor; (void)user_data;
    if (watch_path == NULL) return;
    if (event_type != G_FILE_MONITOR_EVENT_CHANGED &&
        event_type != G_FILE_MONITOR_EVENT_CHANGES_DONE_HINT &&
        event_type != G_FILE_MONITOR_EVENT_CREATED &&
        event_type != G_FILE_MONITOR_EVENT_DELETED &&
        event_type != G_FILE_MONITOR_EVENT_MOVED_IN &&
        event_type != G_FILE_MONITOR_EVENT_MOVED_OUT &&
        event_type != G_FILE_MONITOR_EVENT_RENAMED) {
        return;
    }
    int hit = 0;
    if (file != NULL) {
        gchar *p = g_file_get_path(file);
        if (p != NULL) {
            if (strcmp(p, watch_path) == 0) hit = 1;
            g_free(p);
        }
    }
    if (!hit && other != NULL) {
        gchar *p = g_file_get_path(other);
        if (p != NULL) {
            if (strcmp(p, watch_path) == 0) hit = 1;
            g_free(p);
        }
    }
    if (hit) {
        if (debug_enabled()) fprintf(stderr, "[shim] watched file event=%d\n", (int)event_type);
        schedule_reload();
    }
}

static void clear_watcher(void) {
    cancel_reload_timer();
    if (watch_monitor != NULL) {
        g_file_monitor_cancel(watch_monitor);
        g_object_unref(watch_monitor);
        watch_monitor = NULL;
    }
    g_free(watch_path);
    watch_path = NULL;
}

void shim_watch_file(const char *path, size_t len) {
    clear_watcher();
    if (path == NULL || len == 0) return;
    char *target = g_strndup(path, len);
    GFile *file = g_file_new_for_path(target);
    GFile *parent = g_file_get_parent(file);
    if (parent != NULL) {
        GError *error = NULL;
        GFileMonitor *mon = g_file_monitor_directory(parent, G_FILE_MONITOR_WATCH_MOVES, NULL, &error);
        if (mon != NULL) {
            watch_path = target;
            target = NULL;
            watch_monitor = mon;
            g_signal_connect(mon, "changed", G_CALLBACK(on_watched_file_event), NULL);
            if (debug_enabled()) fprintf(stderr, "[shim] watching %s\n", watch_path);
        } else {
            if (error != NULL) g_error_free(error);
        }
        g_object_unref(parent);
    }
    g_object_unref(file);
    g_free(target);
}

int32_t shim_init(void) {
    if (gtk_ready) return 0;
    if (!gtk_init_check(NULL, NULL)) {
        fprintf(stderr, "[shim] gtk_init_check failed: no display\n");
        return 1;
    }
    gtk_ready = 1;
    return 0;
}

void shim_create_window(double w, double h, int32_t has_pos, double x, double y, int32_t maximized) {
    if (!gtk_ready) return;
    gtk_window_set_default_icon_name("mojian");
    window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(window), "墨见");
    gtk_window_set_default_size(GTK_WINDOW(window), (gint)w, (gint)h);
    gtk_widget_set_size_request(window, 480, 320);
    if (has_pos) gtk_window_move(GTK_WINDOW(window), (gint)x, (gint)y);
    normal_w = w;
    normal_h = h;
    normal_x = x;
    normal_y = y;
    has_normal_pos = has_pos ? 1 : 0;

    webview = webkit_web_view_new();
    WebKitSettings *settings = webkit_web_view_get_settings(WEBKIT_WEB_VIEW(webview));
    webkit_settings_set_enable_developer_extras(settings, FALSE);
    /* 正文以 file:// 目录为 base 加载，放行本地图片文件。 */
    webkit_settings_set_allow_file_access_from_file_urls(settings, TRUE);
    gtk_container_add(GTK_CONTAINER(window), webview);

    g_signal_connect(window, "delete-event", G_CALLBACK(on_delete_event), NULL);
    g_signal_connect(window, "configure-event", G_CALLBACK(on_configure_event), NULL);
    g_signal_connect(window, "key-press-event", G_CALLBACK(on_key_press), NULL);
    g_signal_connect(webview, "context-menu", G_CALLBACK(on_context_menu), NULL);
    g_signal_connect(webview, "decide-policy", G_CALLBACK(on_decide_policy), NULL);
    g_signal_connect(webview, "load-changed", G_CALLBACK(on_load_changed), NULL);
    disable_webview_drag_handling();

    if (maximized) gtk_window_maximize(GTK_WINDOW(window));
    gtk_widget_show_all(window);
    gtk_widget_grab_focus(webview);
}

void shim_show_window(void) {
    if (window != NULL) {
        gtk_widget_show_all(window);
        gtk_window_present(GTK_WINDOW(window));
    }
}

int32_t shim_wait_event(MojEvent *out) {
    if (out != NULL) {
        out->tag = MOJ_EVENT_NONE;
        out->path_len = 0;
    }
    if (!gtk_ready || out == NULL) return 0;
    for (;;) {
        if (pop_event(out)) return 1;
        if (quitting) return 0;
        gtk_main_iteration_do(TRUE);
    }
}

void shim_set_title(const char *title, size_t len) {
    if (window == NULL) return;
    char *text = g_strndup(title, (gsize)len);
    gtk_window_set_title(GTK_WINDOW(window), text);
    g_free(text);
}

void shim_load_html(const char *html, size_t html_len, const char *base_uri, size_t base_len) {
    if (webview == NULL) return;
    char *content = g_strndup(html, (gsize)html_len);
    char *base = g_strndup(base_uri, (gsize)base_len);
    const char *base_arg = base[0] != '\0' ? base : NULL;
    if (debug_enabled()) fprintf(stderr, "[shim] load_html %zu bytes base=%s\n", html_len, base_arg ? base_arg : "(null)");
    allow_next_navigation = 1;
    webkit_web_view_load_html(WEBKIT_WEB_VIEW(webview), content, base_arg);
    g_free(content);
    g_free(base);
}

void shim_print_dialog(void) {
    if (webview == NULL) return;
    if (debug_enabled()) fprintf(stderr, "[shim] print dialog\n");
    WebKitPrintOperation *op = webkit_print_operation_new(WEBKIT_WEB_VIEW(webview));
    webkit_print_operation_run_dialog(op, window != NULL ? GTK_WINDOW(window) : NULL);
    g_object_unref(op);
}

void shim_get_window_state(MojWindowState *out) {
    if (out == NULL) return;
    memset(out, 0, sizeof(*out));
    if (window == NULL) return;
    gint w = 0, h = 0;
    gtk_window_get_size(GTK_WINDOW(window), &w, &h);
    out->width = (double)w;
    out->height = (double)h;
    gint x = 0, y = 0;
    gtk_window_get_position(GTK_WINDOW(window), &x, &y);
    out->x = (double)x;
    out->y = (double)y;
    out->maximized = gtk_window_is_maximized(GTK_WINDOW(window)) ? 1 : 0;
    GdkDisplay *display = gdk_display_get_default();
    out->has_position = (display != NULL && GDK_IS_X11_DISPLAY(display)) ? 1 : 0;
    out->delta_width = 0.0;
    out->delta_height = 0.0;
    out->normal_width = normal_w;
    out->normal_height = normal_h;
    out->normal_x = normal_x;
    out->normal_y = normal_y;
    if (out->maximized && has_normal_pos) out->has_position = 1;
    else if (out->maximized) out->has_position = 0;
    if (debug_enabled()) {
        fprintf(stderr, "[shim] state w=%g h=%g x=%g y=%g max=%d has_pos=%d normal=%gx%g@%g,%g\n",
                out->width, out->height, out->x, out->y, (int)out->maximized, (int)out->has_position,
                out->normal_width, out->normal_height, out->normal_x, out->normal_y);
    }
}

void shim_set_window_size(double w, double h) {
    if (window == NULL) return;
    if (debug_enabled()) fprintf(stderr, "[shim] set_window_size %gx%g\n", w, h);
    gtk_window_resize(GTK_WINDOW(window), (gint)w, (gint)h);
}

int32_t shim_screen_count(void) {
    GdkDisplay *display = gdk_display_get_default();
    if (display == NULL) return 0;
    return (int32_t)gdk_display_get_n_monitors(display);
}

int32_t shim_screen_geometry(int32_t index, double *x, double *y, double *w, double *h) {
    GdkDisplay *display = gdk_display_get_default();
    if (display == NULL || index < 0 || index >= (int32_t)gdk_display_get_n_monitors(display)) return 0;
    GdkMonitor *monitor = gdk_display_get_monitor(display, (int)index);
    if (monitor == NULL) return 0;
    GdkRectangle rect;
    gdk_monitor_get_geometry(monitor, &rect);
    int scale = gdk_monitor_get_scale_factor(monitor);
    if (scale <= 0) scale = 1;
    if (x != NULL) *x = (double)rect.x / (double)scale;
    if (y != NULL) *y = (double)rect.y / (double)scale;
    if (w != NULL) *w = (double)rect.width / (double)scale;
    if (h != NULL) *h = (double)rect.height / (double)scale;
    return 1;
}

static gboolean on_tick(gpointer data) {
    (void)data;
    push_event(MOJ_EVENT_TICK, NULL);
    return G_SOURCE_REMOVE;
}

void shim_schedule_tick(int32_t ms) {
    if (!gtk_ready) return;
    if (debug_enabled()) fprintf(stderr, "[shim] schedule_tick %d ms\n", (int)ms);
    g_timeout_add((guint)(ms > 0 ? ms : 1), on_tick, NULL);
}

void shim_quit(void) {
    quitting = 1;
    if (print_menu != NULL) {
        gtk_widget_destroy(print_menu);
        print_menu = NULL;
    }
    if (window != NULL) {
        gtk_widget_destroy(window);
        window = NULL;
        webview = NULL;
    }
}