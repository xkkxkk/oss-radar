#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
/// 解码常见 HTML 实体
fn decode_entities(s: &str) -> String {
    let mut o = s
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&times;", "×")
        .replace("&amp;", "&");
    // 去掉残留的数字实体
    if o.contains("&#") {
        let mut out = String::new();
        let ch: Vec<char> = o.chars().collect();
        let mut i = 0;
        while i < ch.len() {
            if ch[i] == '&' && i + 1 < ch.len() && ch[i + 1] == '#' {
                if let Some(end) = ch[i..].iter().position(|c| *c == ';') {
                    let body: String = ch[i + 2..i + end].iter().collect();
                    let num = body.trim_start_matches('x').trim_start_matches('X');
                    let radix = if body.starts_with('x') || body.starts_with('X') { 16 } else { 10 };
                    if let Ok(v) = u32::from_str_radix(num, radix) {
                        if let Some(c) = char::from_u32(v) {
                            out.push(c);
                            i = i + end + 1;
                            continue;
                        }
                    }
                }
            }
            out.push(ch[i]);
            i += 1;
        }
        o = out;
    }
    o
}

/// 判断从 `<` 开始的是不是一个 HTML 标签（仅限已知标签名，避免把 `<name` 这类普通文本吞掉）
fn is_html_tag(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i + 1;
    if j < chars.len() && chars[j] == '/' {
        j += 1;
    }
    if j >= chars.len() || !chars[j].is_ascii_alphabetic() {
        return None;
    }
    let mut k = j;
    while k < chars.len() && chars[k].is_ascii_alphanumeric() {
        k += 1;
    }
    let name: String = chars[j..k].iter().collect::<String>().to_ascii_lowercase();
    const KNOWN: &[&str] = &[
        "a", "abbr", "b", "br", "code", "div", "em", "details", "summary", "h1", "h2", "h3", "h4",
        "h5", "h6", "hr", "i", "img", "ins", "kbd", "li", "mark", "ol", "ul", "p", "picture",
        "source", "span", "strong", "sub", "sup", "table", "tbody", "td", "th", "thead", "tr",
        "u", "video", "audio", "svg", "center", "font", "blockquote", "pre",
    ];
    if !KNOWN.contains(&name.as_str()) {
        return None;
    }
    let mut k = k;
    while k < chars.len() && k - i < 600 {
        if chars[k] == '>' {
            return Some(k - i + 1);
        }
        if chars[k] == '\n' {
            return None;
        }
        k += 1;
    }
    None
}

/// 从一段文本里提取第一个媒体链接（图片/视频）
fn first_url(s: &str) -> Option<(String, String)> {
    let ch: Vec<char> = s.chars().collect();
    // src="..." 或 href="..."
    for key in ["src=\"", "src='", "href=\"", "href='"] {
        if let Some(p) = ch.windows(key.len()).position(|w| w.iter().collect::<String>() == key) {
            let q = key.chars().last().unwrap();
            let start = p + key.len();
            let mut end = start;
            while end < ch.len() && ch[end] != q {
                end += 1;
            }
            if end > start {
                return Some((ch[start..end].iter().collect(), q.to_string()));
            }
        }
    }
    None
}

fn is_video_url(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    l.ends_with(".mp4") || l.ends_with(".webm") || l.ends_with(".mov") || l.ends_with(".m4v") || l.ends_with(".gifv") || l.contains("player.") || l.contains("youtube.com/embed") || l.contains("bilibili.com/player")
}

/// 视频占位块（桌面端不内嵌播放器，显示可点击的链接）
fn video_block(ui: &mut egui::Ui, url: &str) {
    let r = egui::Frame::new()
        .fill(egui::Color32::from_rgb(0x0c, 0x11, 0x1b))
        .stroke(egui::Stroke::new(1.0, c_line()))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // 播放三角
                let (rr, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                let p = ui.painter();
                p.circle_filled(rr.center(), 14.0, rgba(c_accent(), 40));
                let c = rr.center();
                p.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(c.x - 4.0, c.y - 7.0),
                        egui::pos2(c.x + 7.0, c.y),
                        egui::pos2(c.x - 4.0, c.y + 7.0),
                    ],
                    c_accent(),
                    egui::Stroke::NONE,
                ));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("视频（点击用浏览器打开）").size(12.5).strong().color(c_text()),
                    );
                    let short = if url.len() > 60 { format!("{}…", &url[..60]) } else { url.to_string() };
                    ui.label(egui::RichText::new(short).size(11.0).color(c_dim()));
                });
            });
        })
        .response;
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        let _ = ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

/// 表格渲染：连续 `|` 行收集为块，用 Grid 分列
fn md_table(ui: &mut egui::Ui, rows: &[String]) {
    let parse = |l: &str| -> Vec<String> {
        let t = l.trim().trim_start_matches('|').trim_end_matches('|');
        t.split('|').map(|c| strip_inline(c.trim())).collect()
    };
    let header = parse(&rows[0]);
    let ncol = header.len();
    if ncol == 0 {
        return;
    }
    let body: Vec<Vec<String>> = rows[1..]
        .iter()
        .filter(|r| {
            // 跳过分隔行 |---|---|
            let t = r.trim().trim_start_matches('|').trim_end_matches('|');
            !(t.chars().all(|c| c == '-' || c == ':' || c == '|' || c == ' ') && t.contains('-'))
        })
        .map(|r| parse(r))
        .collect();
    // 网页 .readme table：collapse 边框，th 有底色；egui Grid 不画格线，用每格 Frame 描边模拟
    let cell = |ui: &mut egui::Ui, txt: &str, head: bool| {
        egui::Frame::new()
            .fill(if head { egui::Color32::from_rgb(0x1e, 0x28, 0x3a) } else { egui::Color32::TRANSPARENT })
            .stroke(egui::Stroke::new(1.0, c_line_soft()))
            .inner_margin(egui::Margin::symmetric(11, 6))
            .show(ui, |ui| {
                ui.set_height(20.0);
                if head {
                    ui.label(egui::RichText::new(txt.to_string()).size(12.5).strong().color(egui::Color32::WHITE));
                } else {
                    // 表格单元格不折行，整表按最宽内容分配列宽
                    let job = build_layout_job(&inline_spans(txt), 12.5, egui::Color32::from_rgb(0xc8, 0xd5, 0xe8));
                    ui.add(egui::Label::new(job));
                }
            });
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        egui::Grid::new(egui::Id::new("md_table"))
            .num_columns(ncol)
            .spacing(egui::vec2(0.0, 0.0))
            .show(ui, |ui| {
                for c in &header {
                    cell(ui, c, true);
                }
                ui.end_row();
                for row in &body {
                    for i in 0..ncol {
                        cell(ui, row.get(i).map(|s| s.as_str()).unwrap_or(""), false);
                    }
                    ui.end_row();
                }
            });
    });
    ui.add_space(8.0);
}

/// 极简 Markdown → 控件渲染
fn md_view(ui: &mut egui::Ui, text: &str) {
    let mut in_code = false;
    let mut code = String::new();
    let mut table_rows: Vec<String> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut idx = 0;
    while idx < lines.len() {
        let raw = lines[idx];
        let line = raw.trim_end();
        let t = line.trim_start();

        // 表格块：把连续 | 行合并处理
        if !in_code && t.starts_with('|') {
            table_rows.clear();
            while idx < lines.len() && lines[idx].trim_start().starts_with('|') {
                table_rows.push(lines[idx].to_string());
                idx += 1;
            }
            if table_rows.len() >= 2 {
                md_table(ui, &table_rows);
                ui.add_space(6.0);
            }
            continue;
        }

        if t.starts_with("```") || t.starts_with("~~~") {
            if in_code {
                code_block(ui, &code);
                code.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            idx += 1;
            continue;
        }
        if in_code {
            code.push_str(line);
            code.push('\n');
            idx += 1;
            continue;
        }

        // 视频：<video src=...> 或 .mp4/.webm 链接（<picture><source> 是图片，排除）
        if t.contains("<video") || (t.contains("<source") && !t.contains("<picture") && !t.contains("<img")) {
            if let Some((u, _)) = first_url(t) {
                if is_video_url(&u) {
                    video_block(ui, &u);
                }
                idx += 1;
                continue;
            }
        }
        if t.starts_with("[") && (t.contains(".mp4") || t.contains(".webm") || t.contains(".mov") || t.contains(".gifv")) {
            if let Some((u, _)) = first_url(&t.replace('(', "src=\"").replace(')', "\"")) {
                if is_video_url(&u) {
                    video_block(ui, &u);
                    idx += 1;
                    continue;
                }
            }
        }
        // 图片 / 徽章行：整行都是图，跳过
        let only_img = t.starts_with("<img")
            || t.starts_with("<a ")
            || t.starts_with("<p align")
            || t.starts_with("<div")
            || t.starts_with("<picture")
            || (t.starts_with("[![") && t.trim_end().ends_with(')'));
        if only_img {
            idx += 1;
            continue;
        }
        // 分隔线
        if t.len() >= 3
            && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
        {
            ui.add_space(4.0);
            dashed_line(ui);
            ui.add_space(4.0);
            idx += 1;
            continue;
        }
        // 标题：网页 .readme h1/h2 带底边线，h3/h4 不带
        if t.starts_with('#') {
            let lvl = t.chars().take_while(|c| *c == '#').count();
            let body = t[lvl..].trim();
            if !strip_inline(body).is_empty() {
                let size = match lvl { 1 => 20.0, 2 => 17.0, 3 => 15.0, _ => 13.5 };
                ui.add_space(if lvl <= 2 { 18.0 } else { 14.0 });
                let job = build_layout_job(&inline_spans(body), size, egui::Color32::WHITE);
                ui.add(egui::Label::new(job).wrap());
                if lvl <= 2 {
                    ui.add_space(6.0);
                    let y = ui.cursor().top();
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        y,
                        egui::Stroke::new(1.0, c_line_soft()),
                    );
                }
                ui.add_space(6.0);
            }
            idx += 1;
            continue;
        }
        // 引用：网页 .readme blockquote（左 3px 竖线，muted 文字）
        if t.starts_with('>') {
            let body = t.trim_start_matches('>').trim();
            if strip_inline(body).is_empty() {
                ui.add_space(4.0);
            } else {
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin { left: 14, right: 0, top: 2, bottom: 2 })
                    .show(ui, |ui| {
                        let r = ui.available_rect_before_wrap();
                        ui.painter().vline(r.left() - 11.0, r.y_range(), egui::Stroke::new(3.0, c_line()));
                        inline_label(ui, body, 13.5, c_muted());
                    });
            }
            idx += 1;
            continue;
        }
        // 有序 / 无序列表
        let bullet = if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
            Some("·".to_string())
        } else {
            let d: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !d.is_empty() && t[d.len()..].starts_with(". ") {
                Some(format!("{}.", d))
            } else {
                None
            }
        };
        if let Some(b) = bullet {
            let body = if b == "·" { t[2..].trim() } else { t[b.len() + 1..].trim() };
            if !strip_inline(body).is_empty() {
                egui::Frame::new()
                    .inner_margin(egui::Margin { left: 10, right: 0, top: 1, bottom: 1 })
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(egui::RichText::new(&b).size(13.0).color(c_muted()));
                            inline_label(ui, body, 13.5, egui::Color32::from_rgb(0xc8, 0xd5, 0xe8));
                        });
                    });
            }
            idx += 1;
            continue;
        }
        // 空行
        if t.is_empty() {
            ui.add_space(6.0);
            idx += 1;
            continue;
        }
        // 普通段落
        if !strip_inline(t).is_empty() {
            inline_label(ui, t, 13.5, egui::Color32::from_rgb(0xc8, 0xd5, 0xe8));
            ui.add_space(4.0);
        }
        idx += 1;
    }
    if in_code && !code.trim().is_empty() {
        code_block(ui, &code);
    }
}

fn code_block(ui: &mut egui::Ui, code: &str) {
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(0x08, 0x0c, 0x13))
        .stroke(egui::Stroke::new(1.0, c_line_soft()))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(code.trim_end())
                        .monospace()
                        .size(12.0)
                        .color(egui::Color32::from_rgb(0xc3, 0xd3, 0xea)),
                )
                .wrap(),
            );
        });
}

/// 单行 Markdown → 纯文本
fn strip_inline(s: &str) -> String {
    inline_spans(s).into_iter().map(|(t, _)| t).collect()
}

