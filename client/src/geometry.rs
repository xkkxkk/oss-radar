#[derive(Clone, Copy, Debug)]
pub struct WorkArea { pub x: i32, pub y: i32, pub width: u32, pub height: u32 }
#[derive(Clone, Copy, Debug)]
pub struct Geometry { pub x: i32, pub y: i32, pub width: u32, pub height: u32 }

/// 工作区/边框均为物理像素；只对内容目标尺寸进行 DPI 换算。
pub fn centered(work: WorkArea, scale: f64, border: (u32, u32)) -> Geometry {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let width = ((1320.0 * scale).round() as u32).saturating_add(border.0).min(work.width);
    let height = ((880.0 * scale).round() as u32).saturating_add(border.1).min(work.height);
    Geometry { x: work.x + ((work.width - width) / 2) as i32, y: work.y + ((work.height - height) / 2) as i32, width, height }
}
