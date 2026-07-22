//! 验证码模块 — **纯 Rust 滑块验证码(无加密)**
//!
//! 基于 HAR 抓包真实协议:
//!
//! - 服务端返回 **带缺口的背景图**(bigImage) + **滑块拼图**(smallImage) + `uuid` + `height`
//! - 客户端需要在背景图中找到缺口位置,得到水平距离
//! - `POST /image/checkImage` body 为 `{"key":<uuid>, "value":"<X>"}`(**无加密**)
//! - 返回的 `sign` 是一个 JWT,作为 queryByCondition 的 header
//!
//! ## 求解器(全部纯 Rust,零外部依赖)
//!
//! | Solver | 说明 |
//! |--------|------|
//! | [`SliderSolver`]     | **边缘连续性匹配**(默认,无需任何依赖) |
//! | [`ManualSolver`]     | 人工模式,把挑战通过 HTTP 返回前端 |
//! | [`RemoteSolver`]     | HTTP 远程打码平台 |
//!
//! 实现 [`CaptchaSolver`] trait 可自定义。

use crate::error::{Error, Result};
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tracing::info;

// ════════════════════════════════════════════════════════════════════
// 滑块验证码挑战(无加密)
// ════════════════════════════════════════════════════════════════════

/// 滑块验证码挑战
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SliderChallenge {
    /// 带缺口的背景图(base64 PNG,通常 500x190)
    pub big_image: String,
    /// 滑块拼图(base64 PNG,通常 70x70)
    pub small_image: String,
    /// 验证码会话 uuid
    pub uuid: String,
    /// 滑块的 Y 坐标(像素)
    #[serde(default)]
    pub height: Option<i32>,
}

impl SliderChallenge {
    pub fn bg_image_bytes(&self) -> Result<Vec<u8>> {
        BASE64
            .decode(self.big_image.as_bytes())
            .map_err(|e| Error::Image(format!("背景图 base64 解码失败: {}", e)))
    }

    pub fn small_image_bytes(&self) -> Result<Vec<u8>> {
        BASE64
            .decode(self.small_image.as_bytes())
            .map_err(|e| Error::Image(format!("滑块图 base64 解码失败: {}", e)))
    }
}

// ════════════════════════════════════════════════════════════════════
// Solver trait
// ════════════════════════════════════════════════════════════════════

/// 求解结果 = 滑块需要移动的 X 距离(像素)
pub type SolveOutput = u32;

/// 滑块验证码求解器
#[async_trait]
pub trait CaptchaSolver: Send + Sync {
    /// 给定挑战,产出滑块 X 距离(像素)
    async fn solve(&self, challenge: &SliderChallenge) -> Result<SolveOutput>;
}

// ════════════════════════════════════════════════════════════════════
// 1. SliderSolver — 纯 Rust 模板匹配
// ════════════════════════════════════════════════════════════════════

/// 滑块求解器配置
#[derive(Debug, Clone)]
pub struct SliderConfig {
    /// 缺口水平搜索左边界
    pub track_left: u32,
    /// 缺口水平搜索右边界
    pub max_offset: u32,
    /// 边缘连续性比较的带状宽度(像素)
    pub border_band: u32,
    /// 已知 height 时 Y 方向搜索容差(±像素);超出此范围不回退全图搜索
    pub y_tolerance: u32,
}

impl Default for SliderConfig {
    fn default() -> Self {
        Self {
            track_left: 30,
            max_offset: 450,
            border_band: 3,
            y_tolerance: 3,
        }
    }
}

/// 纯 Rust 滑块求解器 — **边缘连续性匹配**
///
/// 背景图中的缺口是被抹成纯色/半透明的小方块,直接用拼图内容做模板匹配不可靠。
/// 正确位置的判据是:拼图边缘内侧像素与大图缺口外侧像素**颜色连续**。
/// 因此对每个候选位置,比较拼图四条边内侧 `border_band` 像素带与大图对应外侧
/// 像素带的平均绝对差,差值最小者即为缺口位置。
pub struct SliderSolver {
    config: SliderConfig,
}

impl SliderSolver {
    pub fn new(config: SliderConfig) -> Self {
        Self { config }
    }
    pub fn with_default() -> Self {
        Self::new(SliderConfig::default())
    }