/// 单行 Markdown → (文本, 是否行内代码) 片段；去掉链接只留文字、去掉 HTML 标签、去掉强调符
fn inline_spans(s: &str) -> Vec<(String, bool)> {
    let s = decode_entities(s);
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut plain = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    macro_rules! flush {
        () => {
            if !plain.is_empty() {
                out.push((std::mem::take(&mut plain), false));
            }
        };
    }
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            plain.push(chars[i + 1]);
            i += 2;
            continue;
        }
        // 图片：丢掉
        if chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[' {
            if let Some(close) = find_seq(&chars, i, "](") {
                if let Some(end) = chars[close..].iter().position(|c| *c == ')') {
                    i = close + end + 1;
                    continue;
                }
            }
        }
        // 链接：保留文字
        if chars[i] == '[' {
            if let Some(close) = find_seq(&chars, i, "](") {
                if let Some(end) = chars[close..].iter().position(|c| *c == ')') {
                    for c in &chars[i + 1..close] {
                        plain.push(*c);
                    }
                    i = close + end + 1;
                    continue;
                }
            }
        }
        // HTML 标签
        if chars[i] == '<' {
            if let Some(len) = is_html_tag(&chars, i) {
                i += len;
                continue;
            }
        }
        // 行内代码
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|c| *c == '`') {
                flush!();
                let code: String = chars[i + 1..i + 1 + end].iter().collect();
                out.push((code, true));
                i = i + 1 + end + 1;
                continue;
            }
        }
        if chars[i] == '*' || chars[i] == '_' {
            i += 1;
            continue;
        }
        plain.push(chars[i]);
        i += 1;
    }
    flush!();
    out.retain(|(t, _)| !t.is_empty());
    out
}

/// 用 inline_spans 渲染一段行内文本（code 片段带底色）
fn inline_label(ui: &mut egui::Ui, s: &str, size: f32, color: egui::Color32) {
    let spans = inline_spans(s);
    if spans.is_empty() {
        return;
    }
    let job = build_layout_job(&spans, size, color);
    ui.add(egui::Label::new(job).wrap());
}

fn build_layout_job(spans: &[(String, bool)], size: f32, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (t, is_code) in spans {
        let mut fmt = egui::TextFormat {
            font_id: if *is_code { egui::FontId::monospace(size - 1.0) } else { egui::FontId::proportional(size) },
            color: if *is_code { egui::Color32::from_rgb(0xa9, 0xc6, 0xff) } else { color },
            background: if *is_code { rgba(c_accent(), 33) } else { egui::Color32::TRANSPARENT },
            ..Default::default()
        };
        job.append(t, 0.0, fmt);
    }
    job
}


fn find_seq(chars: &[char], from: usize, pat: &str) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    let mut i = from;
    while i + p.len() <= chars.len() {
        if chars[i..i + p.len()] == p[..] {
            return Some(i);
        }
        i += 1;
    }
    None
}

mod net;
mod store;

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use eframe::egui;
use net::{Filters, Platform, Preview, Repo, SortKey};

// ---------------- 配色：对齐网页版 CSS 变量 ----------------
fn c_bg() -> egui::Color32 {
    egui::Color32::from_rgb(0x08, 0x0b, 0x11)
}
fn c_panel() -> egui::Color32 {
    egui::Color32::from_rgb(0x11, 0x17, 0x25)
}
fn c_panel2() -> egui::Color32 {
    egui::Color32::from_rgb(0x16, 0x1e, 0x2e)
}
fn c_card() -> egui::Color32 {
    egui::Color32::from_rgb(0x14, 0x1b, 0x2a)
}
fn c_card_hover() -> egui::Color32 {
    egui::Color32::from_rgb(0x1c, 0x26, 0x3a)
}
fn c_input() -> egui::Color32 {
    egui::Color32::from_rgb(0x0c, 0x11, 0x1b)
}
fn c_line() -> egui::Color32 {
    egui::Color32::from_rgb(0x23, 0x2d, 0x42)
}
fn c_line_soft() -> egui::Color32 {
    egui::Color32::from_rgb(0x1b, 0x24, 0x34)
}
fn c_text() -> egui::Color32 {
    egui::Color32::from_rgb(0xe8, 0xee, 0xfb)
}
fn c_muted() -> egui::Color32 {
    egui::Color32::from_rgb(0x8a, 0x99, 0xb3)
}
fn c_dim() -> egui::Color32 {
    egui::Color32::from_rgb(0x65, 0x75, 0x8f)
}
fn c_accent() -> egui::Color32 {
    egui::Color32::from_rgb(0x63, 0x92, 0xff)
}
fn c_accent2() -> egui::Color32 {
    egui::Color32::from_rgb(0x35, 0xd6, 0xa4)
}
fn c_gh() -> egui::Color32 {
    egui::Color32::from_rgb(0x7f, 0xa6, 0xff)
}
fn c_gt() -> egui::Color32 {
    egui::Color32::from_rgb(0xe0, 0x5a, 0x5f)
}
fn c_star() -> egui::Color32 {
    egui::Color32::from_rgb(0xf6, 0xc4, 0x53)
}
fn c_danger() -> egui::Color32 {
    egui::Color32::from_rgb(0xff, 0x6b, 0x6b)
}
fn rgba(c: egui::Color32, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

// ---------------- 消息 ----------------
enum MsgKind {
    Gh(Result<Vec<Repo>, String>),
    Gt(Result<Vec<Repo>, String>),
    Prev(Result<Preview, String>),
    Verify(Platform, Result<String, String>),
}

struct Msg {
    id: u64,
    kind: MsgKind,
}

fn open_url(u: &str) {
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", u])
        .spawn();
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // 网页版用 "Microsoft YaHei"，桌面端用同一款字体，字形与排版最接近
    let cands = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyh.ttf",
        "C:\\Windows\\Fonts\\Deng.ttf",
        "C:\\Windows\\Fonts\\simhei.ttf",
    ];
    for c in cands {
        if let Ok(bytes) = std::fs::read(c) {
            fonts.font_data.insert(
                "cjk".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push("cjk".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(c_text());
    v.panel_fill = c_bg();
    v.window_fill = c_panel();
    v.extreme_bg_color = c_input();
    v.faint_bg_color = c_panel2();
    v.window_stroke = egui::Stroke::new(1.0, c_line());
    v.widgets.noninteractive.bg_fill = c_panel();
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, c_line_soft());
    v.widgets.inactive.bg_fill = c_panel2();
    v.widgets.inactive.weak_bg_fill = c_panel2();
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, c_line());
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(0x22, 0x2c, 0x42);
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(0x22, 0x2c, 0x42);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, rgba(c_accent(), 140));
    v.widgets.active.bg_fill = rgba(c_accent(), 60);
    v.widgets.active.weak_bg_fill = rgba(c_accent(), 60);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, rgba(c_accent(), 180));
    v.widgets.open.bg_fill = c_panel2();
    v.widgets.open.weak_bg_fill = c_panel2();
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0, c_text());
    v.selection.bg_fill = rgba(c_accent(), 90);
    v.selection.stroke = egui::Stroke::new(1.0, c_accent());
    v.hyperlink_color = c_accent();
    // 弹窗标题栏取 widgets.open.weak_bg_fill；活动时用它，非活动时透明露底色
    v.widgets.open.weak_bg_fill = c_panel2();
    v.widgets.open.bg_fill = c_panel2();
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0, c_text());
    ctx.set_visuals(v.clone());
    // eframe 会按系统深浅色切主题，浅色主题那份也要刷成同一套配色
    ctx.set_style_of(egui::Theme::Light, {
        let mut s = (*ctx.style_of(egui::Theme::Light)).clone();
        s.visuals = v.clone();
        s
    });
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        if let Some(f) = s.text_styles.get_mut(&egui::TextStyle::Heading) {
            f.size = 14.0;
        }
        if let Some(f) = s.text_styles.get_mut(&egui::TextStyle::Button) {
            f.size = 13.0;
        }
    });
}

// ---------------- 通用小组件 ----------------
fn brand(ui: &mut egui::Ui) {
    let w = 34.0 + 11.0 + 168.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 40.0), egui::Sense::hover());
    let logo = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 17.0),
        egui::vec2(34.0, 34.0),
    );
    let p = ui.painter();
    // 底：蓝；右上叠一层青绿，近似网页的渐变方块
    p.rect_filled(logo, egui::CornerRadius::same(9), c_accent());
    let hi = egui::Rect::from_center_size(
        egui::pos2(logo.right() - 9.0, logo.top() + 9.0),
        egui::vec2(18.0, 18.0),
    );
    p.rect_filled(hi, egui::CornerRadius::same(6), rgba(c_accent2(), 80));
    p.text(
        logo.center(),
        egui::Align2::CENTER_CENTER,
        "O",
        egui::FontId::proportional(18.0),
        egui::Color32::from_rgb(0x06, 0x12, 0x1a),
    );
    let x = logo.right() + 11.0;
    p.text(
        egui::pos2(x, rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        "开源项目雷达",
        egui::FontId::proportional(15.0),
        c_text(),
    );
    p.text(
        egui::pos2(x, rect.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        "一键同搜 GitHub + Gitee",
        egui::FontId::proportional(11.0),
        c_dim(),
    );
}

fn search_icon(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(15.0, 15.0), egui::Sense::hover());
    let p = ui.painter();
    let c = rgba(c_text(), 130);
    p.circle_stroke(
        egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
        4.6,
        egui::Stroke::new(1.5, c),
    );
    p.line_segment(
        [
            egui::pos2(rect.left() + 9.4, rect.top() + 9.4),
            egui::pos2(rect.left() + 13.5, rect.top() + 13.5),
        ],
        egui::Stroke::new(1.5, c),
    );
}

/// 主按钮：网页 .btn-primary 的渐变近似
fn btn_primary(ui: &mut egui::Ui, text: &str, h: f32) -> egui::Response {
    let b = egui::Button::new(
        egui::RichText::new(text)
            .size(13.5)
            .color(egui::Color32::WHITE)
            .strong(),
    )
    .fill(egui::Color32::from_rgb(0x4d, 0x7f, 0xff))
    .corner_radius(egui::CornerRadius::same(9))
    .min_size(egui::vec2(0.0, h));
    ui.add(b)
}

/// 次级按钮：网页 .btn
fn btn(ui: &mut egui::Ui, text: &str, h: f32) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(13.0).color(c_muted()))
            .fill(c_panel2())
            .stroke(egui::Stroke::new(1.0, c_line()))
            .corner_radius(egui::CornerRadius::same(9))
            .min_size(egui::vec2(0.0, h)),
    )
}

fn btn_sm(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(11.5).color(c_muted()))
            .fill(egui::Color32::from_rgb(0x0c, 0x11, 0x1b))
            .stroke(egui::Stroke::new(1.0, c_line()))
            .corner_radius(egui::CornerRadius::same(7))
            .min_size(egui::vec2(0.0, 26.0)),
    )
}

/// 平台徽标：网页 .pf-badge.gh / .gt
fn pf_badge(ui: &mut egui::Ui, p: Platform) {
    let (bg, fg, bd) = match p {
        Platform::GitHub => (rgba(c_accent(), 41), c_gh(), rgba(c_accent(), 90)),
        Platform::Gitee => (
            rgba(egui::Color32::from_rgb(0xc7, 0x1d, 0x23), 51),
            egui::Color32::from_rgb(0xff, 0xc0, 0xc2),
            rgba(c_gt(), 115),
        ),
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(egui::Stroke::new(1.0, bd))
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(p.label()).size(10.0).strong().color(fg));
        });
}

/// 状态小标签：网页 .badge(.hot/.arch/.gvp)
fn badge(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    egui::Frame::new()
        .fill(rgba(color, 26))
        .stroke(egui::Stroke::new(1.0, rgba(color, 100)))
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(10.5).color(color));
        });
}

/// 提示条：网页 .tip / .tip.warn / .tip.ok
fn tip(ui: &mut egui::Ui, text: &str, color: egui::Color32, strong: bool) {
    egui::Frame::new()
        .fill(rgba(color, 18))
        .stroke(egui::Stroke::new(1.0, rgba(color, 55)))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(13, 9))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .size(12.0)
                        .color(if strong { color } else { c_muted() }),
                )
                .wrap(),
            );
        });
}

fn dashed_line(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 13.0), egui::Sense::hover());
    let y = rect.center().y;
    let mut x = rect.left();
    while x < rect.right() {
        let e = (x + 4.0).min(rect.right());
        ui.painter().line_segment(
            [egui::pos2(x, y), egui::pos2(e, y)],
            egui::Stroke::new(1.0, c_line_soft()),
        );
        x += 9.0;
    }
}

