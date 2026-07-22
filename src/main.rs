//! `icp_beian_api` 命令行入口 — **纯 Rust,无 Python 依赖**
//!
//! 用法:
//! ```text
//! # 启动 HTTP 服务(默认 0.0.0.0:8080)
//! icp_beian_api serve
//!
//! # 自定义端口
//! icp_beian_api serve --port 9000 --bind 127.0.0.1
//!
//! # 一次性 CLI 查询
//! icp_beian_api query --type domain --keyword meml.xyz
//! icp_beian_api query --type app --keyword 微信
//! icp_beian_api query --type mini_prog --keyword 美团
//! icp_beian_api query --type fast_prog --keyword xxx
//! ```

use icp_beian_api::{
    BeianClient, CaptchaSolver, ManualSolver, RemoteSolver, RemoteSolverConfig, Result,
    SearchType, SliderConfig, SliderSolver,
};
use std::sync::Arc;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .without_time()
        .with_ansi(true)
        .compact()
        .init();

    if let Err(e) = real_main().await {
        eprintln!(" ✘ {}", e);
        std::process::exit(1);
    }
}

async fn real_main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("serve");
    let rest = args.get(2..).unwrap_or(&[]);

    match cmd {
        "serve" => cmd_serve(rest).await,
        "query" => cmd_query(rest).await,
        "version" | "-V" | "--version" => {
            println!("icp_beian_api {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        _ => {
            print_help();
            Ok(())
        }
    }
}

fn print_help() {
    println!(
        "icp_beian_api v{}  (纯 Rust,无 Python 依赖)\n\n\
用法:\n  \
icp_beian_api serve [--bind ADDR] [--port N] [--solver {{slider|remote|manual}}]\n                          [--remote-endpoint URL]\n  \
icp_beian_api query --type {{domain|app|mini_prog|fast_prog}} --keyword KEYWORD\n                         [--page-num N] [--page-size N]\n  \
icp_beian_api version\n",
        env!("CARGO_PKG_VERSION"),
    );
}

// ────────────────────────────────────────────────────────────────
// solver 构造(纯 Rust)
// ────────────────────────────────────────────────────────────────

#[derive(Default)]
struct SolverOpts {
    solver: String,
    remote_endpoint: Option<String>,
    remote_auth: Option<String>,
    slider_track_left: Option<i32>,
    slider_track_right: Option<i32>,
}

fn build_solver_from_opts(opts: &SolverOpts) -> Result<Arc<dyn CaptchaSolver>> {
    match opts.solver.as_str() {
        "slider" | "" | "auto" => {
            let mut cfg = SliderConfig::default();
            if let Some(v) = opts.slider_track_left {
                cfg.track_left = v as u32;
            }
            if let Some(v) = opts.slider_track_right {
                cfg.max_offset = v as u32;
            }
            // 单一 SliderSolver 处理所有滑块验证码
            Ok(Arc::new(SliderSolver::new(cfg)))
        }
        "remote" => {
            let endpoint = opts.remote_endpoint.clone().ok_or_else(|| {
                icp_beian_api::Error::BadRequest("--remote-endpoint 必填".to_string())
            })?;
            let mut cfg = RemoteSolverConfig::new(endpoint);
            if let Some(a) = &opts.remote_auth {
                cfg = cfg.with_auth(a.clone());
            }
            Ok(Arc::new(RemoteSolver::new(cfg)?))
        }
        "manual" => Ok(Arc::new(ManualSolver::new())),
        _ => Ok(Arc::new(SliderSolver::with_default())),
    }
}

fn parse_solver_opts(argv: &[String]) -> SolverOpts {
    let mut opts = SolverOpts {
        solver: "slider".to_string(),
        ..Default::default()
    };
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        match a {
            "--solver" => {
                if let Some(v) = argv.get(i + 1) {
                    opts.solver = v.clone();
                    i += 1;
                }
            }
            "--remote-endpoint" => {
                if let Some(v) = argv.get(i + 1) {
                    opts.remote_endpoint = Some(v.clone());
                    i += 1;
                }
            }
            "--remote-auth" => {
                if let Some(v) = argv.get(i + 1) {
                    opts.remote_auth = Some(v.clone());
                    i += 1;
                }
            }
            "--slider-track-left" => {
                if let Some(v) = argv.get(i + 1) {
                    if let Ok(n) = v.parse() {
                        opts.slider_track_left = Some(n);
                    }
                    i += 1;
                }
            }
            "--slider-track-right" => {
                if let Some(v) = argv.get(i + 1) {
                    if let Ok(n) = v.parse() {
                        opts.slider_track_right = Some(n);
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    opts
}

// ────────────────────────────────────────────────────────────────
// serve 子命令
// ────────────────────────────────────────────────────────────────

struct ServeOpts {
    bind: String,
    port: u16,
    solver_opts: SolverOpts,
}

fn parse_serve_opts(argv: &[String]) -> ServeOpts {
    let mut out = ServeOpts {
        bind: "0.0.0.0".to_string(),
        port: 8080,
        solver_opts: parse_solver_opts(argv),
    };
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        match a {
            "--bind" => {
                if let Some(v) = argv.get(i + 1) {
                    out.bind = v.clone();
                    i += 1;
                }
            }
            "--port" => {
                if let Some(v) = argv.get(i + 1) {
                    if let Ok(p) = v.parse() {
                        out.port = p;
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

async fn cmd_serve(argv: &[String]) -> Result<()> {
    let opts = parse_serve_opts(argv);
    let solver = build_solver_from_opts(&opts.solver_opts)?;
    let client = Arc::new(BeianClient::with_solver(solver));
    let bind = format!("{}:{}", opts.bind, opts.port);
    icp_beian_api::server::serve(client, &bind).await
}

// ────────────────────────────────────────────────────────────────
// query 子命令
// ────────────────────────────────────────────────────────────────

struct QueryOpts {
    r#type: Option<String>,
    keyword: Option<String>,
    page_num: i32,
    page_size: i32,
}

fn parse_query_opts(argv: &[String]) -> QueryOpts {
    let mut out = QueryOpts {
        r#type: None,
        keyword: None,
        page_num: 0,
        page_size: 20,
    };
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        match a {
            "--type" => {
                if let Some(v) = argv.get(i + 1) {
                    out.r#type = Some(v.clone());
                    i += 1;
                }
            }
            "--keyword" => {
                if let Some(v) = argv.get(i + 1) {
                    out.keyword = Some(v.clone());
                    i += 1;
                }
            }
            "--page-num" => {
                if let Some(v) = argv.get(i + 1) {
                    if let Ok(n) = v.parse() {
                        out.page_num = n;
                    }
                    i += 1;
                }
            }
            "--page-size" => {
                if let Some(v) = argv.get(i + 1) {
                    if let Ok(n) = v.parse() {
                        out.page_size = n;
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

async fn cmd_query(argv: &[String]) -> Result<()> {
    let opts = parse_query_opts(argv);
    let kw = opts
        .keyword
        .as_deref()
        .ok_or_else(|| icp_beian_api::Error::BadRequest("缺少 --keyword".to_string()))?;
    let type_str = opts
        .r#type
        .as_deref()
        .ok_or_else(|| icp_beian_api::Error::BadRequest("缺少 --type".to_string()))?;
    let stype: SearchType = type_str.parse()?;

    // 默认纯 Rust 滑块求解器
    let solver: Arc<dyn CaptchaSolver> = Arc::new(SliderSolver::with_default());
    let client = BeianClient::with_solver(solver);

    let resp = client.query(kw, stype, opts.page_num, opts.page_size).await?;
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(())
}
