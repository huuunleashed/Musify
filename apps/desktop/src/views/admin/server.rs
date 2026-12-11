//! Máy chủ (`apps/web/src/features/admin/Server.tsx`): the rule on who may listen, what the
//! audio side is doing, and how the machine is. The last two are asked again every few
//! seconds while this tab shows (`admin::poll`).

use rune::{Color, El, GridTrack, LineCap, Shape, canvas, col, el, row, text};

use super::XXL;
use super::ui::{Glyph, detail, figure, glyph, meter, placeholder, section, sm, switch, xs};
use crate::account::model::{format_count, format_when};
use crate::admin::model::{self, Audio, Condition, Health};
use crate::admin::{self, Tab};
use crate::app::State;
use crate::theme::Theme;

pub fn server(s: &State, width: f32) -> El {
    col()
        .key("admin-server")
        .w_full()
        .gap(64.0)
        .child(rules(s))
        .child(audio(s, width))
        .child(machine(s, width))
}

/// `Rules`: switches that change how the server treats everyone.
fn rules(s: &State) -> El {
    let t = &s.theme;
    let query = &s.admin.settings;
    let body =
        if let Some(error) = &query.error {
            crate::ui::error_notice(
                "admin-rules-error",
                "Không đọc được quy định",
                error,
                t,
                |s: &mut State| admin::retry(s, Tab::Server),
            )
        } else if let Some(saved) = query.data {
            // What was asked shows at once, before the server has answered.
            let on = s.admin.forms.saving.unwrap_or(saved);
            el().key("admin-rules-body").w_full().max_w(576.0).child(switch(
            t,
            "admin-listen-requires-account",
            "Cần đăng nhập để nghe nhạc",
            Some(
                "Khách vẫn xem và tìm được nhạc, nhưng phải đăng nhập mới phát được. Máy chủ \
                 kiểm tra từng lần phát.",
            ),
            on,
            move |s: &mut State| admin::save_rule(s, !on),
        ))
        } else {
            placeholder(t, 56.0, 16.0)
        };
    section(t, "admin-rules", "Quy định", body)
}

/// The grid the figures sit in (`sm:grid-cols-2 2xl:grid-cols-4`, 2.5rem apart).
fn figures_grid(width: f32, items: Vec<El>) -> El {
    let cols = if width >= XXL { 4 } else { 2 };
    el().w_full()
        .grid_columns(&vec![GridTrack::new(0.0, 1.0); cols])
        .gaps(40.0, 40.0)
        .children(items)
}

/// `Audio`: the cache on disk, what is downloading, and the downloader.
fn audio(s: &State, width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.audio;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-audio-error",
            "Không đọc được số liệu âm thanh",
            error,
            t,
            |s: &mut State| admin::retry(s, Tab::Server),
        );
    }
    let Some(data) = &query.data else {
        return placeholder(t, 160.0, 24.0);
    };
    section(t, "admin-audio", "Âm thanh", audio_figures(t, data, width))
}

fn audio_figures(t: &Theme, data: &Audio, width: f32) -> El {
    let share = if data.max_bytes > 0.0 {
        data.bytes / data.max_bytes * 100.0
    } else {
        0.0
    };
    let tool_value = if data.yt_dlp_found {
        data.yt_dlp_version
            .clone()
            .unwrap_or_else(|| "Có".to_owned())
    } else {
        "Chưa cài".to_owned()
    };
    let tool_detail = if data.yt_dlp_found {
        data.yt_dlp_path.clone().unwrap_or_default()
    } else {
        "Thiếu nó, đa số bài chỉ phát được phút đầu.".to_owned()
    };
    figures_grid(
        width,
        vec![
            col()
                .child(figure(
                    t,
                    "Bộ đệm trên đĩa",
                    &model::format_bytes(data.bytes),
                    Some(detail(
                        t,
                        format!(
                            "{} bài · giới hạn {}",
                            format_count(data.tracks),
                            model::format_bytes(data.max_bytes)
                        ),
                    )),
                ))
                .child(el().w_full().mt(12.0).child(meter(t, share, t.accent))),
            figure(
                t,
                "Đang tải",
                &format_count(data.downloading),
                Some(detail(t, "Bài đang được lấy từ YouTube")),
            ),
            figure(
                t,
                "yt-dlp",
                &tool_value,
                Some(detail(t, tool_detail).wrap_anywhere()),
            ),
            figure(
                t,
                "Đã chạy",
                &model::format_uptime(data.uptime_seconds),
                Some(detail(t, format!("Dữ liệu ở {}", data.data_dir)).wrap_anywhere()),
            ),
        ],
    )
}

/// `Machine`: how the host is.
fn machine(s: &State, width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.health;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-health-error",
            "Không đọc được tình trạng máy chủ",
            error,
            t,
            |s: &mut State| admin::retry(s, Tab::Server),
        );
    }
    let Some(health) = &query.data else {
        return placeholder(t, 256.0, 24.0);
    };
    section(
        t,
        "admin-machine",
        "Máy chủ",
        machine_body(t, health, width),
    )
}