fn lang_color(lang: &str) -> egui::Color32 {
    match lang.to_lowercase().as_str() {
        "rust" => egui::Color32::from_rgb(0xde, 0xa5, 0x84),
        "python" => egui::Color32::from_rgb(0x35, 0x72, 0xa5),
        "javascript" => egui::Color32::from_rgb(0xf1, 0xe0, 0x5a),
        "typescript" => egui::Color32::from_rgb(0x31, 0x78, 0xc6),
        "go" => egui::Color32::from_rgb(0x00, 0xad, 0xd8),
        "java" => egui::Color32::from_rgb(0xb0, 0x72, 0x19),
        "c++" => egui::Color32::from_rgb(0xf3, 0x4b, 0x7d),
        "c#" => egui::Color32::from_rgb(0x17, 0x8b, 0x00),
        "c" => egui::Color32::from_rgb(0x55, 0x55, 0x55),
        "vue" => egui::Color32::from_rgb(0x41, 0xb8, 0x83),
        "php" => egui::Color32::from_rgb(0x4f, 0x5d, 0x95),
        "swift" => egui::Color32::from_rgb(0xf0, 0x51, 0x38),
        "kotlin" => egui::Color32::from_rgb(0xa9, 0x7b, 0xff),
        "dart" => egui::Color32::from_rgb(0x00, 0xb4, 0xab),
        "shell" => egui::Color32::from_rgb(0x89, 0xe0, 0x51),
        "html" => egui::Color32::from_rgb(0xe3, 0x4c, 0x26),
        "css" => egui::Color32::from_rgb(0x56, 0x3d, 0x7c),
        _ => c_dim(),
    }
}

fn truncate(s: &str, n: usize) -> String {
    let s = s.replace(['\n', '\r'], " ");
    if s.chars().count() <= n {
        s
    } else {
        let mut o: String = s.chars().take(n).collect();
        o.push('…');
        o
    }
}

