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
    vars.insert(
        "JWT_SECRET".to_owned(),
        "cash-tx-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededCashUser {
    user_id: i64,
    derived_context_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededCashUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("cash-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let main_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let derived_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, scenario_key, created_at, updated_at) \
         VALUES ($1, 'Scenario', false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(
        secret,
        user_id,
        Some(main_context_id),
        TokenKind::Access,
        Duration::minutes(15),
    )
    .unwrap();

    SeededCashUser {
        user_id,
        derived_context_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' \
         AND cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_preferences WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

async fn send_authed(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    context_id: Option<i64>,
    payload: Option<serde_json::Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));

    if let Some(cid) = context_id {
        builder = builder.header("x-context-id", cid.to_string());
    }

    let body = if let Some(json) = payload {
        builder = builder.header(CONTENT_TYPE, "application/json");
        Body::from(json.to_string())
    } else {
        Body::empty()
    };

    app.clone().oneshot(builder.body(body).unwrap()).await.unwrap()
}

#[tokio::test]
async fn cash_transaction_create_balances_and_context_isolation() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let created = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Rent Split",
            "date": "2026-01-15",
            "price": -1000,
            "installments_count": 3,
            "paid": false
        })),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let body = json_body(created).await;
    let tx_id = body["transaction"]["id"].as_i64().unwrap();
    let insts = body["installments"].as_array().unwrap();
    assert_eq!(insts.len(), 3);
    assert_eq!(insts[0]["price"], -334);
    assert_eq!(insts[0]["balance"], -334);
    assert_eq!(insts[1]["price"], -333);
    assert_eq!(insts[1]["balance"], -667);
    assert_eq!(insts[2]["price"], -333);
    assert_eq!(insts[2]["balance"], -1000);

    // Context isolation: derived context cannot see main transaction
    let foreign_show = send_authed(
        &app,
        "GET",
        &format!("/api/v1/cash_transactions/{tx_id}"),
        &seeded.token,
        Some(seeded.derived_context_id),
        None,
    )
    .await;
    assert_eq!(foreign_show.status(), StatusCode::NOT_FOUND);

    // Unpaid delete succeeds
    let del_resp = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/cash_transactions/{tx_id}"),
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    cleanup(&pool, seeded.user_id).await;
}

async fn create_course_tx(app: &axum::Router, token: &str) -> serde_json::Value {
    let created = send_authed(
        app,
        "POST",
        "/api/v1/cash_transactions",
        token,
        None,
        Some(serde_json::json!({
            "description": "Course",
            "date": "2026-01-10",
            "price": -2000,
            "installments_count": 2,
            "paid": false
        })),
    )
    .await;
    json_body(created).await
}

