use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_web::{AppState, TokenKind, build_router, issue_token};
use http_body_util::BodyExt;
use sqlx::PgPool;
use std::collections::HashMap;
use std::path::Path;
use tower::ServiceExt;
use uuid::Uuid;

fn load_env_into(vars: &mut HashMap<String, String>, path: &Path) {
    if let Ok(iter) = dotenvy::from_path_iter(path) {
        for item in iter.flatten() {
            vars.insert(item.0, item.1);
        }
    }
}

fn test_config() -> AppConfig {
    let mut vars: HashMap<String, String> = HashMap::new();
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    load_env_into(&mut vars, &workspace_root.join(".env"));
    load_env_into(&mut vars, &workspace_root.join(".env.test"));
    load_env_into(&mut vars, Path::new(".env"));
    load_env_into(&mut vars, Path::new(".env.test"));

    for key in [
        "POSTGRES_HOST",
        "POSTGRES_PORT",
        "POSTGRES_DATABASE",
        "POSTGRES_USERNAME",
        "POSTGRES_PASSWORD",
        "DATABASE_URL",
    ] {
        if let Ok(val) = std::env::var(key) {
            vars.insert(key.to_owned(), val);
        }
    }

    vars.insert("APP_ENV".to_owned(), "test".to_owned());
    vars.insert("JWT_SECRET".to_owned(), "line-items-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn send_json(
    app: &axum::Router,
    method: &str,
    path: &str,
    token: &str,
    payload: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(AUTHORIZATION, format!("Bearer {token}"));
    let body = match payload {
        Some(v) => {
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(builder.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json)
}

async fn seed_user(pool: &PgPool, secret: &str) -> (i64, String) {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("li-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let ctx_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(secret, user_id, Some(ctx_id), TokenKind::Access, Duration::hours(1)).unwrap();
    (user_id, token)
}

async fn cleanup_user(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query(
        "DELETE FROM budget_categories WHERE budget_id IN (SELECT id FROM budgets WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM budgets WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query(
        "DELETE FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM category_transactions WHERE category_id IN (SELECT id FROM categories WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1 AND parent_category_id IS NOT NULL")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(pool).await;
}

#[tokio::test]
async fn composite_line_items_enforce_rules_route_analysis_and_match_budgets() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, parent_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Shopping" })),
    )
    .await;
    let parent_cat_id = parent_cat["id"].as_i64().unwrap();

    let (_, leaf_food) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Produce", "parent_category_id": parent_cat_id })),
    )
    .await;
    let food_id = leaf_food["id"].as_i64().unwrap();

    let (_, leaf_home) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Cleaning", "parent_category_id": parent_cat_id })),
    )
    .await;
    let home_id = leaf_home["id"].as_i64().unwrap();

    // Parent cash transaction net -8_000 (10_000 products - 2_000 discount)
    let (_, cash) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &token,
        Some(serde_json::json!({
            "description": "Supermarket Run",
            "date": "2027-05-10",
            "price": -8_000,
            "installments_count": 1,
            "category_ids": [food_id]
        })),
    )
    .await;
    let cash_id = cash["transaction"]["id"].as_i64().unwrap();

    // Reject assigning non-leaf parent category to product line item
    let (leaf_st, leaf_err) = send_json(
        &app,
        "PUT",
        "/api/v1/line_items",
        &token,
        Some(serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": cash_id,
            "items": [
                { "description": "Groceries", "item_kind": "product", "price": -8_000, "category_id": parent_cat_id }
            ]
        })),
    )
    .await;
    assert_eq!(leaf_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(leaf_err["error_key"], "must_be_leaf_category");

    // Valid composite replacement: Produce (-6000) + Cleaning (-4000) + Discount (+2000) = -8000
    let (ok_st, replaced) = send_json(
        &app,
        "PUT",
        "/api/v1/line_items",
        &token,
        Some(serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": cash_id,
            "items": [
                { "description": "Produce", "item_kind": "product", "price": -6_000, "category_id": food_id },
                { "description": "Cleaning", "item_kind": "product", "price": -4_000, "category_id": home_id },
                { "description": "Coupon", "item_kind": "discount", "price": 2_000 }
            ]
        })),
    )
    .await;
    assert_eq!(ok_st, StatusCode::OK);
    assert_eq!(replaced["line_items"].as_array().unwrap().len(), 3);
    assert_eq!(replaced["line_items"][2]["category_name"], "DISCOUNT");

    assert_budget_and_analysis(&app, &token, home_id).await;
    cleanup_user(&pool, user_id).await;
}

async fn assert_budget_and_analysis(app: &axum::Router, token: &str, home_id: i64) {
    // Monthly analysis reflects Produce (-6000), Cleaning (-4000), Discount (+2000 reducing outcome to 8000)
    let (an_st, analysis) = send_json(app, "GET", "/api/v1/monthly_analysis?month=2027-05", token, None).await;
    assert_eq!(an_st, StatusCode::OK);
    assert_eq!(analysis["income"]["total"], 0);
    assert_eq!(analysis["outcome"]["total"], 8_000);
    assert_eq!(analysis["net"], -8_000);

    // Budget scoped only to Cleaning (-10_000) matches -4_000 (not entire -8_000!) -> remaining -6_000
    let (b_st, budgets) = send_json(
        app,
        "POST",
        "/api/v1/budgets",
        token,
        Some(serde_json::json!({
            "year": 2027,
            "month": 5,
            "value": -10_000,
            "category_ids": [home_id]
        })),
    )
    .await;
    assert_eq!(b_st, StatusCode::CREATED);
    assert_eq!(budgets["budgets"][0]["remaining_value"], -6_000);
}