// ---------------- 应用 ----------------
struct App {
    q: String,
    f: Filters,
    items: Vec<Repo>,
    pending: (bool, bool),
    errs: Vec<(Platform, String)>,
    tab: Option<Platform>,
    sel: Option<(Platform, String)>,
    preview: Option<Result<Preview, String>>,
    preview_loading: bool,
    search_id: u64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    tokens: store::Tokens,
    draft: store::Tokens,
    show_token: bool,
    settings_open: bool,
    help_open: bool,
    verify_res: (Option<Result<String, String>>, Option<Result<String, String>>),
    verifying: (bool, bool),
    toast: Option<(String, f64)>,
    scroll_top: bool,
    page: u32,
    more_left: Option<u8>,
    has_more: (bool, bool),
    shot: Option<String>,
    shot_help: bool,
    shot_frames: u32,
    shot_live: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);
        let first = store::is_first_run();
        store::ensure_salt();
        let (tx, rx) = channel();
        let tokens = store::load_tokens();
        let mut app = Self {
            q: String::new(),
            f: Filters::default(),
            items: Vec::new(),
            pending: (false, false),
            errs: Vec::new(),
            tab: None,
            sel: None,
            preview: None,
            preview_loading: false,
            search_id: 0,
            tx,
            rx,
            draft: tokens.clone(),
            tokens,
            show_token: false,
            settings_open: false,
            help_open: first,
            verify_res: (None, None),
            verifying: (false, false),
            toast: None,
            scroll_top: false,
            page: 1,
            more_left: None,
            has_more: (false, false),
            shot: None,
            shot_help: false,
            shot_frames: 0,
            shot_live: false,
        };
        if let Some(p) = store::load_prefs() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&p) {
                app.q = v.get("q").and_then(|x| x.as_str()).unwrap_or("").to_string();
                app.f.lang = v
                    .get("lang")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                app.f.min_stars = v.get("stars").and_then(|x| x.as_u64()).unwrap_or(10_000);
                app.f.topic = v
                    .get("topic")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                app.f.per_page = v.get("pp").and_then(|x| x.as_u64()).unwrap_or(30) as u32;
                app.f.days = v.get("days").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                app.f.sort = match v.get("sort").and_then(|x| x.as_str()).unwrap_or("s") {
                    "f" => SortKey::Forks,
                    "u" => SortKey::Updated,
                    _ => SortKey::Stars,
                };
            }
        }
        app
    }

    fn save_prefs(&self) {
        let j = serde_json::json!({
            "q": self.q,
            "lang": self.f.lang,
            "topic": self.f.topic,
            "stars": self.f.min_stars,
            "days": self.f.days,
            "pp": self.f.per_page,
            "sort": match self.f.sort { SortKey::Stars => "s", SortKey::Forks => "f", SortKey::Updated => "u" },
        });
        store::save_prefs(&j.to_string());
    }

    fn toast(&mut self, ctx: &egui::Context, msg: impl Into<String>) {
        self.toast = Some((msg.into(), ctx.input(|i| i.time)));
    }

    fn start_search(&mut self, ctx: &egui::Context) {
        let kw = self.q.trim().to_string();
        if kw.is_empty() {
            self.toast(ctx, "先输入关键词");
            return;
        }
        self.save_prefs();
        self.search_id += 1;
        let id = self.search_id;
        self.items.clear();
        self.errs.clear();
        self.sel = None;
        self.preview = None;
        self.preview_loading = false;
        self.tab = None;
        self.pending = (true, true);
        self.more_left = None;
        self.page = 1;
        self.has_more = (true, true);
        self.scroll_top = true;

        let f = self.f.clone();
        let f2 = f.clone();
        let gh = self.tokens.github.clone();
        let gt = self.tokens.gitee.clone();
        let tx1 = self.tx.clone();
        let tx2 = self.tx.clone();
        let kw1 = kw.clone();
        std::thread::spawn(move || {
            let r = net::gh_search(&kw1, &f, &gh, 1);
            let _ = tx1.send(Msg {
                id,
                kind: MsgKind::Gh(r),
            });
        });
        std::thread::spawn(move || {
            let r = net::gt_search(&kw, &f2, &gt, 1);
            let _ = tx2.send(Msg {
                id,
                kind: MsgKind::Gt(r),
            });
        });
    }

    fn load_more(&mut self, _ctx: &egui::Context) {
        if self.more_left.is_some() || self.q.trim().is_empty() {
            return;
        }
        self.page += 1;
        self.more_left = Some(2);
        let id = self.search_id;
        let kw = self.q.trim().to_string();
        let f = self.f.clone();
        let f2 = f.clone();
        let gh = self.tokens.github.clone();
        let gt = self.tokens.gitee.clone();
        let tx1 = self.tx.clone();
        let tx2 = self.tx.clone();
        let kw1 = kw.clone();
        let page = self.page;
        std::thread::spawn(move || {
            let r = net::gh_search(&kw1, &f, &gh, page);
            let _ = tx1.send(Msg {
                id,
                kind: MsgKind::Gh(r),
            });
        });
        std::thread::spawn(move || {
            let r = net::gt_search(&kw, &f2, &gt, page);
            let _ = tx2.send(Msg {
                id,
                kind: MsgKind::Gt(r),
            });
        });
    }

    fn open_preview(&mut self, p: Platform, full: String) {
        self.sel = Some((p, full.clone()));
        self.preview = None;
        self.preview_loading = true;
        let id = self.search_id;
        let tx = self.tx.clone();
        let tok = match p {
            Platform::GitHub => self.tokens.github.clone(),
            Platform::Gitee => self.tokens.gitee.clone(),
        };
        std::thread::spawn(move || {
            let r = net::fetch_preview(p, &full, &tok);
            let _ = tx.send(Msg {
                id,
                kind: MsgKind::Prev(r),
            });
        });
    }

    fn sort_items(&mut self) {
        match self.f.sort {
            SortKey::Stars => self.items.sort_by(|a, b| b.stars.cmp(&a.stars)),
            SortKey::Forks => self.items.sort_by(|a, b| b.forks.cmp(&a.forks)),
            SortKey::Updated => self.items.sort_by(|a, b| b.pushed.cmp(&a.pushed)),
        }
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m.kind {
                MsgKind::Verify(p, r) => match p {
                    Platform::GitHub => {
                        self.verify_res.0 = Some(r);
                        self.verifying.0 = false;
                    }
                    Platform::Gitee => {
                        self.verify_res.1 = Some(r);
                        self.verifying.1 = false;
                    }
                },
                _ if m.id != self.search_id => {}
                MsgKind::Gh(r) => {
                    self.pending.0 = false;
                    self.has_more.0 = matches!(&r, Ok(v) if v.len() as u32 >= self.f.per_page);
                    self.tick_more();
                    match r {
                        Ok(mut v) => {
                            self.items.append(&mut v);
                            self.sort_items();
                        }
                        Err(e) => self.errs.push((Platform::GitHub, e)),
                    }
                }
                MsgKind::Gt(r) => {
                    self.pending.1 = false;
                    self.has_more.1 = matches!(&r, Ok(v) if v.len() as u32 >= self.f.per_page);
                    self.tick_more();
                    match r {
                        Ok(mut v) => {
                            self.items.append(&mut v);
                            self.sort_items();
                        }
                        Err(e) => self.errs.push((Platform::Gitee, e)),
                    }
                }
                MsgKind::Prev(r) => {
                    self.preview_loading = false;
                    self.preview = Some(r);
                }
            }
            ctx.request_repaint();
        }
    }

    fn tick_more(&mut self) {
        if let Some(n) = self.more_left {
            self.more_left = if n <= 1 { None } else { Some(n - 1) };
        }
    }

    fn filtered(&self) -> Vec<Repo> {
        self.items
            .iter()
            .filter(|r| match self.tab {
                Some(p) => r.platform == p,
                None => true,
            })
            .cloned()
            .collect()
    }

    fn count(&self, p: Platform) -> usize {
        self.items.iter().filter(|r| r.platform == p).count()
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain(&ctx);
        if self.pending.0 || self.pending.1 || self.preview_loading {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        // 自检截图
        if let Some(p) = self.shot.clone() {
            // --shot-live：等真实预览加载完再截
            if self.shot_live && (self.preview_loading || self.preview.is_none()) {
                ctx.request_repaint_after(Duration::from_millis(150));
            } else {
            self.shot_frames += 1;
            if self.shot_frames == 4 {
                ctx.request_screenshot(move |img| {
                    let _ = write_bmp(std::path::Path::new(&p), &img);
                });
                ctx.request_repaint_after(Duration::from_millis(200));
            } else if self.shot_frames > 4 {
                if std::path::Path::new(&p).exists() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            }
        }

        // 网页 body 背景光晕：左上蓝 / 右上绿，用 Mesh 顶点色做径向渐变
        {
            let r = ui.max_rect();
            let p = ui.painter();
            p.rect_filled(r, 0.0, c_bg());
            let mut mesh = egui::Mesh::default();
            let ring = 10;
            for (cx, cy, rx, ry, col) in [
                (r.left() + r.width() * 0.12, r.top() - r.height() * 0.08, 450.0, 210.0, c_accent()),
                (r.left() + r.width() * 0.92, r.top(), 380.0, 190.0, c_accent2()),
            ] {
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(egui::pos2(cx, cy), rgba(col, 36));
                for i in 0..=ring {
                    let a = i as f32 / ring as f32 * std::f32::consts::TAU;
                    mesh.colored_vertex(
                        egui::pos2(cx + a.cos() * rx, cy + a.sin() * ry),
                        rgba(col, 0),
                    );
                }
                for i in 0..ring {
                    mesh.add_triangle(base, base + 1 + i as u32, base + 2 + i as u32);
                }
            }
            p.add(egui::Shape::mesh(mesh));
        }

        self.top_bar(ui);
        self.filter_bar(ui);
        self.results_panel(ui);
        self.drawer(&ctx);
        if self.settings_open {
            self.settings_window(&ctx);
        }
        if self.help_open {
            help_window(&ctx, &mut self.help_open);
        }
        self.toast_view(&ctx);
    }
}

impl App {
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("head")
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(8, 11, 17, 214))
                    .inner_margin(egui::Margin::symmetric(22, 11)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    brand(ui);
                    ui.add_space(16.0);
                    // 右侧三个按钮固定宽度，搜索框吃掉剩余宽度，不会再溢出
                    const BW1: f32 = 100.0; // 同搜两边
                    const BW2: f32 = 96.0; // 令牌设置
                    const BW3: f32 = 38.0; // ?
                    let right_w: f32 = 8.0 + BW1 + 6.0 + BW2 + BW3 + 30.0;
                    let w = (ui.available_width() - right_w).max(240.0);
                    let fr = egui::Frame::new()
                        .fill(c_panel())
                        .stroke(egui::Stroke::new(1.0, c_line()))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 0))
                        .show(ui, |ui| {
                            ui.set_width(w);
                            ui.set_height(38.0);
                            let mut te = None;
                            ui.horizontal_centered(|ui| {
                                search_icon(ui);
                                ui.add_space(2.0);
                                te = Some(ui.add(
                                    egui::TextEdit::singleline(&mut self.q)
                                        .frame(egui::Frame::NONE)
                                        .hint_text(
                                            "输入一个关键词，同时搜 GitHub 和 Gitee（也可粘贴 owner/repo 直达）",
                                        )
                                        .desired_width(f32::INFINITY),
                                ));
                            });
                            te
                        });
                    let enter = fr.inner.map(|r| r.lost_focus()).unwrap_or(false)
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !self.q.trim().is_empty();
                    ui.add_space(8.0);
                    let b1 = egui::Button::new(
                        egui::RichText::new("同搜两边")
                            .size(13.5)
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(egui::Color32::from_rgb(0x4d, 0x7f, 0xff))
                    .corner_radius(egui::CornerRadius::same(9))
                    .min_size(egui::vec2(BW1, 38.0));
                    if ui.add(b1).clicked() || enter {
                        self.start_search(&ctx_of(ui));
                    }
                    ui.add_space(6.0);
                    let b2 = egui::Button::new(egui::RichText::new("令牌设置").size(13.0).color(c_muted()))
                        .fill(c_panel2())
                        .stroke(egui::Stroke::new(1.0, c_line()))
                        .corner_radius(egui::CornerRadius::same(9))
                        .min_size(egui::vec2(BW2, 38.0));
                    let sb = ui.add(b2);
                    if sb.clicked() {
                        self.draft = self.tokens.clone();
                        self.verify_res = (None, None);
                        self.settings_open = true;
                    }
                    sb.on_hover_text("一个面板里同时设置 GitHub 和 Gitee 的令牌");
                    let h = ui.add(
                        egui::Button::new(egui::RichText::new("?").size(13.0).strong())
                            .fill(c_panel2())
                            .stroke(egui::Stroke::new(1.0, c_line()))
                            .corner_radius(egui::CornerRadius::same(19))
                            .min_size(egui::vec2(BW3, 38.0)),
                    );
                    if h.clicked() {
                        self.help_open = true;
                    }
                    h.on_hover_text("使用说明与注意事项");
                });
            });
    }

    fn filter_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("filters")
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(22, 0)),
            )
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(c_panel2())
                    .stroke(egui::Stroke::new(1.0, c_line_soft()))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(egui::Margin::symmetric(16, 13))
                    .show(ui, |ui| {
                        ui.spacing_mut().interact_size.y = 34.0;
                        let avail = ui.available_width();
                        let gap = 12.0;
                        let w = ((avail - gap * 5.0) / 6.0).max(104.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            field(ui, "编程语言", w, |ui| {
                                ui.add_sized(
                                    [w, 34.0],
                                    egui::TextEdit::singleline(&mut self.f.lang)
                                        .hint_text("不限，如 Rust")
                                        .text_color(c_text())
                                        .frame(input_frame())
                                        .margin(egui::Margin::symmetric(10, 7)),
                                );
                            });
                            field(ui, "Topic 标签", w, |ui| {
                                ui.add_sized(
                                    [w, 34.0],
                                    egui::TextEdit::singleline(&mut self.f.topic)
                                        .hint_text("仅 GitHub 生效")
                                        .text_color(c_text())
                                        .frame(input_frame())
                                        .margin(egui::Margin::symmetric(10, 7)),
                                );
                            });

                            let star_txt = if self.f.min_stars == 0 {
                                "不限".to_string()
                            } else {
                                format!("{} 以上", net::fmt_num(self.f.min_stars))
                            };
                            field(ui, "Star 数量", w, |ui| {
                                egui::ComboBox::from_id_salt("stars")
                                    .width(w)
                                    .selected_text(egui::RichText::new(star_txt).size(12.5))
                                    .show_ui(ui, |ui| {
                                        for (v, t) in [
                                            (0u64, "不限"),
                                            (100, "100 以上"),
                                            (500, "500 以上"),
                                            (1_000, "1k 以上"),
                                            (5_000, "5k 以上"),
                                            (10_000, "10k 以上"),
                                            (50_000, "50k 以上"),
                                        ] {
                                            ui.selectable_value(&mut self.f.min_stars, v, t);
                                        }
                                    });
                            });

                            let day_txt = match self.f.days {
                                0 => "不限".to_string(),
                                7 => "近 7 天".to_string(),
                                30 => "近 1 个月".to_string(),
                                180 => "近半年".to_string(),
                                _ => "近 1 年".to_string(),
                            };
                            field(ui, "最近更新", w, |ui| {
                                egui::ComboBox::from_id_salt("days")
                                    .width(w)
                                    .selected_text(egui::RichText::new(day_txt).size(12.5))
                                    .show_ui(ui, |ui| {
                                        for (v, t) in [
                                            (0u32, "不限"),
                                            (7, "近 7 天"),
                                            (30, "近 1 个月"),
                                            (180, "近半年"),
                                            (365, "近 1 年"),
                                        ] {
                                            ui.selectable_value(&mut self.f.days, v, t);
                                        }
                                    });
                            });

                            field(ui, "排序方式", w, |ui| {
                                egui::ComboBox::from_id_salt("sort")
                                    .width(w)
                                    .selected_text(
                                        egui::RichText::new(self.f.sort.label()).size(12.5),
                                    )
                                    .show_ui(ui, |ui| {
                                        for k in
                                            [SortKey::Stars, SortKey::Forks, SortKey::Updated]
                                        {
                                            ui.selectable_value(&mut self.f.sort, k, k.label());
                                        }
                                    });
                            });

                            field(ui, "每页数量", w, |ui| {
                                egui::ComboBox::from_id_salt("pp")
                                    .width(w)
                                    .selected_text(
                                        egui::RichText::new(format!("{} 条", self.f.per_page))
                                            .size(12.5),
                                    )
                                    .show_ui(ui, |ui| {
                                        for v in [20u32, 30, 50, 100] {
                                            ui.selectable_value(
                                                &mut self.f.per_page,
                                                v,
                                                format!("{} 条", v),
                                            );
                                        }
                                    });
                            });
                        });

                        dashed_line(ui);

                        let row_w = ui.available_width();
                        ui.horizontal(|ui| {
                            ui.set_width(row_w);
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.checkbox(&mut self.f.hide_archived, "排除已归档 / 外包项目");
                            ui.checkbox(&mut self.f.hide_fork, "排除 Fork 复刻");
                            ui.add_space(14.0);
                            // 令牌状态：放在左侧紧跟复选框，不再跟右侧按钮抢位置
                            if self.tokens.gitee.trim().is_empty() {
                                let r = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("Gitee 未配置令牌 · 点这里设置")
                                            .size(11.5)
                                            .color(c_star()),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if r.clicked() {
                                    self.draft = self.tokens.clone();
                                    self.settings_open = true;
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("Gitee 令牌已配置")
                                        .size(11.5)
                                        .color(c_accent2()),
                                );
                            }
                            // 右侧只放「重置条件」
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if btn(ui, "重置条件", 30.0).clicked() {
                                        self.f = Filters::default();
                                    }
                                },
                            );
                        });
                    });
            });
    }
    fn results_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::no_frame()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(22, 16)),
            )
            .show(ui, |ui| {
                let n_all = self.items.len();
                let n_gh = self.count(Platform::GitHub);
                let n_gt = self.count(Platform::Gitee);
                let pend = self.pending.0 || self.pending.1;

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("搜索结果").size(15.0).strong().color(c_text()));
                    ui.add_space(8.0);
                    let head = if self.items.is_empty() {
                        if pend {
                            "正在同时检索 GitHub 与 Gitee…".to_string()
                        } else {
                            String::new()
                        }
                    } else {
                        format!("已加载 {} 条（GitHub {} · Gitee {}）", n_all, n_gh, n_gt)
                    };
                    ui.label(egui::RichText::new(head).size(12.0).color(c_dim()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pend {
                            ui.add(egui::Spinner::new().size(12.0).color(c_accent()));
                        }
                        if !self.q.trim().is_empty() {
                            egui::Frame::new()
                                .fill(rgba(c_accent(), 20))
                                .stroke(egui::Stroke::new(1.0, rgba(c_accent(), 45)))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{} ", self.q))
                                            .size(11.5)
                                            .color(c_accent()),
                                    );
                                });
                        }
                    });
                });

                ui.add_space(10.0);

                let mut pick: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    ui.label(egui::RichText::new("试试：").size(11.5).color(c_dim()));
                    for (i, p) in PRESETS.iter().enumerate() {
                        if chip(ui, p.0) {
                            pick = Some(i);
                        }
                    }
                });
                if let Some(i) = pick {
                    let p = PRESETS[i];
                    self.q = p.1.to_string();
                    self.f.lang = p.2.to_string();
                    self.f.topic = p.5.to_string();
                    self.f.min_stars = p.3;
                    self.f.days = p.4;
                    self.start_search(&ctx_of(ui));
                }

                if !self.items.is_empty() {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let cur = self.tab;
                        if tab_pill(ui, "全部", n_all, cur.is_none(), None) {
                            self.tab = None;
                        }
                        if tab_pill(ui, "GitHub", n_gh, cur == Some(Platform::GitHub), Some(c_gh())) {
                            self.tab = Some(Platform::GitHub);
                        }
                        if tab_pill(ui, "Gitee", n_gt, cur == Some(Platform::Gitee), Some(c_gt())) {
                            self.tab = Some(Platform::Gitee);
                        }
                    });
                }
                ui.add_space(10.0);

                for (p, e) in self.errs.clone() {
                    tip(ui, &format!("{}：{}", p.label(), e), c_danger(), false);
                    ui.add_space(8.0);
                }

                let list = self.filtered();
                let mut open: Option<(Platform, String)> = None;
                let mut more = false;
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("list")
                    .auto_shrink([false, false]);
                if self.scroll_top {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                let out = scroll.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    if list.is_empty() {
                        if pend {
                            for i in 0..5 {
                                skeleton(ui, i as f64);
                            }
                        } else {
                            self.empty_state(ui);
                        }
                    }
                    for r in &list {
                        let selected = self
                            .sel
                            .as_ref()
                            .map(|(p, f)| *p == r.platform && *f == r.full_name)
                            .unwrap_or(false);
                        if let Some(o) = card(ui, r, selected) {
                            open = Some(o);
                        }
                    }
                    if !list.is_empty() && pend {
                        for i in 0..2 {
                            skeleton(ui, i as f64);
                        }
                    }

                    let can_more = !pend
                        && (self.has_more.0
                            || (!self.tokens.gitee.trim().is_empty() && self.has_more.1));
                    if can_more {
                        ui.add_space(8.0);
                        ui.vertical_centered(|ui| {
                            if self.more_left.is_some() {
                                ui.add(egui::Spinner::new().size(14.0).color(c_accent()));
                                ui.label(
                                    egui::RichText::new("加载更多…").size(12.0).color(c_dim()),
                                );
                            } else if btn(ui, "加载更多", 34.0).clicked() {
                                more = true;
                            }
                        });
                    }

                    ui.add_space(18.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "数据来自 GitHub / Gitee 官方接口，原样展示；搜索只覆盖公开项目，私有仓库需直接粘贴 owner/repo 预览。",
                            )
                            .size(11.0)
                            .color(c_dim()),
                        );
                    });
                    ui.add_space(16.0);
                });

                let offset = out.state.offset().y;
                if let Some((p, f)) = open {
                    self.open_preview(p, f);
                }
                if more {
                    self.load_more(&ctx_of(ui));
                }
                self.scroll_top = false;
                if offset > 420.0 && to_top(ui.ctx()) {
                    self.scroll_top = true;
                    ui.ctx().request_repaint();
                }
            });
    }
    fn empty_state(&mut self, ui: &mut egui::Ui) {
        let empty = self.items.is_empty();
        egui::Frame::new()
            .fill(rgba(c_panel(), 120))
            .stroke(egui::Stroke::new(1.0, c_line()))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(20, 40))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if empty {
                        ui.label(
                            egui::RichText::new("没有匹配的项目")
                                .size(14.0)
                                .strong(),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("换个关键词，或者把筛选条件放宽一点")
                                .size(12.5)
                                .color(c_dim()),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(match self.tab {
                                Some(p) => format!("{} 下没有结果，切到「全部」看看", p.label()),
                                None => "当前筛选下没有结果".to_string(),
                            })
                            .size(14.0)
                            .strong(),
                        );
                    }
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            "提示：私有仓库不会被搜索索引收录，只能在浏览器里直接访问仓库页面。",
                        )
                        .size(11.5)
                        .color(c_dim()),
                    );
                });
            });
    }

    fn drawer(&mut self, ctx: &egui::Context) {
        if self.sel.is_none() {
            return;
        }
        let screen = ctx.viewport_rect();
        let w = (screen.width() * 0.94).min(760.0);
        // 遮罩
        egui::Area::new(egui::Id::new("scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) =
                    ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));
                if resp.clicked() {
                    self.sel = None;
                    self.preview = None;
                }
            });
        // 抽屉：结构对齐网页版 .drawer（head / stats / actions / scroll）；固定在屏幕右侧，宽度精确为 w
        egui::Area::new(egui::Id::new("drawer"))
            .order(egui::Order::Tooltip)
            .fixed_pos(egui::pos2(screen.right() - w, screen.top()))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(c_panel())
                    .stroke(egui::Stroke::new(1.0, c_line()))
                    .inner_margin(egui::Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_max_width(w);
                        ui.set_width(w);
                        ui.set_min_height(screen.height());
                        ui.vertical(|ui| {
                            // ---- head ----
                            egui::Frame::new()
                                .fill(c_panel())
                                .inner_margin(egui::Margin { left: 20, right: 16, top: 16, bottom: 16 })
                                .show(ui, |ui| {
                                    ui.set_width(w - 36.0);
                                    let (mut close, mut head_h) = (false, 0.0);
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 5.0;
                                            ui.set_width(w - 36.0 - 38.0);
                                            if let Some((p, full)) = self.sel.clone() {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 7.0;
                                                    pf_badge(ui, p);
                                                    let (owner, name) = match full.split_once('/') {
                                                        Some((o, n)) => (o.to_string(), n.to_string()),
                                                        None => (String::new(), full.clone()),
                                                    };
                                                    if !owner.is_empty() {
                                                        ui.label(
                                                            egui::RichText::new(format!("{owner} /"))
                                                                .size(15.0)
                                                                .monospace()
                                                                .color(c_muted()),
                                                        );
                                                    }
                                                    ui.label(
                                                        egui::RichText::new(name)
                                                            .size(15.0)
                                                            .monospace()
                                                            .strong()
                                                            .color(c_text()),
                                                    );
                                                });
                                            }
                                            let desc = match &self.preview {
                                                Some(Ok(p)) if !p.desc.is_empty() => p.desc.clone(),
                                                _ => "作者没有填写项目描述".to_string(),
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(desc)
                                                        .size(12.5)
                                                        .color(egui::Color32::from_rgb(0xa9, 0xb8, 0xce)),
                                                )
                                                .wrap(),
                                            );
                                        });
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                            // 关闭：网页版 .icon-btn（30×30 圆角方块 + 自绘 ×）
                                            let (rect, r) = ui.allocate_exact_size(
                                                egui::vec2(30.0, 30.0),
                                                egui::Sense::click(),
                                            );
                                            let hov = r.clone().hovered();
                                            ui.painter().rect(
                                                rect,
                                                egui::CornerRadius::same(8),
                                                c_panel2(),
                                                egui::Stroke::new(1.0, if hov { rgba(c_accent(), 128) } else { c_line() }),
                                                egui::StrokeKind::Inside,
                                            );
                                            let c = rect.center();
                                            let st = egui::Stroke::new(1.4, if hov { c_text() } else { c_muted() });
                                            let s = 5.0;
                                            ui.painter().line_segment([egui::pos2(c.x - s, c.y - s), egui::pos2(c.x + s, c.y + s)], st);
                                            ui.painter().line_segment([egui::pos2(c.x - s, c.y + s), egui::pos2(c.x + s, c.y - s)], st);
                                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                                close = true;
                                            }
                                        });
                                        head_h = ui.min_rect().height();
                                    });
                                    let _ = head_h;
                                    // 底边线
                                    let y = ui.min_rect().bottom();
                                    let x0 = ui.max_rect().left();
                                    ui.painter().hline(x0..=x0 + w, y, egui::Stroke::new(1.0, c_line_soft()));
                                    if close {
                                        self.sel = None;
                                        self.preview = None;
                                    }
                                });
                            // ---- stats 行（固定） ----
                            egui::Frame::new()
                                .fill(egui::Color32::from_rgb(0x0d, 0x12, 0x1c))
                                .inner_margin(egui::Margin::symmetric(20, 12))
                                .show(ui, |ui| {
                                    ui.set_width(w - 40.0);
                                    let mut pills: Vec<(String, String)> = Vec::new();
                                    if let Some(Ok(p)) = &self.preview {
                                        pills.push(("★ Star".into(), net::fmt_num(p.stars)));
                                        pills.push(("Fork".into(), net::fmt_num(p.forks)));
                                        pills.push(("Issue".into(), net::fmt_num(p.issues)));
                                        pills.push(("Watcher".into(), net::fmt_num(p.watchers)));
                                        pills.push(("最近提交".into(), time_ago(&p.pushed)));
                                        pills.push(("语言".into(), if p.lang.is_empty() { "—".into() } else { p.lang.clone() }));
                                        pills.push(("许可证".into(), if p.license.is_empty() { "未声明".into() } else { p.license.clone() }));
                                        pills.push(("创建于".into(), p.created.clone()));
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                                        for (k, v) in &pills {
                                            stat_pill(ui, k, v);
                                        }
                                    });
                                    let y = ui.min_rect().bottom();
                                    let x0 = ui.max_rect().left();
                                    ui.painter().hline(x0..=x0 + w, y, egui::Stroke::new(1.0, c_line_soft()));
                                });
                            // ---- actions 行（固定） ----
                            egui::Frame::new()
                                .fill(c_panel())
                                .inner_margin(egui::Margin { left: 20, right: 20, top: 12, bottom: 12 })
                                .show(ui, |ui| {
                                    ui.set_width(w - 40.0);
                                    if let Some(Ok(p)) = self.preview.clone() {
                                        let base = match p.platform {
                                            Platform::GitHub => "https://github.com/",
                                            Platform::Gitee => "https://gitee.com/",
                                        };
                                        let mut copied = false;
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                                            let label = match p.platform {
                                                Platform::GitHub => "在 GitHub 打开",
                                                Platform::Gitee => "在 Gitee 打开",
                                            };
                                            if btn_primary(ui, label, 38.0).clicked() {
                                                open_url(&p.url);
                                            }
                                            if btn(ui, "复制地址", 38.0).clicked() {
                                                ui.ctx().copy_text(p.url.clone());
                                                copied = true;
                                            }
                                            if !p.homepage.is_empty() && p.homepage.starts_with("http") {
                                                if btn(ui, "项目主页", 38.0).clicked() {
                                                    open_url(&p.homepage);
                                                }
                                            }
                                            let issues = format!("{base}{}/issues", p.full_name);
                                            if btn(ui, "Issues", 38.0).clicked() {
                                                open_url(&issues);
                                            }
                                            let releases = format!("{base}{}/releases", p.full_name);
                                            if btn(ui, "Releases", 38.0).clicked() {
                                                open_url(&releases);
                                            }
                                        });
                                        if copied {
                                            let now = ui.ctx().input(|i| i.time);
                                            self.toast = Some(("已复制项目地址".to_string(), now));
                                        }
                                    }
                                });
                            // ---- 滚动区：项目信息 + README（占满剩余高度） ----
                            let used = ui.cursor().top() - ui.min_rect().top();
                            egui::ScrollArea::vertical()
                                .id_salt("pv_scroll")
                                .auto_shrink([false, false])
                                .max_height((screen.height() - used - 1.0).max(100.0))
                                .show(ui, |ui| {
                                    egui::Frame::new()
                                        .inner_margin(egui::Margin { left: 20, right: 20, top: 18, bottom: 40 })
                                        .show(ui, |ui| {
                                            ui.set_width(w - 40.0);
                                            self.preview_body(ui);
                                        });
                                });
                        });
                    });
            });
    }
    fn preview_body(&mut self, ui: &mut egui::Ui) {
        if self.preview_loading {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0).color(c_accent()));
                ui.label(
                    egui::RichText::new("正在读取仓库详情与 README…")
                        .size(12.5)
                        .color(c_muted()),
                );
            });
            ui.add_space(10.0);
            for i in 0..3 {
                skeleton(ui, i as f64);
            }
            return;
        }
        let pv = self.preview.clone();
        match &pv {
            None => {}
            Some(Err(e)) => {
                section_title(ui, "README");
                tip(ui, e, c_danger(), true);
            }
            Some(Ok(p)) => {
                // ---- 项目信息 ----
                section_title(ui, "项目信息");
                let mut items: Vec<(&str, String)> = vec![
                    ("完整名称", p.full_name.clone()),
                    ("默认分支", if p.branch.is_empty() { "—".into() } else { p.branch.clone() }),
                    ("语言", if p.lang.is_empty() { "—".into() } else { p.lang.clone() }),
                    ("最后更新", p.pushed.clone()),
                    ("主页", if p.homepage.is_empty() { "—".into() } else { p.homepage.clone() }),
                ];
                items.push(("仓库大小", if p.size.is_empty() { "—".into() } else { p.size.clone() }));
                info_grid(ui, &items);
                ui.add_space(4.0);
                // ---- README ----
                section_title(ui, "README");
                if p.readme.is_empty() {
                    ui.label(
                        egui::RichText::new(if p.readme_note.is_empty() {
                            "这个仓库没有 README"
                        } else {
                            &p.readme_note
                        })
                        .size(12.5)
                        .color(c_dim()),
                    );
                } else {
                    md_view(ui, &p.readme);
                }
            }
        }
    }

    fn toast_view(&mut self, ctx: &egui::Context) {
        let Some((msg, t0)) = self.toast.clone() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now - t0 > 2.0 {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -34.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(c_panel2())
                    .stroke(egui::Stroke::new(1.0, rgba(c_accent(), 120)))
                    .corner_radius(egui::CornerRadius::same(9))
                    .inner_margin(egui::Margin::symmetric(15, 8))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(msg).size(12.5));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings_open;
        egui::Window::new("令牌设置")
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .title_bar(true)
            .default_width(560.0)
            .frame(
                egui::Frame::new()
                    .fill(c_panel())
                    .stroke(egui::Stroke::new(1.0, c_line()))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(20, 18)),
            )
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(
                    egui::RichText::new(
                        "两个平台的令牌都在这里设置，AES-256-GCM 加密后保存在程序目录 data\\tokens.bin，不上传任何服务器。",
                    )
                    .size(11.5)
                    .color(c_dim()),
                );
                ui.add_space(14.0);

                token_block(
                    ui,
                    "GitHub 令牌（可选）",
                    &mut self.draft.github,
                    "ghp_… / github_pat_…",
                    self.show_token,
                    &mut self.verifying.0,
                    &self.verify_res.0,
                    Platform::GitHub,
                    &self.tx,
                );
                ui.add_space(12.0);
                token_block(
                    ui,
                    "Gitee 令牌（必填，否则搜不到）",
                    &mut self.draft.gitee,
                    "Gitee 私人令牌",
                    self.show_token,
                    &mut self.verifying.1,
                    &self.verify_res.1,
                    Platform::Gitee,
                    &self.tx,
                );

                ui.add_space(10.0);
                ui.checkbox(&mut self.show_token, "显示明文");
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "GitHub：classic 勾 public_repo 即可，令牌把额度从 60 次/时提到 5000 次/时。",
                    )
                    .size(11.0)
                    .color(c_dim()),
                );
                ui.label(
                    egui::RichText::new(
                        "Gitee：设置 → 私人令牌，勾 projects 读取权限。搜索接口不带给牌只会返回空数组。",
                    )
                    .size(11.0)
                    .color(c_dim()),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, "保存", 34.0).clicked() {
                        self.tokens = self.draft.clone();
                        match store::save_tokens(&self.tokens) {
                            Ok(_) => {
                                let now = ctx.input(|i| i.time);
                                self.toast = Some(("令牌已加密保存".to_string(), now));
                                self.settings_open = false;
                            }
                            Err(e) => {
                                let now = ctx.input(|i| i.time);
                                self.toast = Some((format!("保存失败：{e}"), now));
                            }
                        }
                    }
                    if btn(ui, "清空", 34.0).clicked() {
                        self.draft = store::Tokens::default();
                        self.tokens = store::Tokens::default();
                        store::clear_tokens();
                        self.verify_res = (None, None);
                    }
                    if btn_sm(ui, "获取 GitHub 令牌").clicked() {
                        open_url("https://github.com/settings/tokens");
                    }
                    if btn_sm(ui, "获取 Gitee 令牌").clicked() {
                        open_url("https://gitee.com/profile/personal_access_tokens");
                    }
                });
            });
        self.settings_open = open;
    }
}

