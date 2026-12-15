use crate::error::{AppError, AppResult};
use serde::Deserialize;

pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 200;

/// `?page=&limit=` query parameters shared by the list endpoints.
#[derive(Debug, Deserialize)]
pub struct PaginationParams {
    #[serde(default = "default_page")]
    page: i64,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_page() -> i64 {
    1
}

fn default_limit() -> i64 {
    DEFAULT_LIMIT
}

impl PaginationParams {
    /// Validate and return `(limit, offset)` for SQL `LIMIT $1 OFFSET $2`.
    pub fn limit_offset(&self) -> AppResult<(i64, i64)> {
        if self.page < 1 {
            return Err(AppError::BadRequest("page must be >= 1".to_string()));
        }
        if !(1..=MAX_LIMIT).contains(&self.limit) {
            return Err(AppError::BadRequest(format!(
                "limit must be between 1 and {}",
                MAX_LIMIT
            )));
        }
        let offset = (self.page - 1)
            .checked_mul(self.limit)
            .ok_or_else(|| AppError::BadRequest("page is too large".to_string()))?;
        Ok((self.limit, offset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(page: i64, limit: i64) -> PaginationParams {
        PaginationParams { page, limit }
    }

    #[test]
    fn valid_values() {
        assert_eq!(p(1, 50).limit_offset().unwrap(), (50, 0));
        assert_eq!(p(3, 20).limit_offset().unwrap(), (20, 40));
        assert_eq!(p(1, MAX_LIMIT).limit_offset().unwrap(), (MAX_LIMIT, 0));
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(p(0, 50).limit_offset().is_err());
        assert!(p(-1, 50).limit_offset().is_err());
        assert!(p(1, 0).limit_offset().is_err());
        assert!(p(1, -5).limit_offset().is_err());
        assert!(p(1, MAX_LIMIT + 1).limit_offset().is_err());
        assert!(p(i64::MAX, MAX_LIMIT).limit_offset().is_err());
    }
}
