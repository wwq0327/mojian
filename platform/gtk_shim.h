#ifndef MOJIAN_GTK_SHIM_H
#define MOJIAN_GTK_SHIM_H

#include <stddef.h>
#include <stdint.h>

/* 事件标签：C 壳只把 GTK 信号塞进队列，由 Rattle 主循环取出处理。 */
enum MojEventTag {
    MOJ_EVENT_NONE = 0,
    MOJ_EVENT_OPEN_PATH = 1,
    MOJ_EVENT_PRINT = 2,
    MOJ_EVENT_CLOSE = 3,
    MOJ_EVENT_TICK = 4,
    MOJ_EVENT_RELOAD = 5,
};

#define MOJ_EVENT_PATH_CAP 4096

typedef struct MojEvent {
    int32_t tag;
    int32_t path_len; /* 仅 OPEN_PATH 非 0；UTF-8 字节数 */
    unsigned char path[MOJ_EVENT_PATH_CAP]; /* 内联缓冲，不需要释放 */
} MojEvent;

typedef struct MojWindowState {
    double width;
    double height;
    double x;
    double y;
    int32_t maximized;
    int32_t has_position; /* 0/1：当前会话能否恢复位置（X11 为 1，Wayland 为 0） */
    double delta_width;
    double delta_height;
    /* 最近一次非最大化时的尺寸与位置：最大化状态下关闭时用它保存 */
    double normal_width;
    double normal_height;
    double normal_x;
    double normal_y;
} MojWindowState;

/* 返回 0 成功，1 无可用显示（不会弹错误框）。 */
int32_t shim_init(void);

void shim_create_window(double w, double h, int32_t has_pos, double x, double y, int32_t maximized);
void shim_show_window(void);

/* 阻塞到有事件入队；返回 1 并写入 out，退出时返回 0。 */
int32_t shim_wait_event(MojEvent *out);

void shim_set_title(const char *title, size_t len);
void shim_load_html(const char *html, size_t html_len, const char *base_uri, size_t base_len);
void shim_print_dialog(void);

void shim_get_window_state(MojWindowState *out);
void shim_set_window_size(double w, double h);

int32_t shim_screen_count(void);
int32_t shim_screen_geometry(int32_t index, double *x, double *y, double *w, double *h);

void shim_schedule_tick(int32_t ms);
void shim_quit(void);

/* 监听当前文档（传空路径则取消监听）；文件变化后入队 MOJ_EVENT_RELOAD。 */
void shim_watch_file(const char *path, size_t len);

#endif