fn ctx_of(ui: &egui::Ui) -> egui::Context {
    ui.ctx().clone()
}

fn divider(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter()
        .line_segment([rect.left_center(), rect.right_center()], egui::Stroke::new(1.0, c_line_soft()));
}

/// 输入框外观：网页 .field input（深底 #0c111b、1px 边、8px 圆角）
fn input_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(c_input())
        .stroke(egui::Stroke::new(1.0, c_line()))
        .corner_radius(egui::CornerRadius::same(8))
}

fn field(ui: &mut egui::Ui, label: &str, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.set_min_width(w);
        ui.label(
            egui::RichText::new(label)
                .size(11.0)
                .color(c_dim())
                .strong(),
        );
        add(ui);
    });
}

fn tab_pill(
    ui: &mut egui::Ui,
    label: &str,
    n: usize,
    active: bool,
    dot: Option<egui::Color32>,
) -> bool {
    let fill = if active {
        rgba(c_accent(), 36)
    } else {
        rgba(c_panel2(), 160)
    };
    let stroke = if active {
        egui::Stroke::new(1.0, rgba(c_accent(), 115))
    } else {
        egui::Stroke::new(1.0, c_line_soft())
    };
    let resp = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(13, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(c) = dot {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.5, c);
                }
                ui.label(
                    egui::RichText::new(label)
                        .size(12.5)
                        .color(if active { egui::Color32::from_rgb(0xdb, 0xe8, 0xff) } else { c_muted() }),
                );
                ui.label(
                    egui::RichText::new(n.to_string())
                        .size(11.0)
                        .monospace()
                        .color(if active { egui::Color32::from_rgb(0xa9, 0xc6, 0xff) } else { c_dim() }),
                );
            });
        })
        .response;
    let r = resp.interact(egui::Sense::click());
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r.clicked()
}