#[tokio::test]
async fn jiraiya_04_paid_history_guards_and_unpaid_date_propagation() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let body = create_course_tx(&app, &seeded.token).await;
    let tx_id = body["transaction"]["id"].as_i64().unwrap();
    let inst1_id = body["installments"][0]["id"].as_i64().unwrap();
    let inst2_id = body["installments"][1]["id"].as_i64().unwrap();

    // Mark installment 1 paid -> parent stays unpaid (partially paid)
    let toggle1 = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{tx_id}/installments/{inst1_id}/toggle_paid"),
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(toggle1.status(), StatusCode::OK);
    assert_eq!(json_body(toggle1).await["transaction"]["paid"], false);

    // Price edit blocked by paid history
    let price_edit = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{tx_id}"),
        &seeded.token,
        None,
        Some(serde_json::json!({ "price": -3000 })),
    )
    .await;
    assert_eq!(price_edit.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(price_edit).await["error_key"],
        "paid_history_locked"
    );

    // Date change pushing unpaid installment onto/before latest paid date (2026-01-10) is blocked
    let bad_date = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{tx_id}"),
        &seeded.token,
        None,
        Some(serde_json::json!({ "date": "2025-12-01" })),
    )
    .await;
    assert_eq!(bad_date.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(bad_date).await["error_key"],
        "paid_history_date_invalid"
    );

    // Date change keeping unpaid installment strictly after latest paid date succeeds & preserves inst1 date
    let ok_date = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{tx_id}"),
        &seeded.token,
        None,
        Some(serde_json::json!({ "date": "2026-01-20" })),
    )
    .await;
    assert_eq!(ok_date.status(), StatusCode::OK);
    let ok_json = json_body(ok_date).await;
    assert_eq!(ok_json["installments"][0]["date"], "2026-01-10T09:00");
    assert_eq!(ok_json["installments"][1]["date"], "2026-02-20T09:00");

    // Delete blocked while paid history exists without confirmation
    let del_blocked = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/cash_transactions/{tx_id}"),
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(del_blocked.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(del_blocked).await["error_key"],
        "paid_history_destroy_forbidden"
    );

    // Toggling installment 2 paid marks parent paid == true
    let toggle2 = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{tx_id}/installments/{inst2_id}/toggle_paid"),
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(json_body(toggle2).await["transaction"]["paid"], true);

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn cash_installments_index_period_default_sort_and_filters() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // Set preference default_cash_transaction_date_order = cash_transaction_date
    sqlx::query(
        "INSERT INTO user_preferences (user_id, default_cash_transaction_date_order, created_at, updated_at) \
         VALUES ($1, 'cash_transaction_date', NOW(), NOW())",
    )
    .bind(seeded.user_id)
    .execute(&pool)
    .await
    .unwrap();

    // Past overdue unpaid transaction in 2020-05
    let r1 = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Past Overdue Utility",
            "date": "2020-05-10",
            "price": -7500,
            "installments_count": 1,
            "paid": false
        })),
    )
    .await;
    assert_eq!(r1.status(), StatusCode::CREATED);

    // Future paid transaction in 2035-08
    let r2 = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Future Planned Pix",
            "date": "2035-08-15",
            "price": -12500,
            "installments_count": 1
        })),
    )
    .await;
    assert_eq!(r2.status(), StatusCode::CREATED);
    let r2_json = json_body(r2).await;
    let tx2_id = r2_json["transaction"]["id"].as_i64().unwrap();
    let inst2_id = r2_json["installments"][0]["id"].as_i64().unwrap();
    let _ = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{tx2_id}/installments/{inst2_id}/toggle_paid"),
        &seeded.token,
        None,
        None,
    )
    .await;

    // Default query picks upcoming month_year (203508) and reports preference sort order
    let idx_default = send_authed(&app, "GET", "/api/v1/cash_installments", &seeded.token, None, None).await;
    assert_eq!(idx_default.status(), StatusCode::OK);
    let idx_json = json_body(idx_default).await;
    assert_eq!(idx_json["default_sort_order"], "cash_transaction_date");
    assert_eq!(idx_json["default_month_year"], 203_508);
    assert_eq!(idx_json["active_month_years"], serde_json::json!([203_508]));
    assert_eq!(idx_json["rows"].as_array().unwrap().len(), 1);
    assert_eq!(idx_json["rows"][0]["description"], "Future Planned Pix");
    assert_eq!(idx_json["rows"][0]["can_be_destroyed"], true);
    assert_eq!(idx_json["total_filtered_cents"], -12500);

    // Overdue filter + all_month_years returns only the 2020 overdue installment
    let idx_overdue = send_authed(
        &app,
        "GET",
        "/api/v1/cash_installments?all_month_years=true&paid_state=overdue&from_date=2020-01-01&to_date=2020-12-31",
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(idx_overdue.status(), StatusCode::OK);
    let overdue_json = json_body(idx_overdue).await;
    assert_eq!(overdue_json["rows"].as_array().unwrap().len(), 1);
    assert_eq!(overdue_json["rows"][0]["description"], "Past Overdue Utility");
    assert_eq!(overdue_json["total_filtered_cents"], -7500);

    // Bulk partial pay splits installment + increments cash_installments_count; transfer_multiple shifts period & date
    let split_tx = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Split Target Pix",
            "date": "2036-01-10",
            "price": -10000,
            "installments_count": 1,
            "paid": false
        })),
    )
    .await;
    assert_eq!(split_tx.status(), StatusCode::CREATED);
    let split_json = json_body(split_tx).await;
    let split_tx_id = split_json["transaction"]["id"].as_i64().unwrap();
    let split_inst_id = split_json["installments"][0]["id"].as_i64().unwrap();

    let pay_res = send_authed(
        &app,
        "POST",
        "/api/v1/cash_installments/pay_multiple",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "installment_ids": [split_inst_id],
            "date": "2036-01-10",
            "price_cents": -4000
        })),
    )
    .await;
    assert_eq!(pay_res.status(), StatusCode::OK);

    let after_split = send_authed(
        &app,
        "GET",
        &format!("/api/v1/cash_transactions/{split_tx_id}"),
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(after_split.status(), StatusCode::OK);
    let after_split_json = json_body(after_split).await;
    let insts = after_split_json["installments"].as_array().unwrap();
    assert_eq!(insts.len(), 2);
    assert_eq!(insts[0]["price"], -4000);
    assert_eq!(insts[0]["paid"], true);
    assert_eq!(insts[1]["price"], -6000);
    assert_eq!(insts[1]["paid"], false);
    assert_eq!(insts[1]["date"], "2036-01-11T00:00");

    let rem_inst_id = insts[1]["id"].as_i64().unwrap();
    let transfer_res = send_authed(
        &app,
        "POST",
        "/api/v1/cash_installments/transfer_multiple",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "installment_ids": [rem_inst_id],
            "reference_date": "2036-03",
            "date": "2036-03-05"
        })),
    )
    .await;
    assert_eq!(transfer_res.status(), StatusCode::OK);

    let after_transfer = send_authed(
        &app,
        "GET",
        &format!("/api/v1/cash_transactions/{split_tx_id}"),
        &seeded.token,
        None,
        None,
    )
    .await;
    let after_transfer_json = json_body(after_transfer).await;
    assert_eq!(after_transfer_json["installments"][1]["month"], 3);
    assert_eq!(after_transfer_json["installments"][1]["year"], 2036);
    assert_eq!(after_transfer_json["installments"][1]["date"], "2036-03-05T09:00");

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn slice1_cash_brt_time_autopaids_unaccent_and_installment_audit_item_type() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let now_br = finance_domain::now_brasilia();
    let future_br = now_br + chrono::Duration::minutes(10);
    let past_br = now_br - chrono::Duration::minutes(10);
    let future_str = future_br.format("%Y-%m-%dT%H:%M").to_string();
    let past_str = past_br.format("%Y-%m-%dT%H:%M").to_string();

    // 1. Create cash tx 10 minutes in the future -> defaults to unpaid and preserves real time
    let created_future = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "ÁGUA CASA RENO",
            "date": future_str,
            "price": -5000,
            "installments_count": 1
        })),
    )
    .await;
    assert_eq!(created_future.status(), StatusCode::CREATED);
    let future_json = json_body(created_future).await;
    let future_tx_id = future_json["transaction"]["id"].as_i64().unwrap();
    let future_inst_id = future_json["installments"][0]["id"].as_i64().unwrap();
    assert_eq!(future_json["installments"][0]["paid"], false);
    assert_eq!(future_json["transaction"]["paid"], false);

    // Verify stored UTC timestamp matches future_br converted to UTC
    let expected_future_utc =
        finance_domain::brasilia_naive_to_utc_naive(future_br.naive_local());
    let stored_future_utc: chrono::NaiveDateTime =
        sqlx::query_scalar("SELECT date FROM installments WHERE id = $1")
            .bind(future_inst_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        stored_future_utc.format("%Y-%m-%d %H:%M").to_string(),
        expected_future_utc.format("%Y-%m-%d %H:%M").to_string()
    );

    // 2. Unaccent search: "agua casa reno" matches "ÁGUA CASA RENO"
    let search_res = send_authed(
        &app,
        "GET",
        "/api/v1/cash_installments?all_month_years=true&search=agua%20casa%20reno",
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(search_res.status(), StatusCode::OK);
    let search_json = json_body(search_res).await;
    assert_eq!(search_json["rows"].as_array().unwrap().len(), 1);
    assert_eq!(search_json["rows"][0]["description"], "ÁGUA CASA RENO");

    // 3. Move cash tx from future into the past -> auto-flags installment as paid
    let edit_past = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{future_tx_id}"),
        &seeded.token,
        None,
        Some(serde_json::json!({ "date": past_str })),
    )
    .await;
    assert_eq!(edit_past.status(), StatusCode::OK);
    let edit_past_json = json_body(edit_past).await;
    assert_eq!(edit_past_json["installments"][0]["paid"], true);
    assert_eq!(edit_past_json["transaction"]["paid"], true);

    // 4. toggle_paid writes audit item_type == "Installment" (not "CashInstallment")
    let toggle_res = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{future_tx_id}/installments/{future_inst_id}/toggle_paid"),
        &seeded.token,
        None,
        None,
    )
    .await;
    assert_eq!(toggle_res.status(), StatusCode::OK);
    let audit_item_type: String = sqlx::query_scalar(
        "SELECT item_type FROM audit_versions \
         WHERE owner_id = $1 AND item_id = $2 \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(seeded.user_id)
    .bind(future_inst_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_item_type, "Installment");

    // 5. pay_multiple converts BRT 09:06 -> 12:06 UTC (renders back as 09:06 BRT)
    let pay_res = send_authed(
        &app,
        "POST",
        "/api/v1/cash_installments/pay_multiple",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "installment_ids": [future_inst_id],
            "date": "2026-12-22T09:06"
        })),
    )
    .await;
    assert_eq!(pay_res.status(), StatusCode::OK);
    let paid_utc: chrono::NaiveDateTime =
        sqlx::query_scalar("SELECT date FROM installments WHERE id = $1")
            .bind(future_inst_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        paid_utc.format("%Y-%m-%d %H:%M").to_string(),
        "2026-12-22 12:06"
    );

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn cash_default_unpaid_and_piggy_bank_installment_date_recalculates_balance() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // BUG-10: past-dated cash transaction defaults to paid = false when paid is omitted
    let past_resp = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Past Unpaid Default",
            "date": "2026-01-01T10:00",
            "price": -1000,
            "installments_count": 1
        })),
    )
    .await;
    assert_eq!(past_resp.status(), StatusCode::CREATED);
    let past_json = json_body(past_resp).await;
    assert_eq!(past_json["transaction"]["paid"], false);
    assert_eq!(past_json["installments"][0]["paid"], false);
    let tx_a_inst_id = past_json["installments"][0]["id"].as_i64().unwrap();

    // BUG-12: Piggy Bank Return cash tx installment date/month/year update persists & recalculates balances
    let main_context_id: i64 = sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND main = true LIMIT 1",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let pb_tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, description, comment, date, month, year, starting_price, price, \
             paid, imported, cash_transaction_type, cash_installments_count, created_at, updated_at) \
         VALUES \
            ($1, $2, 'COFRINHO LIMITE GARANTIDO', '', '2026-02-01 12:00:00', 2, 2026, 5000, 5000, \
             false, false, 'PiggyBank', 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(seeded.user_id)
    .bind(main_context_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let pb_inst_id: i64 = sqlx::query_scalar(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, \
             starting_price, price, paid, cash_installments_count, balance, order_id, created_at, updated_at) \
         VALUES \
            ('CashInstallment', $1, 1, '2026-02-01 12:00:00', 2, 2026, 5000, 5000, false, 1, 0, 0, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(pb_tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let upd_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{pb_tx_id}"),
        &seeded.token,
        None,
        Some(serde_json::json!({
            "installments": [{
                "id": pb_inst_id,
                "number": 1,
                "date": "2025-12-15T09:00",
                "month": 12,
                "year": 2025,
                "price": 5000
            }]
        })),
    )
    .await;
    assert_eq!(upd_resp.status(), StatusCode::OK);
    let upd_json = json_body(upd_resp).await;
    assert_eq!(upd_json["installments"][0]["date"], "2025-12-15T09:00");
    assert_eq!(upd_json["installments"][0]["month"], 12);
    assert_eq!(upd_json["installments"][0]["year"], 2025);

    // After moving PiggyBank (+5000) to 12/2025 before tx_a (-1000) in 01/2026,
    // pb balance = 5000 (order 0) and tx_a balance = 4000 (order 1).
    let (pb_bal, pb_ord): (i32, i32) =
        sqlx::query_as("SELECT balance, order_id FROM installments WHERE id = $1")
            .bind(pb_inst_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (a_bal, a_ord): (i32, i32) =
        sqlx::query_as("SELECT balance, order_id FROM installments WHERE id = $1")
            .bind(tx_a_inst_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((pb_bal, pb_ord), (5000, 0));
    assert_eq!((a_bal, a_ord), (4000, 1));

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn cash_installment_index_always_sorts_investment_first_within_ref_month_year() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let main_context_id: i64 = sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND main = true LIMIT 1",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Earlier regular tx (2027-04-01 00:01)
    let early_resp = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Early Regular",
            "date": "2027-04-01T00:01",
            "price": -1000,
            "installments_count": 1,
            "paid": false
        })),
    )
    .await;
    assert_eq!(early_resp.status(), StatusCode::CREATED);

    // Later regular tx (2027-04-20 23:59)
    let late_resp = send_authed(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.token,
        None,
        Some(serde_json::json!({
            "description": "Late Regular",
            "date": "2027-04-20T23:59",
            "price": -2000,
            "installments_count": 1,
            "paid": false
        })),
    )
    .await;
    assert_eq!(late_resp.status(), StatusCode::CREATED);

    // Investment rollup tx (2027-04-01 12:00 — strictly between Early and Late)
    let inv_tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, description, comment, date, month, year, starting_price, price, \
             paid, imported, cash_transaction_type, cash_installments_count, created_at, updated_at) \
         VALUES \
            ($1, $2, 'Investment Rollup April', '', '2027-04-01 12:00:00', 4, 2027, 5000, 5000, \
             true, false, 'Investment', 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(seeded.user_id)
    .bind(main_context_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let _: i64 = sqlx::query_scalar(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, \
             starting_price, price, paid, cash_installments_count, balance, order_id, created_at, updated_at) \
         VALUES \
            ('CashInstallment', $1, 1, '2027-04-01 12:00:00', 4, 2027, 5000, 5000, true, 1, 0, 0, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(inv_tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    for dir in ["asc", "desc"] {
        let resp = send_authed(
            &app,
            "GET",
            &format!("/api/v1/cash_installments?month_year=202704&direction={dir}"),
            &seeded.token,
            None,
            None,
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK, "dir={dir}");
        let body = json_body(resp).await;
        let items = body["rows"].as_array().unwrap();
        assert_eq!(items.len(), 3, "dir={dir}: {items:?}");
        assert_eq!(
            items[0]["description"], "Investment Rollup April",
            "Investment must come first for direction={dir}, got {items:?}"
        );
    }

    cleanup(&pool, seeded.user_id).await;
}
