//! 工业和信息化部 ICP 备案查询客户端
//!
//! 基于 HAR 抓包的真实协议:
//!
//! 1. `POST /auth`              → 获取 token (md5("test"+"test"+ts))
//! 2. `POST /image/getCheckImagePoint` → 滑块验证码 (bigImage + smallImage + uuid + height)
//!    body: `{"clientUid": "point-<uuid>"}`
//! 3. 求解 X 距离(边缘连续性匹配)
//! 4. `POST /image/checkImage`  body: `{"key":uuid, "value":"<X>"}` → 返回 sign (JWT)
//! 5. `POST /icpAbbreviateInfo/queryByCondition` headers: `token, sign, uuid` → 返回数据
//!
//! body 字段:`{pageNum, pageSize, unitName, serviceType}` (HAR 中是字符串,但我们也接受整数)

use crate::captcha::{CaptchaSolver, SliderChallenge};
use crate::crypto::md5_hex;
use crate::error::{Error, Result};
use crate::types::{
    ApiEnvelope, AuthParams, BeianRecord, QueryResponse, SearchType, SliderParams,
};
use parking_lot::Mutex;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

pub const API_BASE: &str = "https://hlwicpfwc.miit.gov.cn/icpproject_query/api";

const DEFAULT_ACCOUNT: &str = "test";
const DEFAULT_SECRET: &str = "test";

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36 Edg/150.0.0.0";

#[derive(Debug, Clone)]
struct Session {
    token: String,
    refresh: String,
    expires_at_ms: u64,
}

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub api_base: String,
    pub user_agent: String,
    pub timeout: Duration,
    pub refresh_skew_secs: u64,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            api_base: API_BASE.to_string(),
            user_agent: USER_AGENT.to_string(),
            timeout: Duration::from_secs(20),
            refresh_skew_secs: 60,
        }
    }
}

pub struct BeianClient {
    config: ClientConfig,
    http: reqwest::Client,
    session: Mutex<Option<Session>>,
    solver: Arc<dyn CaptchaSolver>,
}

impl std::fmt::Debug for BeianClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BeianClient")
            .field("config", &self.config)
            .field("has_session", &self.session.lock().is_some())
            .finish()
    }
}

impl BeianClient {
    pub fn new() -> Self {
        Self::with_solver(Arc::new(crate::captcha::ManualSolver::new()))
    }

    pub fn with_solver(solver: Arc<dyn CaptchaSolver>) -> Self {
        Self::with_config(ClientConfig::default(), solver)
    }

    pub fn with_config(config: ClientConfig, solver: Arc<dyn CaptchaSolver>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .cookie_store(true)
            .user_agent(config.user_agent.clone())
            .build()
            .expect("构建 reqwest client 失败");
        Self {
            config,
            http,
            session: Mutex::new(None),
            solver,
        }
    }

    /// 完整查询流程
    pub async fn query(
        &self,
        keyword: &str,
        search_type: SearchType,
        page_num: i32,
        page_size: i32,
    ) -> Result<QueryResponse> {
        self.ensure_token(false).await?;

        // 纯图像匹配存在个位数失败率,失败时换新挑战重试
        const MAX_ATTEMPTS: u32 = 5;
        let mut last_err = None;
        for attempt in 1..=MAX_ATTEMPTS {
            let challenge = self.fetch_captcha().await?;
            let attempt_result = async {
                let x: u32 = self.solver.solve(&challenge).await?;
                self.check_captcha(&challenge, x).await
            }
            .await;
            match attempt_result {
                Ok(sign) => {
                    return self
                        .query_records(keyword, search_type, page_num, page_size, &challenge.uuid, &sign)
                        .await;
                }
                Err(e) => {
                    warn!("验证码失败(第 {}/{} 次): {}", attempt, MAX_ATTEMPTS, e);
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| Error::captcha("验证码多次校验失败")))
    }

    /// 获取滑块验证码挑战
    pub async fn fetch_captcha(&self) -> Result<SliderChallenge> {
        let session = self.ensure_session_clone()?;
        let url = format!("{}/image/getCheckImagePoint", self.config.api_base);
        let resp = self
            .http
            .post(&url)
            .header("Token", &session.token)
            .header("Referer", "https://beian.miit.gov.cn/")
            .header("Origin", "https://beian.miit.gov.cn")
            .json(&json!({ "clientUid": format!("point-{}", uuid::Uuid::new_v4()) }))
            .send()
            .await?;

        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(Error::other(format!(
                "captcha 接口 HTTP {}: {}",
                status,
                body_text.chars().take(200).collect::<String>()
            )));
        }
        let envelope: ApiEnvelope<SliderParams> = serde_json::from_str(&body_text)
            .map_err(|e| Error::other(format!("captcha JSON 解析失败: {}", e)))?;

        if envelope.code != 200 {
            if envelope.code == 401 || envelope.code == 403 {
                warn!("captcha 接口 {} 401/403,刷新 token", envelope.code);
                self.refresh_or_acquire_token().await?;
                return Box::pin(self.fetch_captcha()).await;
            }
            return Err(Error::Api {
                code: envelope.code,
                msg: envelope.msg.unwrap_or_default(),
            });
        }
        let p = envelope.params.ok_or_else(|| Error::other("getCheckImagePoint 响应缺少 params"))?;
        if p.big_image.is_empty() || p.small_image.is_empty() {
            return Err(Error::other("服务端返回的 bigImage/smallImage 为空"));
        }
        Ok(SliderChallenge {
            big_image: p.big_image,
            small_image: p.small_image,
            uuid: p.uuid,
            height: p.height,
        })
    }