/// 网页 .stat-pill：12px 标签 + 等宽加粗数值
fn stat_pill(ui: &mut egui::Ui, k: &str, v: &str) {
    egui::Frame::new()
        .fill(rgba(c_panel2(), 230))
        .stroke(egui::Stroke::new(1.0, c_line_soft()))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(egui::RichText::new(k).size(12.0).color(egui::Color32::from_rgb(0xc2, 0xcf, 0xe3)));
                ui.label(egui::RichText::new(v).size(12.0).strong().monospace().color(c_text()));
            });
        });
}

/// 网页 .section-title：11px 大写感标签 + 右侧延伸细线
fn section_title(ui: &mut egui::Ui, t: &str) {
    ui.add_space(6.0);
    let gal_w = {
        let gal = ui.painter().layout(
            t.to_string(),
            egui::FontId::proportional(12.0),
            c_dim(),
            f32::INFINITY,
        );
        gal.size().x
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        t,
        egui::FontId::proportional(12.0),
        c_dim(),
    );
    let x0 = rect.left() + gal_w + 8.0;
    if x0 < rect.right() {
        p.hline(x0..=rect.right(), rect.center().y, egui::Stroke::new(1.0, c_line_soft()));
    }
    ui.add_space(6.0);
}

/// 网页 .info-grid：两列卡片，k 上 v 下
fn info_grid(ui: &mut egui::Ui, items: &[(&str, String)]) {
    let w = ui.available_width();
    let gap = 8.0;
    let col_w = (w - gap) / 2.0;
    for row in items.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (k, v) in row {
                let cw = if row.len() == 1 { w } else { col_w };
                egui::Frame::new()
                    .fill(rgba(c_panel2(), 140))
                    .stroke(egui::Stroke::new(1.0, c_line_soft()))
                    .corner_radius(egui::CornerRadius::same(9))
                    .inner_margin(egui::Margin::symmetric(11, 8))
                    .show(ui, |ui| {
                        ui.set_width(cw - 22.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(egui::RichText::new(*k).size(10.5).color(c_dim()));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(v).size(12.5).color(egui::Color32::from_rgb(0xdb, 0xe5, 0xf5)),
                                )
                                .wrap(),
                            );
                        });
                    });
            }
        });
        ui.add_space(gap);
    }
}

/// 相对时间：2026-11-16 → 「3 周前」；无法解析则原样返回
fn time_ago(s: &str) -> String {
    let d = s.trim();
    if d.len() < 10 {
        return d.to_string();
    }
    let y: i64 = match d[0..4].parse() { Ok(v) => v, Err(_) => return d.to_string() };
    let m: u32 = match d[5..7].parse() { Ok(v) => v, Err(_) => return d.to_string() };
    let da: u32 = match d[8..10].parse() { Ok(v) => v, Err(_) => return d.to_string() };
    // 简化：以 1970-01-01 为起点按 365 天/年、30 天/月估算（仅用于展示）
    let days = (y - 1970) * 365 + ((m as i64 - 1) * 30) + da as i64;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|x| x.as_secs() as i64).unwrap_or(0);
    let now_days = now / 86400;
    let diff = (now_days - days).max(0);
    if diff < 1 { "今天".into() }
    else if diff < 30 { format!("{diff} 天前") }
    else if diff < 365 { format!("{} 个月前", diff / 30) }
    else { format!("{} 年前", diff / 365) }
}

fn stat(ui: &mut egui::Ui, k: &str, v: &str, color: egui::Color32) {
    egui::Frame::new()
        .fill(c_panel2())
        .stroke(egui::Stroke::new(1.0, c_line_soft()))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(egui::RichText::new(k).size(10.5).color(c_dim()));
                ui.label(egui::RichText::new(v).size(12.0).strong().color(color));
            });
        });
}

fn skeleton(ui: &mut egui::Ui, phase: f64) {
    let w = ui.available_width();
    let t = ui.ctx().input(|i| i.time) as f64;
    let k = ((t * 1.3 + phase * 0.35).sin() * 0.5 + 0.5) as f32;
    let bar = egui::Color32::from_rgb(
        (0x1e as f32 + 10.0 * k) as u8,
        (0x28 as f32 + 12.0 * k) as u8,
        (0x3a as f32 + 14.0 * k) as u8,
    );
    egui::Frame::new()
        .fill(c_card())
        .stroke(egui::Stroke::new(1.0, c_line_soft()))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(w - 32.0, 68.0), egui::Sense::hover());
            let p = ui.painter();
            for (y, f, h) in [(0.0, 0.30, 10.0), (22.0, 0.88, 9.0), (40.0, 0.62, 9.0), (58.0, 0.24, 9.0)] {
                p.rect_filled(
                    egui::Rect::from_min_size(
                        rect.min + egui::vec2(0.0, y),
                        egui::vec2((w - 32.0) * f, h),
                    ),
                    egui::CornerRadius::same(4),
                    bar,
                );
            }
        });
    ui.add_space(10.0);
    ui.ctx().request_repaint_after(Duration::from_millis(60));
}

/// 结果卡片，返回被点开的仓库
/// 快捷标签（label, q, lang, 最低 star, 最近更新天数, topic）
const PRESETS: [(&str, &str, &str, u64, u32, &str); 8] = [
    ("AI 大模型", "llm", "", 1_000, 365, "llm"),
    ("后台管理系统", "后台管理系统", "", 100, 0, ""),
    ("低代码", "低代码", "", 100, 0, ""),
    ("前端框架", "framework", "TypeScript", 5_000, 0, ""),
    ("Rust 工具", "rust", "Rust", 1_000, 0, "cli"),
    ("自托管", "self-hosted", "", 3_000, 0, "self-hosted"),
    ("爬虫", "crawler", "Python", 1_000, 0, ""),
    ("学习路线", "awesome", "", 20_000, 0, ""),
];

fn chip(ui: &mut egui::Ui, text: &str) -> bool {
    let b = egui::Button::new(egui::RichText::new(text).size(11.5).color(c_muted()))
        .fill(c_panel2())
        .stroke(egui::Stroke::new(1.0, c_line()))
        .corner_radius(egui::CornerRadius::same(12))
        .min_size(egui::vec2(0.0, 24.0));
    ui.add(b).clicked()
}

/// 右下角圆形回到顶部
fn to_top(ctx: &egui::Context) -> bool {
    let mut clicked = false;
    egui::Area::new(egui::Id::new("totop"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-26.0, -26.0))
        .show(ctx, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::click());
            let hov = resp.hovered();
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(22),
                if hov { rgba(c_accent(), 40) } else { c_panel2() },
            );
            ui.painter().rect_stroke(
                rect,
                egui::CornerRadius::same(22),
                egui::Stroke::new(
                    1.0,
                    if hov { rgba(c_accent(), 150) } else { c_line() },
                ),
                egui::StrokeKind::Inside,
            );
            let c = if hov { c_accent() } else { c_muted() };
            let ctr = rect.center();
            ui.painter().line_segment(
                [egui::pos2(ctr.x, ctr.y + 6.0), egui::pos2(ctr.x, ctr.y - 6.0)],
                egui::Stroke::new(1.8, c),
            );
            ui.painter().line_segment(
                [
                    egui::pos2(ctr.x, ctr.y - 6.0),
                    egui::pos2(ctr.x - 5.0, ctr.y - 1.0),
                ],
                egui::Stroke::new(1.8, c),
            );
            ui.painter().line_segment(
                [
                    egui::pos2(ctr.x, ctr.y - 6.0),
                    egui::pos2(ctr.x + 5.0, ctr.y - 1.0),
                ],
                egui::Stroke::new(1.8, c),
            );
            if resp.clicked() {
                clicked = true;
            }
        });
    clicked
}

fn card(ui: &mut egui::Ui, r: &Repo, selected: bool) -> Option<(Platform, String)> {
    let w = ui.available_width();
    let mut open = false;
    let mut copy = false;
    let resp = egui::Frame::new()
        .fill(if selected { c_card_hover() } else { c_card() })
        .stroke(egui::Stroke::new(
            1.0,
            if selected { rgba(c_accent(), 110) } else { c_line_soft() },
        ))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 14,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(w - 32.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                // 头像：网页用仓库 owner 头像，这里用首字母方块（同网页的兜底样式）
                let (av, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(av, egui::CornerRadius::same(8), rgba(c_accent(), 34));
                let letter = r.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                ui.painter().text(
                    av.center(),
                    egui::Align2::CENTER_CENTER,
                    letter,
                    egui::FontId::proportional(14.0),
                    c_accent(),
                );

                let right_w = 34.0;
                let body_w = ui.available_width() - right_w - 8.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(body_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 3.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            pf_badge(ui, r.platform);
                            if !r.owner.is_empty() {
                                let t = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("{} /", r.owner))
                                            .size(13.0)
                                            .color(c_dim()),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if t.clicked() {
                                    open = true;
                                }
                            }
                            let t = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&r.name)
                                        .size(13.5)
                                        .strong()
                                        .color(c_accent()),
                                )
                                .sense(egui::Sense::click()),
                            );
                            let t = t.on_hover_text("点击预览 README");
                            if t.clicked() {
                                open = true;
                            }
                            if r.stars >= 50_000 {
                                badge(ui, "超热门", c_star());
                            }
                            if r.gvp {
                                badge(ui, "GVP", egui::Color32::from_rgb(0xff, 0xc9, 0xc9));
                            }
                            if r.archived {
                                badge(
                                    ui,
                                    if r.platform == Platform::Gitee { "外包" } else { "已归档" },
                                    c_danger(),
                                );
                            }
                            if let Some(d) = net::date_to_days(&r.pushed) {
                                if net::today_days() - d < 7 {
                                    badge(ui, "本周活跃", c_accent2());
                                }
                            }
                        });
                        // 简介
                        let desc = if r.desc.trim().is_empty() {
                            "作者没有填写项目描述".to_string()
                        } else {
                            truncate(&r.desc, 160)
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(desc)
                                    .size(12.5)
                                    .color(if r.desc.trim().is_empty() {
                                        c_dim()
                                    } else {
                                        egui::Color32::from_rgb(0xb9, 0xc6, 0xda)
                                    }),
                            )
                            .wrap(),
                        );
                        // 元信息
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                i_star(ui);
                                ui.label(
                                    egui::RichText::new(net::fmt_num(r.stars))
                                        .size(11.5)
                                        .color(c_muted()),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                i_fork(ui);
                                ui.label(
                                    egui::RichText::new(net::fmt_num(r.forks))
                                        .size(11.5)
                                        .color(c_muted()),
                                );
                            });
                            if !r.lang.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (d, _) = ui.allocate_exact_size(
                                        egui::vec2(9.0, 9.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        d.center(),
                                        4.5,
                                        lang_color(&r.lang),
                                    );
                                    ui.label(
                                        egui::RichText::new(&r.lang)
                                            .size(11.5)
                                            .color(c_muted()),
                                    );
                                });
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                i_clock(ui);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{}更新",
                                        net::time_ago(&r.pushed)
                                    ))
                                    .size(11.5)
                                    .color(c_muted()),
                                );
                            });
                            if r.issues > 0 {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} issues",
                                        net::fmt_num(r.issues)
                                    ))
                                    .size(11.5)
                                    .color(c_muted()),
                                );
                            }
                        });
                        // topics
                        if !r.topics.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                                for t in r.topics.iter().take(6) {
                                    topic_chip(ui, t);
                                }
                            });
                        }
                        // 卡片右下角提示
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("点击预览 README →")
                                        .size(10.5)
                                        .color(c_dim()),
                                );
                            },
                        );
                    },
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if copy_icon(ui) {
                        copy = true;
                    }
                    if more_icon(ui) {
                        open = true;
                    }
                });
            });
        })
        .response;
    if copy {
        ui.ctx().copy_text(r.url.clone());
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if open {
        Some((r.platform, r.full_name.clone()))
    } else {
        None
    }
}