fn machine_body(t: &Theme, health: &Health, width: f32) -> El {
    let (glyph_of, tone) = match health.status {
        Condition::Healthy => (Glyph::CircleCheck, t.accent),
        Condition::Warning => (Glyph::TriangleAlert, t.warn),
        Condition::Critical => (Glyph::OctagonAlert, t.danger),
    };
    let mut out = col().w_full().child(
        row()
            .key("admin-health-status")
            .role("status")
            .label(health.status.label())
            .w_full()
            .gaps(8.0, 12.0)
            .flex_wrap()
            .center_y()
            .child(glyph(glyph_of, 24.0, tone))
            .child(
                text(health.status.label())
                    .font(super::ui::base_semibold())
                    .color(t.text),
            )
            .child(
                text(format!("Đo lúc {}", format_when(health.collected_at)))
                    .font(sm())
                    .color(t.text3),
            ),
    );
    if !health.warnings.is_empty() {
        let mut list = col().w_full().mt(12.0).gap(4.0);
        for warning in &health.warnings {
            list = list.child(text(warning.clone()).font(sm()).color(t.warn).wrap());
        }
        out = out.child(list);
    }

    let percent = |v: f64| format!("{}%", v.round() as i64);
    let cpu: Vec<f64> = health.history.iter().map(|p| p.0).collect();
    let ram: Vec<f64> = health.history.iter().map(|p| p.1).collect();
    let mut items = vec![
        with_trace(
            figure(
                t,
                "CPU",
                &percent(health.cpu_percent),
                Some(detail(
                    t,
                    format!(
                        "{} nhân · {}",
                        health.cpu_cores,
                        if health.cpu_model.is_empty() {
                            "không rõ loại"
                        } else {
                            &health.cpu_model
                        }
                    ),
                )),
            ),
            &cpu,
            "CPU trong năm phút qua",
            t.accent,
        ),
        with_trace(
            figure(
                t,
                "Bộ nhớ",
                &percent(health.memory_percent),
                Some(detail(
                    t,
                    format!(
                        "{} / {}",
                        model::format_bytes(health.memory_used),
                        model::format_bytes(health.memory_total)
                    ),
                )),
            ),
            &ram,
            "Bộ nhớ trong năm phút qua",
            t.accent,
        ),
    ];
    for disk in &health.disks {
        let tone = if disk.used_percent >= 85.0 {
            t.warn
        } else {
            t.accent
        };
        items.push(
            col()
                .child(figure(
                    t,
                    "Ổ đĩa",
                    &percent(disk.used_percent),
                    Some(detail(
                        t,
                        format!(
                            "{} / {}",
                            model::format_bytes(disk.used_bytes),
                            model::format_bytes(disk.total_bytes)
                        ),
                    )),
                ))
                .child(
                    el().w_full()
                        .mt(12.0)
                        .child(meter(t, disk.used_percent, tone)),
                )
                .child(
                    text(disk.mount.clone())
                        .font(xs())
                        .color(t.text3)
                        .truncate()
                        .mt(8.0),
                ),
        );
    }
    items.push(figure(
        t,
        "Đã chạy",
        &model::format_uptime(health.process_uptime_sec),
        Some(detail(
            t,
            format!(
                "Máy bật {} · {}",
                model::format_uptime(health.host_uptime_sec),
                health.host_runtime
            ),
        )),
    ));
    if let Some(degrees) = health.temperature_c {
        items.push(figure(
            t,
            "Nhiệt độ",
            &format!("{}°C", degrees.round() as i64),
            None,
        ));
    }
    items.push(figure(
        t,
        "Bộ nhớ tiến trình",
        &model::format_bytes(health.rss_bytes),
        Some(detail(
            t,
            format!("Trễ hẹn giờ {} ms", health.scheduler_lag_ms.round() as i64),
        )),
    ));
    if let Some(rooms) = &health.rooms {
        items.push(figure(
            t,
            "Phòng nghe chung",
            &format_count(rooms.total),
            Some(detail(
                t,
                format!(
                    "{} công khai · {} người đang nghe",
                    format_count(rooms.public),
                    format_count(rooms.listeners)
                ),
            )),
        ));
    }
    out.child(el().w_full().mt(32.0).child(figures_grid(width, items)))
}

/// A figure with the last five minutes of it drawn under (`Trace`): a line over a faint area,
/// stretched to the width the figure has.
fn with_trace(figure: El, values: &[f64], label: &str, tone: Color) -> El {
    let mut out = col().child(figure);
    if let Some((line, area)) = model::trace_paths(values) {
        out = out.child(
            canvas(
                Shape::new()
                    .view_box(240.0, 48.0)
                    .fill_svg(&area, Color { a: 0.12, ..tone })
                    .stroke_svg(&line, 2.0, LineCap::Round, tone),
            )
            .role("img")
            .label(label.to_owned())
            .w_full()
            .h(48.0)
            .mt(12.0),
        );
    }
    out
}
