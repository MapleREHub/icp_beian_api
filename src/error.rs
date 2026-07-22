//! 统一错误类型

use thiserror::Error;

/// 库统一结果类型
pub type Result<T> = std::result::Result<T, Error>;

/// 库错误枚举
#[derive(Debug, Error)]
pub enum Error {
    /// HTTP 客户端错误(请求/响应失败)
    #[error("HTTP 错误: {0}")]
    Http(#[from] reqwest::Error),

    /// JSON 序列化/反序列化错误
    #[error("JSON 错误: {0}")]
    Json(#[from] serde_json::Error),

    /// 工信部接口返回非 200 状态码
    #[error("工信部接口错误 code={code}: {msg}")]
    Api { code: i32, msg: String },

    /// 验证码相关错误
    #[error("验证码错误: {0}")]
    Captcha(String),

    /// 图像处理错误
    #[error("图像处理错误: {0}")]
    Image(String),

    /// 凭据刷新失败
    #[error("Token 刷新失败: {0}")]
    TokenRefresh(String),

    /// 输入参数错误
    #[error("参数错误: {0}")]
    BadRequest(String),

    /// 其他未分类错误
    #[error("{0}")]
    Other(String),
}

impl Error {
    /// 构造一个通用错误
    pub fn other<S: Into<String>>(s: S) -> Self {
        Self::Other(s.into())
    }

    /// 构造一个验证码错误
    pub fn captcha<S: Into<String>>(s: S) -> Self {
        Self::Captcha(s.into())
    }
}