/// 星标图标
fn i_star(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let c = rect.center();
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rad = if i % 2 == 0 { 5.6 } else { 2.4 };
        pts.push(egui::pos2(c.x + rad * ang.cos(), c.y + rad * ang.sin()));
    }
    let shape = egui::Shape::convex_polygon(pts, c_star(), egui::Stroke::NONE);
    ui.painter().add(shape);
}

/// Fork 图标：三个节点 + 连线
fn i_fork(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let p = ui.painter();
    let c = egui::Color32::from_rgb(0x9d, 0x8c, 0xff);
    let (l, t, b, r) = (
        rect.left() + 2.6,
        rect.top() + 2.6,
        rect.bottom() - 2.6,
        rect.right() - 2.6,
    );
    let mid_y = rect.center().y;
    p.circle_filled(egui::pos2(l, t), 1.9, c);
    p.circle_filled(egui::pos2(l, b), 1.9, c);
    p.circle_filled(egui::pos2(r, mid_y), 1.9, c);
    let s = egui::Stroke::new(1.2, c);
    p.line_segment([egui::pos2(l, t + 2.0), egui::pos2(l, b - 2.0)], s);
    p.line_segment([egui::pos2(l + 2.0, t), egui::pos2(r - 2.0, t)], s);
    p.line_segment([egui::pos2(r - 2.0, t), egui::pos2(r - 2.0, mid_y)], s);
}

/// 时钟图标
fn i_clock(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let col = c_muted();
    p.circle_stroke(c, 5.0, egui::Stroke::new(1.2, col));
    p.line_segment([c, egui::pos2(c.x, c.y - 3.0)], egui::Stroke::new(1.2, col));
    p.line_segment(
        [c, egui::pos2(c.x + 2.2, c.y + 1.2)],
        egui::Stroke::new(1.2, col),
    );
}

fn topic_chip(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(rgba(c_accent(), 22))
        .stroke(egui::Stroke::new(1.0, rgba(c_accent(), 45)))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .size(10.5)
                    .color(egui::Color32::from_rgb(0xa9, 0xc6, 0xff)),
            );
        });
}

/// 卡片右上角复制按钮（28×28，图标）
fn copy_icon(ui: &mut egui::Ui) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let hov = resp.hovered();
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(7),
        if hov { rgba(c_accent(), 30) } else { c_panel2() },
    );
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        egui::Stroke::new(1.0, if hov { rgba(c_accent(), 130) } else { c_line() }),
        egui::StrokeKind::Inside,
    );
    let c = if hov { c_accent() } else { c_muted() };
    let s = egui::Stroke::new(1.4, c);
    let a = egui::Rect::from_min_size(
        egui::pos2(rect.center().x - 1.0, rect.center().y - 4.0),
        egui::vec2(7.0, 8.0),
    );
    let b = egui::Rect::from_min_size(
        egui::pos2(rect.center().x - 5.0, rect.center().y - 1.0),
        egui::vec2(6.0, 7.0),
    );
    ui.painter().rect_stroke(a, egui::CornerRadius::same(2), s, egui::StrokeKind::Inside);
    ui.painter().rect_stroke(b, egui::CornerRadius::same(2), s, egui::StrokeKind::Inside);
    resp.on_hover_text("复制项目地址").clicked()
}

/// 卡片右侧的「详情」图标（向右箭头）
fn more_icon(ui: &mut egui::Ui) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let hov = resp.hovered();
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(7),
        if hov { rgba(c_accent(), 30) } else { c_panel2() },
    );
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        egui::Stroke::new(1.0, if hov { rgba(c_accent(), 130) } else { c_line() }),
        egui::StrokeKind::Inside,
    );
    let c = if hov { c_accent() } else { c_muted() };
    let s = egui::Stroke::new(1.5, c);
    let cx = rect.center();
    ui.painter()
        .line_segment([egui::pos2(cx.x - 4.0, cx.y), egui::pos2(cx.x + 4.0, cx.y)], s);
    ui.painter().line_segment(
        [egui::pos2(cx.x + 4.0, cx.y), egui::pos2(cx.x + 0.5, cx.y - 3.5)],
        s,
    );
    ui.painter().line_segment(
        [egui::pos2(cx.x + 4.0, cx.y), egui::pos2(cx.x + 0.5, cx.y + 3.5)],
        s,
    );
    resp.on_hover_text("查看详情").clicked()
}
fn token_block(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    hint: &str,
    show: bool,
    verifying: &mut bool,
    result: &Option<Result<String, String>>,
    platform: Platform,
    tx: &Sender<Msg>,
) {
    ui.label(egui::RichText::new(label).size(11.5).color(c_dim()).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_sized(
            [380.0, 34.0],
            egui::TextEdit::singleline(value)
                .password(!show)
                .hint_text(hint)
                .margin(egui::Margin::symmetric(10, 7)),
        );
        let busy = *verifying;
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(egui::RichText::new("验证").size(12.5))
                    .fill(c_panel2())
                    .stroke(egui::Stroke::new(1.0, c_line()))
                    .corner_radius(egui::CornerRadius::same(8))
                    .min_size(egui::vec2(64.0, 34.0)),
            )
            .clicked()
        {
            *verifying = true;
            let t = value.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let r = net::verify_token(platform, &t);
                let _ = tx.send(Msg {
                    id: 0,
                    kind: MsgKind::Verify(platform, r),
                });
            });
        }
        if busy {
            ui.add(egui::Spinner::new().size(13.0).color(c_accent()));
        }
    });
    if let Some(r) = result {
        ui.add_space(3.0);
        match r {
            Ok(s) => ui.label(egui::RichText::new(s).size(11.5).color(c_accent2())),
            Err(e) => ui.label(egui::RichText::new(e).size(11.5).color(c_danger())),
        };
    }
}

/// 把渲染结果存成 24 位 BMP（自检截图用）
fn write_bmp(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let w = img.size()[0] as u32;
    let h = img.size()[1] as u32;
    let px = img.pixels();
    let row = ((w * 3 + 3) / 4 * 4) as usize;
    let pad = row - (w * 3) as usize;
    let mut data: Vec<u8> = Vec::with_capacity(row * h as usize);
    for y in (0..h as usize).rev() {
        for x in 0..w as usize {
            let c = px[y * w as usize + x];
            data.push(c.b());
            data.push(c.g());
            data.push(c.r());
        }
        for _ in 0..pad {
            data.push(0);
        }
    }
    let mut out: Vec<u8> = Vec::with_capacity(54 + data.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&data);
    std::fs::write(path, out)
}

/// 使用说明弹窗：结构对齐网页版 .help-modal（标题行 / 编号段落 / 固定底栏）
fn help_window(ctx: &egui::Context, open: &mut bool) {
    // 半透明遮罩，点击遮罩也能关
    let screen = ctx.viewport_rect();
    if *open {
        egui::Area::new(egui::Id::new("help_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) =
                    ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgba_unmultiplied(4, 6, 10, 170),
                );
                if resp.clicked() {
                    *open = false;
                }
            });
    }

    let w = 680.0_f32.min(screen.width() * 0.92);
    let h = 560.0_f32.min(screen.height() * 0.84);
    let mut o = *open;
    let mut close = false;
    let resp = egui::Window::new("")
        .open(&mut o)
        .id(egui::Id::new("help_win"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .fixed_size(egui::vec2(w, h))
        .frame(
            egui::Frame::new()
                .fill(c_panel())
                .stroke(egui::Stroke::new(1.0, c_line()))
                .corner_radius(egui::CornerRadius::same(14))
                .inner_margin(egui::Margin::symmetric(0, 0))
                .shadow(egui::Shadow {
                    offset: [0, 18],
                    blur: 36,
                    spread: 4,
                    color: egui::Color32::from_black_alpha(120),
                }),
        )
        .show(ctx, |ui| {
            // ---- 标题行 ----
            let head_fill = egui::Color32::from_rgb(0x11, 0x17, 0x25);
            egui::Frame::new()
                .fill(head_fill)
                .inner_margin(egui::Margin {
                    left: 20,
                    right: 14,
                    top: 12,
                    bottom: 12,
                })
                .show(ui, |ui| {
                    ui.set_width(w - 34.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("使用说明与注意事项")
                                .size(14.5)
                                .strong()
                                .color(c_text()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // 自绘「×」两条线（msyh 字体缺 ✕ 字形会显示方块）
                            let (_, r) =
                                ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                            let col = if r.clone().hovered() { c_text() } else { c_muted() };
                            let c = r.rect.center();
                            let s = 5.5;
                            let st = egui::Stroke::new(1.4, col);
                            let p = ui.painter();
                            p.line_segment(
                                [egui::pos2(c.x - s, c.y - s), egui::pos2(c.x + s, c.y + s)],
                                st,
                            );
                            p.line_segment(
                                [egui::pos2(c.x - s, c.y + s), egui::pos2(c.x + s, c.y - s)],
                                st,
                            );
                            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r.clicked() {
                                close = true;
                            }
                        });
                    });
                });
            // 标题下分隔线
            let y = ui.cursor().top();
            ui.painter()
                .hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, c_line_soft()));

            // ---- 正文 ----
            let body_h = h - 48.0 - 62.0;
            egui::Frame::new()
                .fill(c_panel())
                .inner_margin(egui::Margin {
                    left: 20,
                    right: 20,
                    top: 6,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.set_width(w - 40.0);
                    ui.set_max_height(body_h);
                    egui::ScrollArea::vertical()
                        .id_salt("help_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let secs: [(&str, &str, Vec<(bool, String)>); 7] = [
                                (
                                    "1",
                                    "搜索结果怎么出来的",
                                    vec![
                                        (false, "一个关键词同时请求 GitHub 和 Gitee，两边各自返回，谁先回谁先显示，不用等另一边。".into()),
                                        (false, "还在返回的一侧，列表末尾会垫几条骨架占位；两边都回了骨架就消失。".into()),
                                        (false, "合并后按你选的规则统一排序（Star / Fork / 更新时间），每条结果前都标了来源。".into()),
                                        (false, "顶部「全部 / GitHub / Gitee」页签可以只看某一边。".into()),
                                    ],
                                ),
                                (
                                    "2",
                                    "大小写与拼写",
                                    vec![
                                        (false, "关键词、language:、topic: 都不区分大小写，react / React / REACT 结果一致。".into()),
                                        (false, "但取值拼写必须完整：language:py 搜不到，得写 Python；language:js 要写 JavaScript。".into()),
                                        (false, "Gitee 的语言筛选在本地比对，同样不区分大小写。".into()),
                                    ],
                                ),
                                (
                                    "3",
                                    "两个平台的差异",
                                    vec![
                                        (false, "GitHub 支持原生语法：language:go、topic:cli、stars:>2000、pushed:>2026-01-01、archived:false，写在关键词框里直接生效。".into()),
                                        (false, "Gitee 不认这些语法，发过去之前会自动剔除。它的语言 / Star / 更新时间只能取回 100 条后在本地二次筛选，所以 Gitee 的结果可能明显少于 GitHub。".into()),
                                        (false, "Gitee 没有「Topic」筛选，那一栏只对 GitHub 生效。".into()),
                                    ],
                                ),
                                (
                                    "4",
                                    "Gitee 必须配令牌",
                                    vec![
                                        (true, "Gitee 的搜索接口对匿名请求直接返回空数组，看起来像「没搜到」，其实是被拒绝了。不填令牌就只能搜 GitHub。".into()),
                                        (false, "生成：gitee.com/personal_access_tokens，勾 projects 权限即可。".into()),
                                        (false, "填到右上角「令牌设置」，点旁边的「验证」能立刻看到账号名，确认是否有效。".into()),
                                    ],
                                ),
                                (
                                    "5",
                                    "私有仓库搜不到",
                                    vec![
                                        (false, "两边的搜索索引只收录公开项目，私有仓库永远不会出现在搜索结果里，跟令牌无关。".into()),
                                        (false, "知道地址时，直接把 owner/repo 或完整链接粘进搜索框回车，会跳过搜索直达预览。".into()),
                                        (false, "私有库需要令牌具备对应权限，否则详情接口返回 404，页面会明确提示。".into()),
                                    ],
                                ),
                                (
                                    "6",
                                    "调用额度",
                                    vec![
                                        (false, "GitHub 匿名：搜索 10 次/分钟，其余接口 60 次/小时；配令牌后提升到 5000 次/小时。".into()),
                                        (false, "Gitee 对单个令牌也有频率限制，触发后等一会儿再试。".into()),
                                        (false, "被限流时页面会写明剩余等待时间，不会静默失败。".into()),
                                    ],
                                ),
                                (
                                    "7",
                                    "结果怎么用",
                                    vec![
                                        (false, "点卡片：右侧滑出抽屉，看 README、Star/Fork/许可证等详情。".into()),
                                        (false, "卡片右上角图标：一键复制项目地址。".into()),
                                        (false, "所有筛选条件、令牌都只存在你本地，换设备不会同步。".into()),
                                    ],
                                ),
                            ];
                            for (i, (idx, title, items)) in secs.iter().enumerate() {
                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 7.0;
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::vec2(18.0, 18.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        r,
                                        egui::CornerRadius::same(5),
                                        rgba(c_accent(), 41),
                                    );
                                    ui.painter().text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        *idx,
                                        egui::FontId::monospace(11.0),
                                        egui::Color32::from_rgb(0xa9, 0xc6, 0xff),
                                    );
                                    ui.label(
                                        egui::RichText::new(*title)
                                            .size(12.5)
                                            .strong()
                                            .color(c_accent()),
                                    );
                                });
                                ui.add_space(6.0);
                                for (warn, text) in items {
                                    if *warn {
                                        egui::Frame::new()
                                            .fill(rgba(c_danger(), 18))
                                            .stroke(egui::Stroke::new(1.0, rgba(c_danger(), 51)))
                                            .corner_radius(egui::CornerRadius::same(8))
                                            .inner_margin(egui::Margin::symmetric(11, 8))
                                            .show(ui, |ui| {
                                                ui.set_width(w - 40.0 - 22.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(text)
                                                            .size(12.0)
                                                            .color(egui::Color32::from_rgb(0xe0, 0xb0, 0xb0)),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                        ui.add_space(4.0);
                                    } else {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 9.0;
                                            let (d, _) = ui.allocate_exact_size(
                                                egui::vec2(8.0, 16.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                egui::pos2(d.left() + 1.0, d.center().y + 1.0),
                                                2.0,
                                                egui::Color32::from_rgb(0x3f, 0x55, 0x70),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(text)
                                                        .size(12.5)
                                                        .color(egui::Color32::from_rgb(0xa9, 0xb8, 0xce)),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    }
                                }
                                if i + 1 < secs.len() {
                                    ui.add_space(12.0);
                                    let y = ui.cursor().top();
                                    let r = ui.cursor();
                                    ui.painter().hline(
                                        r.left()..=r.left() + (w - 40.0),
                                        y,
                                        egui::Stroke::new(1.0, c_line_soft()),
                                    );
                                }
                            }
                            ui.add_space(8.0);
                        });
                });

            // ---- 底栏 ----
            let y = ui.cursor().top();
            ui.painter()
                .hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, c_line_soft()));
            egui::Frame::new()
                .fill(head_fill)
                .inner_margin(egui::Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    ui.set_width(w - 40.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("随时点右上角的 问号 可以再看一次")
                                .size(11.5)
                                .color(c_dim()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if btn_primary(ui, "知道了", 36.0).clicked() {
                                close = true;
                            }
                        });
                    });
                });
        });
    let _ = resp;
    *open = o && !close;
}

