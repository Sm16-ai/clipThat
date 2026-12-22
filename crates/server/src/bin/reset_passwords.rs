use chrono::Utc;
use server::config::ServerConfig;
use server::db::init_db;
use server::security::hash_password;
use shared::{USER_SM16, USER_TM26};
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let target = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    let targets: Vec<(&str, &str)> = match target.as_str() {
        "sm16" => vec![(USER_SM16, "Sm16")],
        "tm26" => vec![(USER_TM26, "Tm26")],
        "all" => vec![(USER_SM16, "Sm16"), (USER_TM26, "Tm26")],
        _ => {
            eprintln!("Usage: cargo run -p server --bin reset-passwords -- <sm16|tm26|all>");
            return ExitCode::from(1);
        }
    };

    let config = ServerConfig::from_env();
    let pool = match init_db(&config).await {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to open database: {e}");
            return ExitCode::from(1);
        }
    };

    let now = Utc::now().to_rfc3339();
    for (user_id, display_name) in targets {
        let initial_password = if user_id == USER_SM16 {
            &config.sm16_initial_password
        } else {
            &config.tm26_initial_password
        };

        let hash = match hash_password(initial_password) {
            Ok(h) => h,
            Err(e) => {
                eprintln!("Failed to hash password for {display_name}: {e}");
                return ExitCode::from(1);
            }
        };

        if let Err(e) = sqlx::query(
            "UPDATE users SET password_hash = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&hash)
        .bind(&now)
        .bind(user_id)
        .execute(&pool)
        .await
        {
            eprintln!("Failed to update password for {display_name}: {e}");
            return ExitCode::from(1);
        }

        if let Err(e) = sqlx::query("DELETE FROM sessions WHERE user_id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
        {
            eprintln!("Failed to clear sessions for {display_name}: {e}");
            return ExitCode::from(1);
        }

        println!("Password synced from .env and sessions cleared for {display_name}.");
    }

    ExitCode::SUCCESS
}
