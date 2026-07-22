//! HTTP 服务模块(基于 axum)

use crate::captcha::SliderChallenge;
use crate::client::BeianClient;
use crate::error::Error;
use crate::types::{QueryResponse, SearchType};
use axum::{
    extract::{Path, Query as AxumQuery, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tracing::info;

type StdResult<T, E> = std::result::Result<T, E>;

#[derive(Clone)]
pub struct AppState {
    pub client: Arc<BeianClient>,
    pub captcha_sessions: Arc<Mutex<HashMap<String, SliderChallenge>>>,
}

#[derive(Debug, Serialize)]
pub struct ApiOk<T: Serialize> {
    pub code: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub msg: Option<String>,
}

impl<T: Serialize> ApiOk<T> {
    pub fn ok(data: T) -> Self {
        Self { code: 0, data: Some(data), msg: None }
    }
}

#[derive(Debug, Serialize)]
pub struct ApiError {
    pub code: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    pub msg: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = if self.code == 0 {
            StatusCode::OK
        } else if self.code >= 400 && self.code < 600 {
            StatusCode::from_u16(self.code as u16).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        (status, Json(self)).into_response()
    }
}

fn map_err(e: Error) -> ApiError {
    let code = match &e {
        Error::BadRequest(_) => 400,
        Error::Captcha(_) => 410,
        Error::Image(_) => 422,
        Error::Api { code, .. } => *code,
        _ => 500,
    };
    ApiError { code, data: None, msg: format!("{}", e) }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/types", get(list_types))
        .route("/api/v1/query", post(query_json))
        .route("/api/v1/query/:type/:keyword", get(query_path))
        .route("/api/v1/captcha", get(get_captcha))
        .route("/api/v1/captcha/check", post(check_captcha))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

async fn list_types() -> impl IntoResponse {
    let items: Vec<_> = SearchType::all()
        .iter()
        .map(|t| {
            serde_json::json!({
                "type": t,
                "label": t.label(),
                "service_code": t.service_code(),
            })
        })
        .collect();
    Json(ApiOk::ok(items))
}

#[derive(Debug, Deserialize)]
pub struct QueryJsonReq {
    pub keyword: String,
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(default)]
    pub page_num: Option<i32>,
    #[serde(default)]
    pub page_size: Option<i32>,
}

async fn query_json(
    State(state): State<AppState>,
    Json(req): Json<QueryJsonReq>,
) -> StdResult<Json<ApiOk<QueryResponse>>, ApiError> {
    let stype: SearchType = req.r#type.parse().map_err(map_err)?;
    let page_num = req.page_num.unwrap_or(0).max(0);
    let page_size = req.page_size.unwrap_or(20).clamp(1, 100);
    let resp = state
        .client
        .query(&req.keyword, stype, page_num, page_size)
        .await
        .map_err(map_err)?;
    Ok(Json(ApiOk::ok(resp)))
}

#[derive(Debug, Deserialize)]
pub struct QueryPathParams {
    keyword: String,
    #[serde(rename = "type")]
    r#type: String,
}

#[derive(Debug, Deserialize)]
pub struct PageQs {
    #[serde(default)]
    page_num: Option<i32>,
    #[serde(default)]
    pub page_size: Option<i32>,
}

async fn query_path(
    State(state): State<AppState>,
    Path(params): Path<QueryPathParams>,
    AxumQuery(qs): AxumQuery<PageQs>,
) -> StdResult<Json<ApiOk<QueryResponse>>, ApiError> {
    let stype: SearchType = params.r#type.parse().map_err(map_err)?;
    let page_num = qs.page_num.unwrap_or(0).max(0);
    let page_size = qs.page_size.unwrap_or(20).clamp(1, 100);
    let resp = state
        .client
        .query(&params.keyword, stype, page_num, page_size)
        .await
        .map_err(map_err)?;
    Ok(Json(ApiOk::ok(resp)))
}

#[derive(Debug, Serialize)]
pub struct CaptchaSession {
    pub session_id: String,
    pub uuid: String,
    pub bg_image: String,
    pub slider_image: String,
    pub bg_data_url: String,
    pub slider_data_url: String,
    pub slider_y: Option<i32>,
}

async fn get_captcha(
    State(state): State<AppState>,
) -> StdResult<Json<ApiOk<CaptchaSession>>, ApiError> {
    state.client.ensure_token(false).await.map_err(map_err)?;
    let challenge = state.client.fetch_captcha().await.map_err(map_err)?;

    let session_id = uuid::Uuid::new_v4().to_string();
    let resp = CaptchaSession {
        session_id: session_id.clone(),
        uuid: challenge.uuid.clone(),
        bg_image: challenge.big_image.clone(),
        slider_image: challenge.small_image.clone(),
        bg_data_url: format!("data:image/png;base64,{}", challenge.big_image),
        slider_data_url: format!("data:image/png;base64,{}", challenge.small_image),
        slider_y: challenge.height,
    };
    state.captcha_sessions.lock().insert(session_id, challenge);
    Ok(Json(ApiOk::ok(resp)))
}

#[derive(Debug, Deserialize)]
pub struct CheckCaptchaReq {
    pub session_id: String,
    /// 滑块需要移动的 X 距离(像素)
    pub x: u32,
}

#[derive(Debug, Serialize)]
pub struct CheckCaptchaResp {
    pub sign: String,
    pub uuid: String,
}

async fn check_captcha(
    State(state): State<AppState>,
    Json(req): Json<CheckCaptchaReq>,
) -> StdResult<Json<ApiOk<CheckCaptchaResp>>, ApiError> {
    let challenge = {
        let mut guard = state.captcha_sessions.lock();
        guard.remove(&req.session_id).ok_or_else(|| ApiError {
            code: 404,
            data: None,
            msg: format!("captcha session_id 不存在或已过期: {}", req.session_id),
        })?
    };

    let sign = state
        .client
        .check_captcha(&challenge, req.x)
        .await
        .map_err(map_err)?;

    Ok(Json(ApiOk::ok(CheckCaptchaResp {
        sign,
        uuid: challenge.uuid,
    })))
}

pub async fn serve(client: Arc<BeianClient>, bind: &str) -> crate::Result<()> {
    let state = AppState {
        client,
        captcha_sessions: Arc::new(Mutex::new(HashMap::new())),
    };
    let app = router(state);
    info!("icp_beian_api HTTP 服务启动,监听 {}", bind);
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| Error::other(format!("bind {} 失败: {}", bind, e)))?;
    axum::serve(listener, app)
        .await
        .map_err(|e| Error::other(format!("axum serve 失败: {}", e)))?;
    Ok(())
}
