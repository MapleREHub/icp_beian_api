//! 数据类型定义

use serde::{Deserialize, Serialize};

/// 查询类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchType {
    Domain,
    App,
    MiniProg,
    FastProg,
}

impl SearchType {
    pub fn service_code(self) -> i32 {
        match self {
            SearchType::Domain => 1,
            SearchType::App => 6,
            SearchType::MiniProg => 7,
            SearchType::FastProg => 8,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SearchType::Domain => "网站",
            SearchType::App => "APP",
            SearchType::MiniProg => "小程序",
            SearchType::FastProg => "快应用",
        }
    }

    pub fn all() -> &'static [SearchType] {
        &[
            SearchType::Domain,
            SearchType::App,
            SearchType::MiniProg,
            SearchType::FastProg,
        ]
    }
}

impl std::str::FromStr for SearchType {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "domain" | "site" | "web" | "网站" | "1" => Ok(SearchType::Domain),
            "app" | "6" => Ok(SearchType::App),
            "mini_prog" | "miniprog" | "mini-prog" | "mini" | "小程序" | "7" => {
                Ok(SearchType::MiniProg)
            }
            "fast_prog" | "fastprog" | "fast-prog" | "fast" | "快应用" | "8" => {
                Ok(SearchType::FastProg)
            }
            _ => Err(crate::Error::BadRequest(format!("未知的查询类型: {}", s))),
        }
    }
}

/// 单条备案记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeianRecord {
    pub service_licence: Option<String>,
    pub main_licence: Option<String>,
    pub unit_name: Option<String>,
    pub nature_name: Option<String>,
    pub nature_id: Option<i32>,
    pub limit_access: Option<String>,
    pub domain: Option<String>,
    pub service_name: Option<String>,
    pub version: Option<String>,
    pub leader_name: Option<String>,
    pub main_unit_address: Option<String>,
    pub content_type_name: Option<String>,
    pub update_record_time: Option<String>,
    pub main_id: Option<i64>,
    pub service_id: Option<i64>,
    pub domain_id: Option<i64>,
    pub city_id: Option<i32>,
    pub province_id: Option<i32>,
    pub data_id: Option<i64>,
    pub main_unit_cert_type: Option<i32>,
    pub main_unit_cert_no: Option<String>,
    pub service_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<serde_json::Value>,
}

impl BeianRecord {
    pub fn from_raw(value: serde_json::Value) -> Self {
        fn s(v: &serde_json::Value, k: &str) -> Option<String> {
            v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string())
        }
        fn i(v: &serde_json::Value, k: &str) -> Option<i64> {
            v.get(k).and_then(|x| x.as_i64())
        }
        fn i32_(v: &serde_json::Value, k: &str) -> Option<i32> {
            v.get(k).and_then(|x| x.as_i64()).map(|x| x as i32)
        }
        let raw_clone = value.clone();
        Self {
            service_licence: s(&value, "serviceLicence"),
            main_licence: s(&value, "mainLicence"),
            unit_name: s(&value, "unitName"),
            nature_name: s(&value, "natureName"),
            nature_id: i32_(&value, "natureId"),
            limit_access: s(&value, "limitAccess"),
            domain: s(&value, "domain"),
            service_name: s(&value, "serviceName"),
            version: s(&value, "version"),
            leader_name: s(&value, "leaderName"),
            main_unit_address: s(&value, "mainUnitAddress"),
            content_type_name: s(&value, "contentTypeName"),
            update_record_time: s(&value, "updateRecordTime"),
            main_id: i(&value, "mainId"),
            service_id: i(&value, "serviceId"),
            domain_id: i(&value, "domainId"),
            city_id: i32_(&value, "cityId"),
            province_id: i32_(&value, "provinceId"),
            data_id: i(&value, "dataId"),
            main_unit_cert_type: i32_(&value, "mainUnitCertType"),
            main_unit_cert_no: s(&value, "mainUnitCertNo"),
            service_type: i32_(&value, "serviceType"),
            raw: Some(raw_clone),
        }
    }
}

/// 查询响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResponse {
    pub search_type: SearchType,
    pub keyword: String,
    pub page_num: i32,
    pub page_size: i32,
    pub total: i64,
    pub records: Vec<BeianRecord>,
}

/// `/auth` 响应中的 params 部分
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct AuthParams {
    pub bussiness: String,
    pub refresh: String,
}

/// 滑块验证码响应 params(无 secretKey,无加密)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct SliderParams {
    #[serde(rename = "bigImage", default)]
    pub big_image: String,
    #[serde(rename = "smallImage", default)]
    pub small_image: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub height: Option<i32>,
}

/// 内部统一响应壳 `{ code, success, params, msg }`
///
/// 注:`/image/checkImage` 响应中 params 直接是 sign 字符串(JWT),无独立结构体
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct ApiEnvelope<T: Default> {
    pub code: i32,
    #[serde(default)]
    pub success: Option<bool>,
    /// params 可能是对象,也可能是字符串(新协议 checkImage 返回 sign 字符串)
    #[serde(default)]
    pub params: Option<T>,
    #[serde(default)]
    pub msg: Option<String>,
}