    /// 校验滑块,获取 sign (无加密,直接传 X 距离)
    pub async fn check_captcha(
        &self,
        challenge: &SliderChallenge,
        x: u32,
    ) -> Result<String> {
        let session = self.ensure_session_clone()?;
        let url = format!("{}/image/checkImage", self.config.api_base);
        let resp = self
            .http
            .post(&url)
            .header("Token", &session.token)
            .header("Referer", "https://beian.miit.gov.cn/")
            .header("Origin", "https://beian.miit.gov.cn")
            .json(&json!({
                "key": challenge.uuid,
                "value": x.to_string(),
            }))
            .send()
            .await?;

        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(Error::other(format!(
                "checkImage HTTP {}: {}",
                status,
                body_text.chars().take(200).collect::<String>()
            )));
        }
        let envelope: ApiEnvelope<String> = serde_json::from_str(&body_text)
            .map_err(|e| Error::other(format!("checkImage JSON 解析失败: {}", e)))?;

        if envelope.code != 200 {
            return Err(Error::Api {
                code: envelope.code,
                msg: envelope.msg.unwrap_or_default(),
            });
        }
        let success = envelope.success.unwrap_or(false);
        if !success {
            return Err(Error::captcha(format!(
                "验证码校验失败: code={} msg={:?}",
                envelope.code, envelope.msg
            )));
        }
        // 新协议中 params 直接是 sign 字符串(JWT)
        envelope
            .params
            .ok_or_else(|| Error::other("checkImage 响应缺少 params(sign)"))
    }

    // ─────────────────── token ───────────────────

    pub async fn ensure_token(&self, force: bool) -> Result<()> {
        let now_ms = now_ms();
        let need = {
            let guard = self.session.lock();
            match guard.as_ref() {
                None => true,
                Some(_s) if force => true,
                Some(s) => now_ms + self.config.refresh_skew_secs * 1000 >= s.expires_at_ms,
            }
        };
        if need {
            self.refresh_or_acquire_token().await?;
        }
        Ok(())
    }

    async fn refresh_or_acquire_token(&self) -> Result<()> {
        let refresh = { self.session.lock().as_ref().map(|s| s.refresh.clone()) };
        let new_session = match refresh {
            Some(r) => match self.refresh_token(&r).await {
                Ok(s) => s,
                Err(e) => {
                    warn!("refresh_token 失败 ({}),重新获取", e);
                    self.acquire_token().await?
                }
            },
            None => self.acquire_token().await?,
        };
        *self.session.lock() = Some(new_session);
        Ok(())
    }

    async fn acquire_token(&self) -> Result<Session> {
        // WAF 偶发 403,短退避重试
        let mut last_err = None;
        for attempt in 1..=3 {
            match self.acquire_token_once().await {
                Ok(s) => return Ok(s),
                Err(e) => {
                    warn!("acquire_token 失败(第 {}/3 次): {}", attempt, e);
                    last_err = Some(e);
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                }
            }
        }
        Err(last_err.unwrap_or_else(|| Error::other("acquire_token 失败")))
    }

    async fn acquire_token_once(&self) -> Result<Session> {
        let ts = now_ms();
        let auth_key = md5_hex(&format!("{}{}{}", DEFAULT_ACCOUNT, DEFAULT_SECRET, ts));
        let url = format!("{}/auth", self.config.api_base);

        let resp = self
            .http
            .post(&url)
            .header("Referer", "https://beian.miit.gov.cn/")
            .header("Origin", "https://beian.miit.gov.cn")
            .form(&[("authKey", auth_key.as_str()), ("timeStamp", ts.to_string().as_str())])
            .send()
            .await?
            .error_for_status()?;

        let envelope: ApiEnvelope<AuthParams> = resp.json().await?;
        if envelope.code != 200 {
            return Err(Error::Api {
                code: envelope.code,
                msg: envelope.msg.unwrap_or_default(),
            });
        }
        let p = envelope.params.ok_or_else(|| Error::other("/auth 响应缺少 params"))?;
        info!("🔑 token 获取成功");
        Ok(Session {
            token: p.bussiness,
            refresh: p.refresh,
            expires_at_ms: now_ms() + 5 * 60 * 1000,
        })
    }

    async fn refresh_token(&self, refresh_token: &str) -> Result<Session> {
        let url = format!("{}/auth/refresh", self.config.api_base);
        let resp = self
            .http
            .get(&url)
            .header("Referer", "https://beian.miit.gov.cn/")
            .header("Origin", "https://beian.miit.gov.cn")
            .query(&[("refreshToken", refresh_token)])
            .send()
            .await?
            .error_for_status()?;

        let envelope: ApiEnvelope<AuthParams> = resp.json().await?;
        if envelope.code != 200 {
            return Err(Error::TokenRefresh(format!(
                "code={} msg={:?}",
                envelope.code, envelope.msg
            )));
        }
        let p = envelope.params.ok_or_else(|| Error::other("/auth/refresh 响应缺少 params"))?;
        Ok(Session {
            token: p.bussiness,
            refresh: p.refresh,
            expires_at_ms: now_ms() + 5 * 60 * 1000,
        })
    }

    fn ensure_session_clone(&self) -> Result<Session> {
        self.session
            .lock()
            .clone()
            .ok_or_else(|| Error::other("token 未初始化,请先调用 ensure_token"))
    }

    // ─────────────────── query ───────────────────

    async fn query_records(
        &self,
        keyword: &str,
        search_type: SearchType,
        page_num: i32,
        page_size: i32,
        uuid: &str,
        sign: &str,
    ) -> Result<QueryResponse> {
        let session = self.ensure_session_clone()?;
        let url = format!(
            "{}/icpAbbreviateInfo/queryByCondition",
            self.config.api_base
        );

        // HAR body 字段是字符串,但我们也接受整数(服务端似乎会转换)
        let body = json!({
            "pageNum": page_num.to_string(),
            "pageSize": page_size.to_string(),
            "unitName": keyword,
            "serviceType": search_type.service_code(),
        });
        let body_str = serde_json::to_string(&body)?;

        let resp = self
            .http
            .post(&url)
            .header("token", &session.token)
            .header("sign", sign)
            .header("uuid", uuid)
            .header("Content-Type", "application/json")
            .header("Referer", "https://beian.miit.gov.cn/")
            .header("Origin", "https://beian.miit.gov.cn")
            .body(body_str)
            .send()
            .await?
            .error_for_status()?;

        let raw: serde_json::Value = resp.json().await?;
        let code = raw.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
        let success = raw.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
        if code != 200 || !success {
            let msg = raw.get("msg").and_then(|v| v.as_str()).unwrap_or("").to_string();
            return Err(Error::Api { code, msg });
        }

        let params = raw
            .get("params")
            .ok_or_else(|| Error::other("queryByCondition 响应缺少 params"))?;
        let total = params.get("total").and_then(|v| v.as_i64()).unwrap_or_else(|| {
            params
                .get("list")
                .and_then(|v| v.as_array())
                .map(|a| a.len() as i64)
                .unwrap_or(0)
        });
        let list = params.get("list").and_then(|v| v.as_array()).cloned().unwrap_or_default();

        let records: Vec<BeianRecord> = list.into_iter().map(BeianRecord::from_raw).collect();
        info!("✔ 查询成功: {} → {} 条记录", keyword, total);
        Ok(QueryResponse {
            search_type,
            keyword: keyword.to_string(),
            page_num,
            page_size,
            total,
            records,
        })
    }
}

impl Default for BeianClient {
    fn default() -> Self {
        Self::new()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
