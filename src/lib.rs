//! # icp_beian_api
//!
//! 工业和信息化部 ICP 备案查询 API 的 Rust 实现(滑块验证码版)。
//!
//! 支持查询四种备案类型:
//! - 网站 (Domain)
//! - APP
//! - 小程序 (MiniProg)
//! - 快应用 (FastProg)
//!
//! ## 快速开始
//!
//! ```no_run
//! use icp_beian_api::{BeianClient, SearchType, SliderSolver};
//! use std::sync::Arc;
//!
//! #[tokio::main]
//! async fn main() -> icp_beian_api::Result<()> {
//!     let solver = Arc::new(SliderSolver::with_default());
//!     let client = BeianClient::with_solver(solver);
//!     let results = client
//!         .query("baidu.com", SearchType::Domain, 0, 20)
//!         .await?;
//!     println!("{}", serde_json::to_string_pretty(&results)?);
//!     Ok(())
//! }
//! ```
//!
//! ## 启动 HTTP 服务
//!
//! ```text
//! $ icp_beian_api serve --port 8080
//! ```

pub mod captcha;
pub mod client;
pub mod crypto;
pub mod error;
pub mod server;
pub mod types;

pub use captcha::{
    CaptchaSolver, ManualSolver, RemoteSolver, RemoteSolverConfig, SliderChallenge, SliderConfig,
    SliderSolver,
};
pub use client::{BeianClient, ClientConfig, API_BASE};
pub use error::{Error, Result};
pub use types::{BeianRecord, QueryResponse, SearchType};