fn selftest() {
    let mut out = String::new();
    let f = Filters::default();
    match net::gh_search("react", &f, "", 3) {
        Ok(v) => {
            out.push_str(&format!("GH ok {}\n", v.len()));
            for r in &v {
                out.push_str(&format!(
                    "  {} {} stars={} pushed={}\n",
                    r.platform.label(),
                    r.full_name,
                    r.stars,
                    r.pushed
                ));
            }
        }
        Err(e) => out.push_str(&format!("GH ERR {}\n", e)),
    }
    match net::gt_search("vue", &f, "", 3) {
        Ok(v) => out.push_str(&format!("GT(no token) ok {}\n", v.len())),
        Err(e) => out.push_str(&format!("GT ERR {}\n", e)),
    }
    match net::fetch_preview(Platform::GitHub, "facebook/react", "") {
        Ok(p) => out.push_str(&format!(
            "PREVIEW ok {} stars={} readme={}chars note={}\n",
            p.full_name,
            p.stars,
            p.readme.chars().count(),
            p.readme_note
        )),
        Err(e) => out.push_str(&format!("PREVIEW ERR {}\n", e)),
    }
    if let Some(p) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("selftest.txt")))
    {
        let _ = std::fs::write(p, out);
    }
}

#[cfg(windows)]
mod dark_title {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const u32, size: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(cls: *const u16, title: *const u16) -> isize;
    }

    /// 把系统标题栏刷成与页面一致的深色（Win10 20H1 用 20，Win11 用 35/36）
    pub fn apply(title: &str) {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let h = FindWindowW(std::ptr::null(), wide.as_ptr());
            if h == 0 {
                return;
            }
            let on: u32 = 1;
            DwmSetWindowAttribute(h, 20, &on, 4);
            let caption: u32 = 0x00_11_0b_08; // #080b11 (COLORREF = BBGGRR)
            let text: u32 = 0x00_fb_ee_e8; // #e8eefb
            DwmSetWindowAttribute(h, 35, &caption, 4);
            DwmSetWindowAttribute(h, 36, &text, 4);
        }
    }
}

/// 无头渲染 Markdown，把画出来的文字拼起来，用于验证实体/引用/表格是否正确消化
fn md_headless(text: &str) -> String {
    let ctx = egui::Context::default();
    let mut texts: Vec<String> = Vec::new();
    for _ in 0..3 {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(760.0, 1200.0),
        ));
        texts.clear();
        let out = ctx.run_ui(raw, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                md_view(ui, text);
            });
        });
        fn walk(s: &egui::Shape, acc: &mut Vec<String>) {
            match s {
                egui::Shape::Text(t) => acc.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => {
                    for x in v {
                        walk(x, acc);
                    }
                }
                _ => {}
            }
        }
        for cs in &out.shapes {
            walk(&cs.shape, &mut texts);
        }
    }
    texts.join("\n")
}

fn mdtest() {
    let md = std::fs::read_to_string("md_sample.md").unwrap_or_else(|_| {
        r#"<div align="center">
<a href="https://x"><img src="/docs/diagrams/readme-hero.svg" alt="hero" width="600"></a>
</div>

# OmniRoute

> Everything here is free.
> No limits, no login.

## 安装 Install

- 第一步 `npm i` 然后 **重启**
- 第二步 [看文档](https://example.com/doc)
1. 有序一
2. 有序二

| 字段 | 含义 |
| --- | --- |
| a | b |

<img src="/docs/badge.svg">

```bash
cargo build --release
```

普通段落 5 < 10 & 20 > 15。
"#
        .to_string()
    });
    let rendered = md_headless(&md);
    let mut report = String::new();
    report.push_str(&format!("渲染文本 {} 字符\n----\n", rendered.chars().count()));
    report.push_str(&rendered);
    let bad = [
        "&lt;", "&gt;", "&amp;", "&quot;", "<img", "<div", "</a>",
    ];
    report.push_str("\n----\n");
    for b in bad {
        report.push_str(&format!("{}: {}\n", b, if rendered.contains(b) { "残留(CONTAMINATED)" } else { "OK" }));
    }
    report.push_str(&format!(
        "引用符号行外露: {}\n",
        if rendered.lines().any(|l| l.trim_start().starts_with("> ")) { "YES(BAD)" } else { "NO" }
    ));
    let _ = std::fs::write("mdtest.txt", report);
}

/// 程序图标（任务栏/标题栏）：64×64 RGBA，品牌同款 135° 渐变圆角方块 + 雷达同心弧 + 中心点
fn app_icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    let (ar, ag, ab) = (0x63u8, 0x92u8, 0xffu8); // accent
    let (br, bg_, bb) = (0x35u8, 0xd6u8, 0xa4u8); // accent-2
    let lerp = |t: f32, x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    let r = 14.0f32;
    let cx = n as f32 / 2.0 - 0.5;
    let cy = n as f32 / 2.0 - 0.5;
    for y in 0..n {
        for x in 0..n {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let qx = (px - cx).abs() - (n as f32 / 2.0 - r);
            let qy = (py - cy).abs() - (n as f32 / 2.0 - r);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let t = ((px + py) / (n as f32 * 2.0) - 0.25).clamp(0.0, 1.0);
            let mut cr = lerp(t, ar, br);
            let mut cg = lerp(t, ag, bg_);
            let mut cb = lerp(t, ab, bb);
            let dist = (px - cx).hypot(py - cy);
            let ang = (py - cy).atan2(px - cx);
            let in_sweep = ang > -2.6 && ang < 0.5;
            let on_ring = [17.0, 24.0].iter().any(|rr| (dist - rr).abs() < 1.6 && in_sweep);
            let on_center = dist < 4.5;
            let scan = (ang - 0.5).abs() < 0.05 && dist < 25.0;
            if on_ring || on_center || scan {
                cr = 0x05;
                cg = 0x12;
                cb = 0x1a;
            }
            let i = (y * n + x) * 4;
            rgba[i] = cr;
            rgba[i + 1] = cg;
            rgba[i + 2] = cb;
            rgba[i + 3] = (cover * 255.0) as u8;
        }
    }
    egui::IconData {
        width: n as u32,
        height: n as u32,
        rgba,
    }
}

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--mdtest") {
        mdtest();
        return Ok(());
    }
    if std::env::args().any(|a| a == "--selftest") {
        selftest();
        return Ok(());
    }
    // 自检截图：--shot=路径 [--help] 打开说明弹窗
    let shot = std::env::args().find_map(|a| a.strip_prefix("--shot=").map(String::from));
    let shot_help = std::env::args().any(|a| a == "--help");
    let shot_md = std::env::args().any(|a| a == "--shot-md");
    let shot_live = std::env::args().any(|a| a == "--shot-live");
    #[cfg(windows)]
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(700));
        dark_title::apply("开源项目雷达");
    });
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 880.0])
            .with_min_inner_size([1040.0, 680.0])
            .with_title("开源项目雷达")
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "开源项目雷达",
        opts,
        Box::new(move |cc| {
            let mut app = App::new(cc);
            if let Some(p) = shot.clone() {
                app.shot = Some(p);
                app.shot_help = shot_help;
                app.shot_live = shot_live;
                if shot_live {
                    app.open_preview(Platform::GitHub, "rtk-ai/rtk".into());
                }
                if shot_help {
                    app.help_open = true;
                }
                if shot_md {
                    app.sel = Some((Platform::GitHub, "cheaper-inference/OmniRoute".into()));
                    let md = std::fs::read_to_string("md_sample.md").unwrap_or_default();
                    app.preview = Some(Ok(net::Preview {
                        platform: Platform::GitHub,
                        full_name: "cheaper-inference/OmniRoute".into(),
                        desc: "Never stop coding. Free MIT AI gateway; one endpoint, 375 providers (150+ free), 1×RPM cost.".into(),
                        stars: 91400,
                        forks: 14400,
                        issues: 1100,
                        watchers: 91,
                        lang: "TypeScript".into(),
                        pushed: "2026-11-16".into(),
                        created: "2025-10-01".into(),
                        url: "https://github.com/cheaper-inference/OmniRoute".into(),
                        homepage: String::new(),
                        license: "MIT".into(),
                        branch: "main".into(),
                        size: "12.4 MB".into(),
                        readme: md,
                        readme_note: String::new(),
                    }));
                }
            }
            Ok(Box::new(app))
        }),
    )
}
