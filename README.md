# icp_beian_api

> **工业和信息化部 ICP 备案查询 API — Rust 实现**
>
> 支持 **网站 / APP / 小程序 / 快应用** 四种备案类型的统一查询,内置 **滑块验证码自动过码** 方案。

[![Rust](https://img.shields.io/badge/Rust-1.75%2B-orange)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

---

## 目录

- [项目特色](#项目特色)
- [支持能力](#支持能力)
- [架构概览](#架构概览)
- [快速开始](#快速开始)
- [Docker 部署](#docker-部署)
- [HTTP API 文档](#http-api-文档)
- [CLI 用法](#cli-用法)
- [作为 Rust 库使用](#作为-rust-库使用)
- [验证码过码方案](#验证码过码方案)
- [常见问题](#常见问题)
- [项目结构](#项目结构)
- [开发与测试](#开发与测试)
- [免责声明](#免责声明)

---

## 项目特色

- ✅ **纯协议实现**:不依赖浏览器、无 Selenium/Playwright,可在无头容器中直接运行
- ✅ **四种备案类型**:网站 / APP / 小程序 / 快应用,统一调用入口
- ✅ **滑块验证码自动过码**:内建纯 Rust 边缘连续性匹配求解器,可插拔远程打码平台
- ✅ **Token 自动管理**:内置 `/auth` 获取 + `/auth/refresh` 续约 + 软过期策略
- ✅ **HTTP 服务**:开箱即用的 axum 服务器,统一 JSON 响应壳
- ✅ **CLI 命令行**:一次性查询,适合批处理
- ✅ **MIT 协议**

---

## 支持能力

| 备案类型 | `serviceType` | 关键词示例 | 返回关键字段 |
|---------|---------------|-----------|--------------|
| 网站    | `1`           | 域名/主办单位 | domain, serviceLicence, unitName, natureName, limitAccess |
| APP     | `6`           | APP 名称/主办单位 | serviceName, version, mainUnitAddress, leaderName |
| 小程序  | `7`           | 小程序名称/主办单位 | serviceName, mainUnitAddress, contentTypeName |
| 快应用  | `8`           | 快应用名称/主办单位 | serviceName, version, mainUnitAddress |

**底层 API**: `https://hlwicpfwc.miit.gov.cn/icpproject_query/api`

---

## 架构概览

```
                ┌──────────────────┐
                │   HTTP API 客户端 │  axum (可选)
                └────────┬─────────┘
                         │
                ┌────────▼─────────┐
                │   BeianClient    │  token 缓存 + 自动续约
                └────────┬─────────┘
                         │
        ┌────────────────┼────────────────┐
        │                │                │
┌───────▼──────┐ ┌───────▼──────┐ ┌───────▼──────┐
│ /auth (MD5)  │ │getCheckImage │ │ /queryByCond │
│ 获取 token   │ │ Point 滑块   │ │  备案查询    │
└──────────────┘ └──────┬───────┘ └──────────────┘
                        │
              ┌─────────▼─────────┐
              │ CaptchaSolver     │  可插拔
              │  - SliderSolver   │  (纯 Rust 边缘连续性匹配)
              │  - RemoteSolver   │  (HTTP 打码平台)
              │  - ManualSolver   │  (人工模式)
              └───────────────────┘
```

---

## 快速开始

### 1. 编译

```bash
git clone <your-repo>
cd icp_beian_api
cargo build --release
```

二进制位置:`target/release/icp_beian_api.exe` (Windows) / `target/release/icp_beian_api` (Linux/macOS)

### 2. 启动 HTTP 服务(默认纯 Rust 滑块求解器)

```bash
./target/release/icp_beian_api serve --port 8080
```

### 3. 查询备案

```bash
# 网站备案
curl "http://127.0.0.1:8080/api/v1/query/domain/baidu.com?page_num=0&page_size=10"

# APP 备案(POST)
curl -X POST http://127.0.0.1:8080/api/v1/query \
  -H "Content-Type: application/json" \
  -d '{"keyword":"微信","type":"app","page_size":10}'

# 小程序
curl "http://127.0.0.1:8080/api/v1/query/mini_prog/美团"

# 快应用
curl "http://127.0.0.1:8080/api/v1/query/fast_prog/示例"
```

### 4. CLI 单次查询

```bash
./target/release/icp_beian_api query \
  --type domain \
  --keyword baidu.com \
  --solver slider
```

---

## Docker 部署

镜像基于 **`scratch`**,只包含一个静态 musl 二进制 + CA 证书:**无 shell、无 libc、无包管理器**。
拉取体积约 **1.8 MB**,是本项目"纯协议实现"优势的直接体现 —— 不需要 Chromium/Selenium/Playwright。

### 构建

```bash
docker build -t icp-beian-api:latest .
```

构建阶段用 `rust:alpine`(原生 musl 目标,静态链接),运行时阶段拷贝二进制到 `scratch`。
amd64 / arm64 自动适配,无需交叉编译工具链。

### 运行

```bash
docker run -d --name icp-beian-api \
  -p 8080:8080 \
  -e RUST_LOG=info \
  icp-beian-api:latest
```

### Docker Compose

```bash
docker compose up -d --build
docker compose ps
docker compose logs -f
```

### 端口与日志

| 变量 | 默认 | 说明 |
|------|------|------|
| `RUST_LOG` | `info` | 日志级别(`error`/`warn`/`info`/`debug`/`trace`) |

端口通过命令行参数控制(容器默认 `CMD ["serve"]`,监听 `0.0.0.0:8080`):

```bash
# 改用 9000 端口
docker run -d -p 9000:9000 icp-beian-api:latest serve --port 9000
```

### 镜像体积构成

| 组成 | 大小 |
|------|------|
| 静态二进制 | 3.3 MB |
| CA 证书包(rustls 校验 `beian.miit.gov.cn` 用) | 179 KB |
| **拉取体积(压缩后)** | **≈ 1.8 MB** |

### 容器特性

- **非 root 运行**:`USER 65534:65534`,并已 `cap_drop: ALL` + `no-new-privileges`(compose 中默认开启)
- **零辅助程序**:镜像内只有业务二进制,不额外编译任何探测工具
- **无需挂载卷**:所有状态在内存中,容器可随时销毁重建
- **无需调优 `--shm-size`**:纯协议过码,不启动浏览器
- **自动出网**:musl 自带 DNS 解析器,直连工信部接口,无需额外网络配置

### 健康探测

`scratch` 镜像内没有 shell、`curl`、`wget`,因此不配置容器内 `HEALTHCHECK`。
服务自带的 `/healthz` 供外部探测:

```bash
curl -fsS http://127.0.0.1:8080/healthz   # {"status":"ok","version":"0.1.1"}
```

编排层(K8s / 负载均衡 / 外部监控)直接 GET 该地址即可;若你更在意容器自检,
可把运行阶段基础镜像换成 `alpine` 并使用 busybox 的 `wget` 做 `HEALTHCHECK`(镜像约多 4 MB)。

### 常用运维命令

```bash
docker exec icp-beian-api /app/icp_beian_api version
docker logs -f icp-beian-api
```

---

## HTTP API 文档

> 所有响应统一为: `{ "code": 0, "data": ..., "msg": null }`
> 错误时 `code != 0`,`msg` 为错误描述。
> 以下示例假设服务运行在 `http://127.0.0.1:8080`,以查询 `baidu.com` 为例。

### 健康检查

```bash
curl http://127.0.0.1:8080/healthz
```

响应:
```json
{ "status": "ok", "version": "0.1.0" }
```

### 支持的查询类型

```bash
curl http://127.0.0.1:8080/api/v1/types
```

响应:
```json
{
  "code": 0,
  "data": [
    { "type": "domain",    "label": "网站",   "service_code": 1 },
    { "type": "app",       "label": "APP",    "service_code": 6 },
    { "type": "mini_prog", "label": "小程序", "service_code": 7 },
    { "type": "fast_prog", "label": "快应用", "service_code": 8 }
  ]
}
```

### 查询备案(GET)

```http
GET /api/v1/query/{type}/{keyword}?page_num=0&page_size=20
```

| 参数      | 必填 | 说明 |
|----------|------|------|
| `type`   | ✓    | `domain` / `app` / `mini_prog` / `fast_prog` |
| `keyword`| ✓    | 域名 / 主办单位名 / APP 名称 |
| `page_num`| ✗   | 默认 0 |
| `page_size`| ✗  | 默认 20,范围 1-100 |

示例(查询 baidu.com 网站备案):

```bash
curl "http://127.0.0.1:8080/api/v1/query/domain/baidu.com?page_num=0&page_size=20"
```

真实响应:

```json
{
  "code": 0,
  "data": {
    "search_type": "domain",
    "keyword": "baidu.com",
    "page_num": 0,
    "page_size": 20,
    "total": 1,
    "records": [
      {
        "service_licence": "京ICP证030173号-1",
        "main_licence": "京ICP证030173号",
        "unit_name": "北京百度网讯科技有限公司",
        "nature_name": "企业",
        "nature_id": null,
        "limit_access": "",
        "domain": "baidu.com",
        "service_name": null,
        "version": null,
        "leader_name": "",
        "main_unit_address": null,
        "content_type_name": "",
        "update_record_time": "2019-05-16 16:06:21",
        "main_id": 282751,
        "service_id": 0,
        "domain_id": 10000245113,
        "raw": { /* 工信部返回的完整原始 JSON */ }
      }
    ]
  }
}
```

### 查询备案(POST)

```bash
curl -X POST http://127.0.0.1:8080/api/v1/query \
  -H "Content-Type: application/json" \
  -d '{"keyword":"baidu.com","type":"domain","page_num":0,"page_size":20}'
```

响应结构与 GET 完全一致。

### 获取滑块验证码挑战(人工过码用)

```bash
curl http://127.0.0.1:8080/api/v1/captcha
```

响应(`bg_data_url` / `slider_data_url` 可直接放进 `<img src>` 做前端人工过码):

```json
{
  "code": 0,
  "data": {
    "session_id": "f47ac10b-58cc-4372-a567-0e02b2c3d479",
    "uuid": "d132a9d0758a4f3891e90417349d5e92",
    "bg_image": "<base64 PNG>",
    "slider_image": "<base64 PNG>",
    "bg_data_url": "data:image/png;base64,...",
    "slider_data_url": "data:image/png;base64,...",
    "slider_y": 21
  }
}
```

### 提交滑块 X 距离

```bash
curl -X POST http://127.0.0.1:8080/api/v1/captcha/check \
  -H "Content-Type: application/json" \
  -d '{"session_id":"f47ac10b-58cc-4372-a567-0e02b2c3d479","x":199}'
```

响应:

```json
{
  "code": 0,
  "data": {
    "sign": "eyJ0eXBlIjozLCJleHR...",
    "uuid": "d132a9d0758a4f3891e90417349d5e92"
  }
}
```

> 返回的 `sign` 在 5 分钟内可用于查询接口。`/api/v1/query*` 系列接口内部已自动完成"取挑战 → 识别 → 校验"全流程,通常无需手动调用这两个接口。

---

## CLI 用法

### `serve` — 启动 HTTP 服务

```bash
icp_beian_api serve [OPTIONS]
```

| 参数 | 默认 | 说明 |
|------|------|------|
| `--bind ADDR` | `0.0.0.0` | 绑定地址 |
| `--port N` | `8080` | 端口 |
| `--solver` | `slider` | 求解器: `slider` (纯 Rust 边缘匹配) / `remote` / `manual` |
| `--remote-endpoint URL` | - | (remote) 远程打码 endpoint |
| `--remote-auth HEADER` | - | (remote) Authorization 头 |
| `--slider-track-left N` | `30` | (slider) 缺口水平搜索左边界 |
| `--slider-track-right N` | `450` | (slider) 缺口水平搜索右边界 |

示例:
```bash
# 默认纯 Rust 滑块求解器
icp_beian_api serve --port 8080

# 远程打码平台
icp_beian_api serve --solver remote \
  --remote-endpoint http://my-captcha-service/api/solve \
  --remote-auth "Bearer xxx"

# 调整纯 Rust 边缘匹配搜索范围
icp_beian_api serve --solver slider \
  --slider-track-left 60 --slider-track-right 280
```

### `query` — 单次查询

```bash
icp_beian_api query --type <TYPE> --keyword <KEYWORD> [OPTIONS]
```

| 参数 | 必填 | 说明 |
|------|------|------|
| `--type` | ✓ | `domain` / `app` / `mini_prog` / `fast_prog` |
| `--keyword` | ✓ | 查询关键词 |
| `--page-num N` | ✗ | 页码,默认 0 |
| `--page-size N` | ✗ | 每页大小,默认 20 |
| `--solver ...` | ✗ | 求解器: `slider` / `remote` / `manual` |

## 作为 Rust 库使用

在 `Cargo.toml` 中:
```toml
[dependencies]
icp_beian_api = { path = "..." }
```

### 最小示例

```rust
use icp_beian_api::{BeianClient, SearchType, SliderSolver};
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1. 选择求解器(此处用纯 Rust 滑块)
    let solver = Arc::new(SliderSolver::with_default());

    // 2. 构造客户端
    let client = BeianClient::with_solver(solver);

    // 3. 查询
    let resp = client
        .query("baidu.com", SearchType::Domain, 0, 20)
        .await?;

    println!("total = {}", resp.total);
    for r in resp.records {
        println!("{:?}", r);
    }
    Ok(())
}
```

### 自定义求解器

实现 `CaptchaSolver` trait 即可:

```rust
use async_trait::async_trait;
use icp_beian_api::{CaptchaSolver, SliderChallenge, Result};

pub struct MySolver;

#[async_trait]
impl CaptchaSolver for MySolver {
    async fn solve(&self, challenge: &SliderChallenge) -> Result<u32> {
        // 在此处接入你自家的打码服务,返回滑块 X 距离(像素)
        todo!()
    }
}
```

### 启动 HTTP 服务(在二进制里)

```rust
use icp_beian_api::{BeianClient, SliderSolver};
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let solver = Arc::new(SliderSolver::with_default());
    let client = Arc::new(BeianClient::with_solver(solver));
    icp_beian_api::server::serve(client, "0.0.0.0:8080").await?;
    Ok(())
}
```

---

## 验证码过码方案

本项目针对工信部 **滑块验证码**(缺口方块 + 拼图)提供 **3 种纯 Rust 求解器**,**零外部依赖**:

### 1. `SliderSolver` (默认,纯 Rust)

- **零外部依赖**(只需 `image` crate)
- **边缘连续性匹配**:背景图中的缺口是被抹成纯色的方块,直接模板匹配不可靠;改为比较拼图四条边内侧像素带与大图缺口外侧像素带的颜色连续性,差值最小处即缺口位置(已在真实验证码上验证,误差 ≤2px)
- 利用服务端返回的 `height` 字段约束 Y 方向搜索,速度快且抗干扰
- 客户端内置 **最多 5 次自动重试**,单次识别失误不影响整体成功率

**精度调优**:
- 调整 `track_left` / `track_right` 缩小水平搜索范围
- 调整 `border_band` 改变边缘比较带宽度(默认 3px)

### 2. `RemoteSolver` (远程打码平台,纯 Rust HTTP)

- 通过 HTTP 调用外部打码服务
- 适合已对接 2captcha / yescaptcha / 自建平台的场景
- 请求体:`{ "kind": "slider", "big_image", "small_image", "height" }`
- 响应:`{ "x": <滑块 X 距离> }`

### 3. `ManualSolver` (人工模式,纯 Rust)

- 通过 HTTP `/api/v1/captcha` 把挑战返回前端
- 用户在前端拖动后,把 X 距离 POST 到 `/api/v1/captcha/check`
- 适合人工介入或临时调试

**默认配置使用 `SliderSolver`,纯 Rust,无 Python 依赖。**

### 关于实际打码精度

- ✅ **真实验证码验证通过**:边缘连续性匹配在工信部真实滑块图上定位误差 ≤2px(与 HAR 抓包的标准答案一致)
- ✅ **端到端实测通过**:`auth → getCheckImagePoint → 求解 → checkImage → queryByCondition` 全流程自动完成
- 📈 **生产推荐**:对成功率要求极高的场景,可接 `RemoteSolver` 指向自家打码服务;对低频调试场景,可使用 `ManualSolver` 通过前端人工介入

---

## 常见问题

### Q: `error sending request: client error (Connect)` 或连接超时?

**A**: 网络问题。建议:
1. 检查是否能访问 `https://hlwicpfwc.miit.gov.cn`
2. 代理配置:设置 `HTTPS_PROXY=http://your-proxy:port` 环境变量后 `reqwest` 会自动使用
3. 在企业网络/校园网中可能需要先登录认证

### Q: 一直返回 `401 请求非法,已阻止,请及时刷新页面`?

**A**:
- 可能触发频率限制,降低并发或增加间隔
- 检查 User-Agent 是否被服务端识别为爬虫
- 确保请求头里有正确的 `Referer` 和 `Origin`

### Q: 模板匹配找不到缺口?

**A**: 调整搜索范围:
```bash
icp_beian_api serve --solver slider \
  --slider-track-left 60 \
  --slider-track-right 300
```

### Q: 验证码匹配精度不够?

**A**:
- 客户端已内置最多 5 次自动重试,单次识别失误不影响整体成功率
- 生产环境如对成功率要求极高,推荐接入远程打码平台:
  ```bash
  icp_beian_api serve --solver remote \
    --remote-endpoint http://your-service/solve \
    --remote-auth "Bearer xxx"
  ```
- 或者通过 `/api/v1/captcha` + `/api/v1/captcha/check` 实现人工/前端介入

### Q: 报错 `token 失效`?

**A**: 内部会自动尝试 `/auth/refresh`;若连续失败,会重新 `acquire_token`。如果仍然失败,通常是 IP 被临时封禁。

### Q: 想批量查询?

建议:
- 单机单线程,每分钟不超过 30 次
- 多机分布式时,每个 IP 单独轮询
- 不要用代理池(工信部对代理 IP 敏感)

---

## 项目结构

```
icp_beian_api/
├── Cargo.toml                  # 依赖 + 元信息
├── Dockerfile                  # 多阶段构建(rust:alpine → scratch)
├── docker-compose.yml          # 一键编排
├── .dockerignore              # 构建上下文裁剪
├── README.md                   # 本文件
└── src/
    ├── main.rs                 # CLI 入口(serve / query / version)
    ├── lib.rs                  # 库导出
    ├── error.rs                # 统一错误类型
    ├── crypto.rs               # MD5(authKey)
    ├── captcha.rs              # 验证码求解器(Slider / Remote / Manual)
    ├── client.rs               # BeianClient:token + 验证码 + 查询
    ├── server.rs               # axum HTTP 服务
    └── types.rs                # 数据结构(SearchType / BeianRecord / ...)
```

---

## 开发与测试

### 单元测试

```bash
cargo test --lib
```

测试覆盖:
- MD5 与 HAR 抓包值一致(authKey)
- 合成图缺口定位(边缘连续性匹配)
- 真实验证码图定位(HAR 提取,断言 x=199±2)

### 运行检查

```bash
cargo check
cargo clippy
cargo fmt
```

### Release 编译

```bash
cargo build --release
strip target/release/icp_beian_api  # Linux/macOS
```

产物约 2.5MB(`opt-level="z"` + fat LTO + strip + panic=abort)。

### 发布流程(GitHub Actions)

`.github/workflows/release.yml` 使用 Google 的 [release-please](https://github.com/googleapis/release-please-action):

1. 按 [Conventional Commits](https://www.conventionalcommits.org/) 规范提交(`feat:` / `fix:` / `docs:` 等)
2. push 到 `main` 后,release-please 自动维护一个 **Release PR**(自动汇总 commit 生成 CHANGELOG、递增版本号)
3. 合并 Release PR → 自动打 tag、创建 GitHub Release(正文为 commit 摘要)
4. 随后自动编译 **5 个平台** 并附加到该 Release:
   - `linux-x86_64` / `linux-aarch64` (tar.gz)
   - `windows-x86_64` (zip)
   - `macos-x86_64` / `macos-aarch64` (tar.gz)

---

## 技术细节

### 协议时序

```
1. POST /auth
   body: authKey=md5("testtest"+ts), timeStamp=ts
   → { bussiness, refresh, expire=300000 }

2. POST /image/getCheckImagePoint
   headers: Token: <bussiness>
   body: { clientUid: "point-<uuid>" }
   → { bigImage, smallImage, uuid, height }

3. 解码图片 + 边缘连续性匹配缺口 X(拼图像素与大图缺口外侧像素颜色连续)

4. POST /image/checkImage
   headers: Token: <bussiness>
   body: { key: uuid, value: "<X>" }   // 无加密
   → { params: "<sign JWT>" }

5. POST /icpAbbreviateInfo/queryByCondition
   headers: token, sign, uuid, Content-Type: application/json
   body: { pageNum, pageSize, unitName, serviceType }
   → { params: { list: [...], total } }
```

### Token 缓存策略

- `/auth` 返回的 token 默认 5 分钟过期
- 内部缓存 + 60 秒提前量(可在 `ClientConfig::refresh_skew_secs` 配置)
- 401/403 时自动 `/auth/refresh`,失败则重新 `/auth`

### 加密原语

- **MD5**:`md-5` crate,用于 `authKey`
- **Base64**:`base64` crate,用于解码验证码图片
- 现行协议下 `checkImage` 为明文 JSON,**无需 AES**

---

## 免责声明

本项目仅作为公开政务数据的查询封装,所有查询结果均来自工业和信息化部官方公开接口 `https://beian.miit.gov.cn`。

- 请勿用于商业爬虫、数据转售或任何违法用途
- 请遵守工信部网站的服务条款和 robots.txt
- 请控制查询频率,避免对公共服务造成负担
- 项目作者不承担因使用本项目产生的任何法律责任

---

## License

MIT License — 详见 [LICENSE](LICENSE) 文件。

---

## 参考资料

- 工信部备案管理系统:https://beian.miit.gov.cn
- ICPQuery 参考项目:https://github.com/SocialSisterYi/ICPQuery
- 工信部 ICP 备案查询 API 协议分析(2020):https://blog.csdn.net/spiritedaway1106/article/details/110480146