    /// 计算候选位置 (bx, by) 的边缘连续性分值(平均绝对差,越小越好)。
    /// 要求 bx/by 四周各留出 `band` 像素。
    fn border_score(
        big: &image::RgbImage,
        small: &image::RgbImage,
        bx: u32,
        by: u32,
        band: u32,
    ) -> f64 {
        let (sw, sh) = small.dimensions();
        let mut sum = 0.0f64;
        let mut n = 0u64;
        for k in 0..band {
            for x in 0..sw {
                let p_top = small.get_pixel(x, k);
                let q_top = big.get_pixel(bx + x, by - 1 - k);
                let p_bot = small.get_pixel(x, sh - 1 - k);
                let q_bot = big.get_pixel(bx + x, by + sh + k);
                for c in 0..3 {
                    sum += (p_top[c] as f64 - q_top[c] as f64).abs();
                    sum += (p_bot[c] as f64 - q_bot[c] as f64).abs();
                }
                n += 6;
            }
            for y in 0..sh {
                let p_l = small.get_pixel(k, y);
                let q_l = big.get_pixel(bx - 1 - k, by + y);
                let p_r = small.get_pixel(sw - 1 - k, y);
                let q_r = big.get_pixel(bx + sw + k, by + y);
                for c in 0..3 {
                    sum += (p_l[c] as f64 - q_l[c] as f64).abs();
                    sum += (p_r[c] as f64 - q_r[c] as f64).abs();
                }
                n += 6;
            }
        }
        if n == 0 {
            return f64::MAX;
        }
        sum / n as f64
    }

    /// 在大图中搜索缺口位置,返回 (x, y, score)。score 越小越可信。
    /// `hint_y` 为服务端给出的缺口 Y 坐标(若有),只在其 ±y_tolerance 内搜索。
    fn find_gap(
        big: &image::RgbImage,
        small: &image::RgbImage,
        x_min: u32,
        x_max: u32,
        hint_y: Option<i32>,
        band: u32,
        y_tol: u32,
    ) -> (u32, u32, f64) {
        let (big_w, big_h) = big.dimensions();
        let (sw, sh) = small.dimensions();
        if sw + band * 2 > big_w || sh + band * 2 > big_h {
            return (0, 0, f64::MAX);
        }
        let x_lo = x_min.max(band);
        let x_hi = x_max.min(big_w - sw - band);
        if x_lo > x_hi {
            return (0, 0, f64::MAX);
        }
        let (y_lo, y_hi) = match hint_y {
            Some(h) => {
                let h = h.max(band as i32) as u32;
                let lo = h.saturating_sub(y_tol).max(band);
                let hi = (h + y_tol).min(big_h - sh - band);
                (lo, hi.max(lo))
            }
            None => (band, big_h - sh - band),
        };

        let mut best = (x_lo, y_lo, f64::MAX);
        for y in y_lo..=y_hi {
            for x in x_lo..=x_hi {
                let s = Self::border_score(big, small, x, y, band);
                if s < best.2 {
                    best = (x, y, s);
                }
            }
        }
        best
    }
}

#[async_trait]
impl CaptchaSolver for SliderSolver {
    async fn solve(&self, challenge: &SliderChallenge) -> Result<SolveOutput> {
        let bg_bytes = challenge.bg_image_bytes()?;
        let piece_bytes = challenge.small_image_bytes()?;
        let bg_img = image::load_from_memory(&bg_bytes)
            .map_err(|e| Error::Image(format!("背景图解码失败: {}", e)))?
            .to_rgb8();
        let piece_img = image::load_from_memory(&piece_bytes)
            .map_err(|e| Error::Image(format!("滑块图解码失败: {}", e)))?
            .to_rgb8();

        let (target_x, _target_y, score) = Self::find_gap(
            &bg_img,
            &piece_img,
            self.config.track_left,
            self.config.max_offset,
            challenge.height,
            self.config.border_band,
            self.config.y_tolerance,
        );

        if score == f64::MAX {
            return Err(Error::captcha("图像尺寸异常,无法搜索缺口位置"));
        }
        info!("🧩 滑块匹配: x={} (score {:.2})", target_x, score);
        Ok(target_x)
    }
}

// ════════════════════════════════════════════════════════════════════
// 2. ManualSolver — 人工模式
// ════════════════════════════════════════════════════════════════════

#[derive(Debug, Default, Clone)]
pub struct ManualSolver;

impl ManualSolver {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl CaptchaSolver for ManualSolver {
    async fn solve(&self, _challenge: &SliderChallenge) -> Result<SolveOutput> {
        Err(Error::captcha(
            "ManualSolver 不支持 solve():请使用 HTTP /api/v1/captcha 获取挑战并提交 X 距离",
        ))
    }
}

// ════════════════════════════════════════════════════════════════════
// 3. RemoteSolver — 远程打码平台 HTTP API(纯 Rust)
// ════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct RemoteSolverConfig {
    pub endpoint: String,
    pub auth_header: Option<String>,
    pub timeout_secs: u64,
}

impl RemoteSolverConfig {
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            auth_header: None,
            timeout_secs: 30,
        }
    }
    pub fn with_auth(mut self, h: impl Into<String>) -> Self {
        self.auth_header = Some(h.into());
        self
    }
}

pub struct RemoteSolver {
    config: RemoteSolverConfig,
    client: reqwest::Client,
}

