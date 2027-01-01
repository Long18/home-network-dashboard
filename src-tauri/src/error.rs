use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub lock_left: Option<u32>,
}

impl AppError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            lock_left: None,
        }
    }

    pub fn locked(lock_left: u32) -> Self {
        Self {
            code: "ROUTER_LOCKED".into(),
            message: format!("Modem đang khóa đăng nhập, còn {lock_left}s."),
            lock_left: Some(lock_left),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<reqwest::Error> for AppError {
    fn from(value: reqwest::Error) -> Self {
        AppError::new("ROUTER_UNREACHABLE", value.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
