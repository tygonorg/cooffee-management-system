use std::env;

pub const APP_NAME: &str = "Cafe Management System";
pub const DEFAULT_JWT_SECRET: &str = "cafe-dev-jwt-secret-change-in-production-32chars";
pub const DEFAULT_STORE_TIMEZONE: &str = "Asia/Ho_Chi_Minh";
pub const DEFAULT_BACKUP_DIR: &str = "./data/backups";

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub cors_origin: String,
    pub seed_demo_data: bool,
    pub jwt_secret: String,
    pub jwt_secret_is_default: bool,
    pub jwt_expires_hours: i64,
    pub store_timezone: String,
    pub auth_rate_limit_per_min: u32,
    pub backup_dir: String,
}

impl Config {
    pub fn from_env() -> Self {
        let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let database_url = env::var("DATABASE_URL")
            .unwrap_or_else(|_| "sqlite://./data/dashboard.db?mode=rwc".to_string());
        let cors_origin =
            env::var("CORS_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".to_string());
        let seed_demo_data = env::var("SEED_DEMO_DATA")
            .map(|v| !matches!(v.to_lowercase().as_str(), "false" | "0" | "no"))
            .unwrap_or(true);

        let (jwt_secret, jwt_secret_is_default) = match env::var("JWT_SECRET") {
            Ok(val) if !val.trim().is_empty() => (val.trim().to_string(), false),
            _ => (DEFAULT_JWT_SECRET.to_string(), true),
        };

        let jwt_expires_hours = env::var("JWT_EXPIRES_HOURS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&h| h > 0 && h <= 720)
            .unwrap_or(24);

        let store_timezone = env::var("STORE_TIMEZONE")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_STORE_TIMEZONE.to_string());

        let auth_rate_limit_per_min = env::var("AUTH_RATE_LIMIT_PER_MIN")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(0);

        let backup_dir = env::var("BACKUP_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_BACKUP_DIR.to_string());

        Self {
            host,
            port,
            database_url,
            cors_origin,
            seed_demo_data,
            jwt_secret,
            jwt_secret_is_default,
            jwt_expires_hours,
            store_timezone,
            auth_rate_limit_per_min,
            backup_dir,
        }
    }

    #[cfg(test)]
    pub fn for_test() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 0,
            database_url: "sqlite::memory:".to_string(),
            cors_origin: "*".to_string(),
            seed_demo_data: false,
            jwt_secret: "test-jwt-secret-key-at-least-32-chars-long".to_string(),
            jwt_secret_is_default: false,
            jwt_expires_hours: 12,
            store_timezone: DEFAULT_STORE_TIMEZONE.to_string(),
            auth_rate_limit_per_min: 0,
            backup_dir: DEFAULT_BACKUP_DIR.to_string(),
        }
    }

    pub fn addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
