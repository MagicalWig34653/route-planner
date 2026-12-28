//! What has to be right before the service starts, and the check an update makes with the new version.

mod common;
use common::people::first_admin;
use common::{Server, database_server, random};
use sqlx::MySqlPool;
use std::process::Command;

fn check(database: &str, changes: &[(&str, &str)]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_route-planner"))
        .arg("check")
        .env_clear()
        .env("DATABASE_URL", format!("{}/{database}", database_server()))
        .env("ROUTE_PLANNER_PUBLIC_URL", "https://routes.example.org")
        .env("ROUTE_PLANNER_DATA_KEY", common::DATA_KEY)
        .envs(changes.iter().copied())
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[tokio::test]
async fn the_check_finds_wrong_settings_and_changes_nothing() {
    let database = format!("rp_test_{}", random());
    let root = MySqlPool::connect(&database_server()).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {database}")))
        .execute(&root)
        .await
        .unwrap();
    let (ok, out) = check(&database, &[]);
    assert!(ok, "{out}");
    for (name, wrong) in [
        ("ROUTE_PLANNER_PUBLIC_URL", "http://routes.example.org"),
        ("ROUTE_PLANNER_DATA_KEY", "short"),
        ("ROUTE_PLANNER_TRUSTED_PROXIES", "proxy.local"),
        ("ROUTE_PLANNER_CACHE_MB", "much"),
    ] {
        let (ok, out) = check(&database, &[(name, wrong)]);
        assert!(!ok && out.contains(name), "{out}");
    }
    let tables: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = ?")
            .bind(&database)
            .fetch_one(&root)
            .await
            .unwrap();
    assert_eq!(tables, 0);
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE {database}")))
        .execute(&root)
        .await
        .unwrap();
    assert!(!check(&database, &[]).0, "no database");
}

#[tokio::test]
async fn another_data_key_is_noticed_before_anything_is_written_with_it() {
    let s = Server::start().await;
    first_admin(&s).await;
    assert!(check(&s.database, &[]).0);
    let other = "ab".repeat(32);
    let (ok, out) = check(&s.database, &[("ROUTE_PLANNER_DATA_KEY", &other)]);
    assert!(!ok && out.contains("ROUTE_PLANNER_DATA_KEY"), "{out}");
}
