/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* C-ABI bridge between Swift `LiposShell.swift` and Rust `lipos-ios`. */
#ifndef LIPOS_IOS_H
#define LIPOS_IOS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LiposIosApp LiposIosApp;

typedef struct LiposIosCallbacks {
    void *user_data;
    /* Called once when Lipos drops the last reference to user_data (including background wakers). */
    void (*release_user_data)(void *user_data);
    void (*set_clipboard_utf8)(void *user_data, const uint8_t *ptr, size_t len);
    size_t (*get_clipboard_utf8)(void *user_data, uint8_t *out_buf, size_t cap);
    void (*update_ime)(
        void *user_data,
        bool visible,
        int32_t keyboard_type,
        int32_t return_key,
        bool autocorrect,
        bool secure,
        float x,
        float y,
        float w,
        float h,
        uint64_t field_id
    );
    void (*haptic)(void *user_data, int32_t kind);
    bool (*open_url_utf8)(void *user_data, const uint8_t *ptr, size_t len);
    void (*request_frame)(void *user_data);
} LiposIosCallbacks;

/* Implemented by the app crate via `lipos_ios::export_main!(build_ui)`. */
LiposIosApp *lipos_ios_app_create(LiposIosCallbacks callbacks);

bool lipos_ios_attach_view(
    LiposIosApp *app,
    void *ui_view,
    uint32_t width_px,
    uint32_t height_px,
    float scale
);
void lipos_ios_resize(LiposIosApp *app, uint32_t width_px, uint32_t height_px, float scale);
void lipos_ios_detach_view(LiposIosApp *app);

/* phase: 0 = Resumed, 1 = Suspended, 2 = MemoryWarning */
void lipos_ios_lifecycle(LiposIosApp *app, int32_t phase);

void lipos_ios_insets(
    LiposIosApp *app,
    float safe_top,
    float safe_right,
    float safe_bottom,
    float safe_left,
    float keyboard_bottom
);

/* phase: 0 = Begin, 1 = Move, 2 = End, 3 = Cancel */
void lipos_ios_touch(LiposIosApp *app, int32_t phase, uint64_t finger_id, float x_px, float y_px);

void lipos_ios_ime_preedit(
    LiposIosApp *app,
    const uint8_t *utf8,
    size_t len,
    int32_t cursor_start,
    int32_t cursor_end
);
void lipos_ios_ime_commit(LiposIosApp *app, const uint8_t *utf8, size_t len);
void lipos_ios_ime_backspace(LiposIosApp *app);
void lipos_ios_ime_delete_surrounding(LiposIosApp *app, size_t before_bytes, size_t after_bytes);

void lipos_ios_appearance(
    LiposIosApp *app,
    bool dark,
    uint32_t tint_rgba,
    bool high_contrast,
    bool reduced_motion,
    float text_scale
);

void lipos_ios_register_font(LiposIosApp *app, const uint8_t *bytes, size_t len);
bool lipos_ios_back_requested(LiposIosApp *app);

/* Returns next deadline in ms: -2 = close requested (smoke done), -1 = idle (pause CADisplayLink), 0 = next vsync, >0 = timer ms. */
int32_t lipos_ios_tick(LiposIosApp *app);
void lipos_ios_destroy(LiposIosApp *app);

#ifdef __cplusplus
}
#endif

#endif /* LIPOS_IOS_H */