impl RemoteSolver {
    pub fn new(config: RemoteSolverConfig) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_secs))
            .build()?;
        Ok(Self { config, client })
    }
}

#[async_trait]
impl CaptchaSolver for RemoteSolver {
    async fn solve(&self, challenge: &SliderChallenge) -> Result<SolveOutput> {
        let payload = serde_json::json!({
            "kind": "slider",
            "big_image": challenge.big_image,
            "small_image": challenge.small_image,
            "height": challenge.height,
        });
        let mut req = self.client.post(&self.config.endpoint).json(&payload);
        if let Some(h) = &self.config.auth_header {
            req = req.header("Authorization", h);
        }
        let resp = req.send().await?.error_for_status()?;
        #[derive(Deserialize)]
        struct Out {
            x: u32,
        }
        let out: Out = resp.json().await?;
        Ok(out.x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 合成测试:构造一张带渐变+纹理的大图,在 (120,20) 处挖洞抹白,
    /// 小图取挖洞前的原始内容,边缘连续性匹配应找回该位置
    #[test]
    fn slider_solver_finds_synthetic() {
        let big_w = 500u32;
        let big_h = 190u32;
        let sw = 70u32;
        let sh = 70u32;
        let target_x = 120u32;
        let target_y = 20u32;

        // 平滑非周期纹理背景:粗网格随机 + 双线性插值(模拟真实照片的连续性)
        let mut big = image::RgbImage::new(big_w, big_h);
        let gw = 16usize;
        let gh = 8usize;
        let mut grid = vec![[0u8; 3]; gw * gh];
        let mut seed: u32 = 0x1234_5678;
        for cell in grid.iter_mut() {
            for ch in cell.iter_mut() {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                *ch = (seed % 256) as u8;
            }
        }
        let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
        for y in 0..big_h {
            for x in 0..big_w {
                let fx = x as f64 / big_w as f64 * (gw - 1) as f64;
                let fy = y as f64 / big_h as f64 * (gh - 1) as f64;
                let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(gw - 1), (y0 + 1).min(gh - 1));
                let (tx, ty) = (fx - x0 as f64, fy - y0 as f64);
                let mut px = [0u8; 3];
                for c in 0..3 {
                    let v = lerp(
                        lerp(
                            grid[y0 * gw + x0][c] as f64,
                            grid[y0 * gw + x1][c] as f64,
                            tx,
                        ),
                        lerp(
                            grid[y1 * gw + x0][c] as f64,
                            grid[y1 * gw + x1][c] as f64,
                            tx,
                        ),
                        ty,
                    );
                    px[c] = v as u8;
                }
                big.put_pixel(x, y, image::Rgb(px));
            }
        }
        // 挖洞前裁剪小图
        let mut small = image::RgbImage::new(sw, sh);
        for y in 0..sh {
            for x in 0..sw {
                small.put_pixel(x, y, *big.get_pixel(target_x + x, target_y + y));
            }
        }
        // 把大图中目标区域抹白(模拟缺口)
        for y in target_y..target_y + sh {
            for x in target_x..target_x + sw {
                big.put_pixel(x, y, image::Rgb([235, 235, 235]));
            }
        }

        let (x, y, score) =
            SliderSolver::find_gap(&big, &small, 30, 450, Some(target_y as i32), 3, 3);
        println!(
            "合成测试: 找到位置 x={} y={} score={:.2} (期望 x={} y={})",
            x, y, score, target_x, target_y
        );
        assert!((x as i32 - target_x as i32).abs() <= 2, "X 偏移太大");
        assert!((y as i32 - target_y as i32).abs() <= 2, "Y 偏移太大");
    }

    #[test]
    fn slider_solver_handles_real_captcha() {
        // 用真实的 meml.xyz captcha 测试(从 HAR 提取,标准答案 value=199, height=21)
        use std::path::Path;
        let big_path = Path::new("real_big.png");
        let small_path = Path::new("real_small.png");
        if !big_path.exists() || !small_path.exists() {
            eprintln!("跳过:需要 real_big.png 和 real_small.png (从 HAR 提取)");
            return;
        }
        let big_img = image::open(big_path).unwrap().to_rgb8();
        let small_img = image::open(small_path).unwrap().to_rgb8();
        let (x, y, score) = SliderSolver::find_gap(&big_img, &small_img, 30, 450, Some(21), 3, 3);
        println!(
            "真实 captcha: 找到位置 x={} y={} score={:.2} (HAR 期望 value=199)",
            x, y, score
        );
        assert!(
            (x as i32 - 199).abs() <= 2,
            "X 偏移太大: 得到 {}, 期望 199",
            x
        );
        assert!((y as i32 - 21).abs() <= 2, "Y 偏移太大: 得到 {}, 期望 21", y);
    }
}
