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
    vars.insert("JWT_SECRET".to_owned(), "categories-secret".to_owned());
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

async fn seed_user(pool: &PgPool, secret: &str) -> (i64, i64, String) {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("cat-{tag}@example.com"))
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
    (user_id, ctx_id, token)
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
async fn category_hierarchy_contrast_cascade_and_subtree_rules() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, _ctx_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // Bad manual contrast (< 4.5:1) is rejected
    let (bad_st, bad_err) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({
            "category_name": "LowContrast",
            "colour": "#ffffff",
            "text_colour_mode": "manual",
            "text_colour": "#e5e7eb"
        })),
    )
    .await;
    assert_eq!(bad_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_err["error_key"], "insufficient_contrast");

    // Top-level parent + child subcategory + depth-3 rejection
    let (p_st, parent) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Food", "colour": "#0f172a" })),
    )
    .await;
    assert_eq!(p_st, StatusCode::CREATED);
    assert_eq!(parent["resolved_text_colour"], "#ffffff");
    let parent_id = parent["id"].as_i64().unwrap();

    let (c_st, child) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({
            "category_name": "Coffee",
            "colour": "#abc",
            "parent_category_id": parent_id
        })),
    )
    .await;
    assert_eq!(c_st, StatusCode::CREATED);
    assert_eq!(child["colour"], "#aabbcc");
    let child_id = child["id"].as_i64().unwrap();

    // Depth 3 prohibited
    let (d3_st, d3_err) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Espresso", "parent_category_id": child_id })),
    )
    .await;
    assert_eq!(d3_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(d3_err["error_key"], "cannot_be_child_of_child");

    // Parent subtree_ids includes parent + child; deactivating parent cascades to child
    let (_, p_detail) = send_json(&app, "GET", &format!("/api/v1/categories/{parent_id}"), &token, None).await;
    assert_eq!(p_detail["subtree_ids"].as_array().unwrap().len(), 2);

    let (deact_st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/categories/{parent_id}"),
        &token,
        Some(serde_json::json!({ "active": false })),
    )
    .await;
    assert_eq!(deact_st, StatusCode::OK);

    let (_, c_after) = send_json(&app, "GET", &format!("/api/v1/categories/{child_id}"), &token, None).await;
    assert_eq!(c_after["active"], false);

    cleanup_user(&pool, user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn strict_category_merge_preview_collapse_and_stale_guard() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, _ctx_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, src_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Fast Food" })),
    )
    .await;
    let src_id = src_cat["id"].as_i64().unwrap();

    let (_, dst_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Dining" })),
    )
    .await;
    let dst_id = dst_cat["id"].as_i64().unwrap();

    // Cash tx 1 tagged with ONLY src_cat (transfer), Cash tx 2 tagged with BOTH src_cat + dst_cat (collapse)
    let (_, tx1) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &token,
        Some(serde_json::json!({
            "description": "Burger",
            "date": "2027-04-01",
            "price": -3000,
            "installments_count": 1,
            "category_ids": [src_id]
        })),
    )
    .await;
    let tx1_id = tx1["transaction"]["id"].as_i64().unwrap();

    let (_, _) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &token,
        Some(serde_json::json!({
            "description": "Pizza",
            "date": "2027-04-02",
            "price": -5000,
            "installments_count": 1,
            "category_ids": [src_id, dst_id]
        })),
    )
    .await;

    let (prev_st, prev) = send_json(
        &app,
        "POST",
        &format!("/api/v1/categories/{src_id}/merge/preview"),
        &token,
        Some(serde_json::json!({ "destination_id": dst_id })),
    )
    .await;
    assert_eq!(prev_st, StatusCode::OK);
    assert_eq!(prev["outcome"], "eligible");
    assert_eq!(prev["transfer_count"], 1);
    assert_eq!(prev["collapse_count"], 1);
    let digest = prev["digest"].as_str().unwrap().to_owned();

    // Stale digest rejected
    let (stale_st, stale) = send_json(
        &app,
        "POST",
        &format!("/api/v1/categories/{src_id}/merge"),
        &token,
        Some(serde_json::json!({ "destination_id": dst_id, "digest": "wrong", "confirmed": true })),
    )
    .await;
    assert_eq!(stale_st, StatusCode::CONFLICT);
    assert_eq!(stale["reason_code"], "stale_preview");

    // Cannot delete category while linked to transactions
    let (del_st, del_body) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/categories/{src_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(del_st, StatusCode::CONFLICT);
    assert_eq!(del_body["error_key"], "category_has_transactions");

    // Valid digest merges, collapses duplicate, transfers tx1 to dst_id, and deletes src_id
    let (app_st, applied) = send_json(
        &app,
        "POST",
        &format!("/api/v1/categories/{src_id}/merge"),
        &token,
        Some(serde_json::json!({ "destination_id": dst_id, "digest": digest, "confirmed": true })),
    )
    .await;
    assert_eq!(app_st, StatusCode::OK);
    assert_eq!(applied["status"], "applied");
    assert!(applied["audit_operation_id"].as_str().is_some());

    let (gone_st, _) = send_json(&app, "GET", &format!("/api/v1/categories/{src_id}"), &token, None).await;
    assert_eq!(gone_st, StatusCode::NOT_FOUND);

    let tx1_cats: Vec<i64> = sqlx::query_scalar(
        "SELECT category_id FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(tx1_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(tx1_cats, vec![dst_id]);

    // BUG-02: destination category rollup counters refreshed after merge (Burger -3000 + Pizza -5000)
    let (merged_cash_count, merged_cash_total): (i32, i32) = sqlx::query_as(
        "SELECT cash_transactions_count, cash_transactions_total FROM categories WHERE id = $1",
    )
    .bind(dst_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((merged_cash_count, merged_cash_total), (2, -8000));

    // BUG-07 & BUG-08 & BUG-11: create_category uses [null, val] tuples, merge destroy has full object + object_changes + counts
    let create_changes: serde_json::Value = sqlx::query_scalar(
        "SELECT object_changes FROM audit_versions WHERE owner_id = $1 AND item_type = 'Category' AND item_id = $2 AND event = 'create' ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(dst_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(create_changes["category_name"].is_array());
    assert!(create_changes["category_name"][0].is_null());

    let merge_op_id = uuid::Uuid::parse_str(applied["audit_operation_id"].as_str().unwrap()).unwrap();
    let merge_meta: serde_json::Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_operations WHERE id = $1",
    )
    .bind(merge_op_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(merge_meta["transaction_reassign_count"], 1);
    assert_eq!(merge_meta["transaction_dedup_count"], 1);

    let (destroy_sub, destroy_obj, destroy_chg): (Option<String>, serde_json::Value, Option<serde_json::Value>) = sqlx::query_as(
        "SELECT item_subtype, object, object_changes FROM audit_versions WHERE operation_id = $1 AND item_type = 'Category' AND item_id = $2 AND event = 'destroy' LIMIT 1",
    )
    .bind(merge_op_id)
    .bind(src_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(destroy_sub.as_deref(), Some("Category"));
    assert_eq!(destroy_obj["category_name"], "Fast Food");
    assert!(destroy_chg.as_ref().is_some_and(|c| c["category_name"].is_array() && c["category_name"][1].is_null()));

    // Create and delete an unused category: verify BUG-07 object_changes & BUG-11 context_id = NULL
    let (_, unused_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Throwaway" })),
    )
    .await;
    let unused_id = unused_cat["id"].as_i64().unwrap();
    let (del_ok, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/categories/{unused_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(del_ok, StatusCode::NO_CONTENT);
    let (del_ctx, del_chg): (Option<i64>, Option<serde_json::Value>) = sqlx::query_as(
        "SELECT context_id, object_changes FROM audit_versions WHERE owner_id = $1 AND item_type = 'Category' AND item_id = $2 AND event = 'destroy' LIMIT 1",
    )
    .bind(user_id)
    .bind(unused_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(del_ctx, None);
    assert!(del_chg.as_ref().is_some_and(|c| c["category_name"].is_array() && c["category_name"][1].is_null()));

    cleanup_user(&pool, user_id).await;
}
