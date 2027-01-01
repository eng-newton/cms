
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};

use chrono::{DateTime, Utc};
use rand::distr::Alphanumeric;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use std::sync::Arc;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
struct AppState {
    db: PgPool,
    admin_token: String,
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::to_owned)
}

fn is_admin(headers: &HeaderMap, state: &AppState) -> bool {
    bearer(headers)
        .map(|token| token == state.admin_token)
        .unwrap_or(false)
}

async fn authenticate_device(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<String, StatusCode> {
    let token = bearer(headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let hash = hash_token(&token);

    let device_id = sqlx::query_scalar::<_, String>(
        "SELECT device_id FROM devices
         WHERE token_hash = $1 AND status = 'active'"
    )
    .bind(hash)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    device_id.ok_or(StatusCode::UNAUTHORIZED)
}

// ---------------- DEVICE REGISTRATION ----------------

#[derive(Deserialize)]
struct RegisterDevice {
    device_id: String,
    name: String,
    device_type: Option<String>,
    location: Option<String>,
}

async fn register_device(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<RegisterDevice>,
) -> Result<Json<Value>, StatusCode> {

    if !is_admin(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    if input.device_id.trim().is_empty()
        || input.name.trim().is_empty()
        || input.device_id.len() > 100
        || input.name.len() > 150
    {
        return Err(StatusCode::BAD_REQUEST);
    }

let token: String = rand::rng()
    .sample_iter(&Alphanumeric)
    .take(32)
    .map(char::from)
    .collect();

    let token_hash = hash_token(&token);

    let result = sqlx::query(
        "INSERT INTO devices
        (device_id, name, device_type, location, token_hash, status)
        VALUES ($1, $2, $3, $4, $5, 'active')"
    )
    .bind(&input.device_id)
    .bind(&input.name)
    .bind(input.device_type.unwrap_or("ESP32-WROVER".into()))
    .bind(input.location)
    .bind(token_hash)
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            Ok(Json(json!({
                "success": true,
                "message": "Device registered",
                "device_id": input.device_id,
                "device_token": token,
                "warning": "Save this token securely. It will not be shown again."
            })))
        }
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("devices_device_id_key") =>
        {
            Err(StatusCode::CONFLICT)
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// ---------------- LIST DEVICES ----------------

#[derive(Serialize, FromRow)]
struct DeviceRecord {
    device_id: String,
    name: String,
    device_type: Option<String>,
    location: Option<String>,
    status: String,
    last_seen: Option<DateTime<Utc>>,
    registered_at: DateTime<Utc>,
    connectivity: String,
}

async fn list_devices(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<DeviceRecord>>, StatusCode> {

    if !is_admin(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let devices = sqlx::query_as::<_, DeviceRecord>(
        "SELECT device_id, name, device_type, location,
         status, last_seen, registered_at,
         CASE
           WHEN status = 'banned' THEN 'banned'
           WHEN status = 'revoked' THEN 'revoked'
           WHEN last_seen > NOW() - INTERVAL '45 seconds' THEN 'online'
           ELSE 'offline'
         END AS connectivity
         FROM devices ORDER BY registered_at DESC"
    )
    .fetch_all(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(devices))
}

// ---------------- BAN DEVICE ----------------

async fn ban_device(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
) -> Result<Json<Value>, StatusCode> {

    if !is_admin(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let result = sqlx::query(
        "UPDATE devices
         SET status = 'banned',
             banned_at = NOW()
         WHERE device_id = $1 AND status = 'active'"
    )
    .bind(&device_id)
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    sqlx::query(
        "INSERT INTO audit_logs(action, device_id)
         VALUES ('device_banned', $1)"
    )
    .bind(&device_id)
    .execute(&state.db)
    .await
    .ok();

    Ok(Json(json!({
        "success": true,
        "message": "Device banned",
        "device_id": device_id
    })))
}

// ---------------- UNBAN DEVICE ----------------

async fn unban_device(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
) -> Result<Json<Value>, StatusCode> {

    if !is_admin(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let result = sqlx::query(
        "UPDATE devices
         SET status = 'active',
             banned_at = NULL,
             ban_reason = NULL
         WHERE device_id = $1 AND status = 'banned'"
    )
    .bind(&device_id)
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(json!({
        "success": true,
        "message": "Device unbanned"
    })))
}

// ---------------- REVOKE DEVICE ----------------

async fn revoke_device(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
) -> Result<Json<Value>, StatusCode> {

    if !is_admin(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let result = sqlx::query(
        "UPDATE devices
         SET status = 'revoked',
             token_hash = NULL
         WHERE device_id = $1 AND status != 'revoked'"
    )
    .bind(&device_id)
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(json!({
        "success": true,
        "message": "Device credentials revoked"
    })))
}

// ---------------- RECEIVE TELEMETRY ----------------

async fn receive_telemetry(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, StatusCode> {

    let authenticated_id = authenticate_device(&headers, &state).await?;

    let reported_id = payload["device_id"]
        .as_str()
        .ok_or(StatusCode::BAD_REQUEST)?;

    if reported_id != authenticated_id {
        return Err(StatusCode::FORBIDDEN);
    }

    let mut tx = state.db.begin()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    sqlx::query(
        "INSERT INTO telemetry(device_id, payload)
         VALUES ($1, $2)"
    )
    .bind(&authenticated_id)
    .bind(&payload)
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    sqlx::query(
        "UPDATE devices SET last_seen = NOW()
         WHERE device_id = $1"
    )
    .bind(&authenticated_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Record only actual light state transitions.
    if let Some(outputs) = payload.get("outputs").and_then(Value::as_object) {
        for (light_id, value) in outputs {
            if let Some(on) = value.as_bool() {
                let previous = sqlx::query_scalar::<_, bool>(
                    "SELECT state FROM light_events
                     WHERE device_id = $1 AND light_id = $2
                     ORDER BY recorded_at DESC LIMIT 1"
                )
                .bind(&authenticated_id)
                .bind(light_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

                if previous != Some(on) {
                    sqlx::query(
                        "INSERT INTO light_events
                         (device_id, light_id, state)
                         VALUES ($1, $2, $3)"
                    )
                    .bind(&authenticated_id)
                    .bind(light_id)
                    .bind(on)
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                }
            }
        }
    }

    tx.commit()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(json!({
        "success": true,
        "device_id": authenticated_id,
        "message": "Telemetry received"
    })))
}

// ---------------- QUEUE REMOTE COMMANDS ----------------

#[derive(Deserialize)]
struct NewCommand {
    command: String,
}

async fn create_command(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
    Json(input): Json<NewCommand>,
) -> Result<Json<Value>, StatusCode> {

    if !is_admin(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    if !["light_on", "light_off"].contains(&input.command.as_str()) {
        return Err(StatusCode::BAD_REQUEST);
    }

    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(
            SELECT 1 FROM devices
            WHERE device_id = $1 AND status = 'active'
        )"
    )
    .bind(&device_id)
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !exists {
        return Err(StatusCode::NOT_FOUND);
    }

    let id = sqlx::query_scalar::<_, i64>(
        "INSERT INTO device_commands(device_id, command)
         VALUES ($1, $2) RETURNING id"
    )
    .bind(&device_id)
    .bind(&input.command)
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(json!({
        "success": true,
        "command_id": id,
        "command": input.command
    })))
}

// ---------------- DEVICE FETCHES COMMANDS ----------------

#[derive(Serialize, FromRow)]
struct DeviceCommand {
    id: i64,
    command: String,
}

async fn get_commands(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {

    let device_id = authenticate_device(&headers, &state).await?;

    let commands = sqlx::query_as::<_, DeviceCommand>(
        "WITH picked AS (
            SELECT id FROM device_commands
            WHERE device_id = $1 AND status = 'pending'
            ORDER BY id
            FOR UPDATE SKIP LOCKED
            LIMIT 10
         )
         UPDATE device_commands AS c
         SET status = 'delivered',
             delivered_at = NOW()
         FROM picked
         WHERE c.id = picked.id
         RETURNING c.id, c.command"
    )
    .bind(&device_id)
    .fetch_all(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(json!({
        "commands": commands
    })))
}

// ---------------- COMMAND ACKNOWLEDGEMENT ----------------

#[derive(Deserialize)]
struct CommandAck {
    success: bool,
}

async fn acknowledge_command(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<CommandAck>,
) -> Result<Json<Value>, StatusCode> {

    let device_id = authenticate_device(&headers, &state).await?;

    let result = sqlx::query(
        "UPDATE device_commands
         SET status = $1, completed_at = NOW()
         WHERE id = $2 AND device_id = $3 AND status = 'delivered'"
    )
    .bind(if input.success { "completed" } else { "failed" })
    .bind(id)
    .bind(&device_id)
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(json!({
        "success": true,
        "message": "Command acknowledgement recorded"
    })))
}

// ---------------- SERVER ----------------

#[tokio::main]
async fn main() {

    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL missing");

    let admin_token = std::env::var("ADMIN_TOKEN")
        .expect("ADMIN_TOKEN missing");

    let db = PgPool::connect(&database_url)
        .await
        .expect("Database connection failed");

    let state = Arc::new(AppState {
        db,
        admin_token,
    });

    let app = Router::new()
        .route("/api/admin/devices", post(register_device))
        .route("/api/admin/devices", get(list_devices))
        .route("/api/admin/devices/{id}/ban", post(ban_device))
        .route("/api/admin/devices/{id}/unban", post(unban_device))
        .route("/api/admin/devices/{id}/revoke", post(revoke_device))
        .route("/api/admin/devices/{id}/commands", post(create_command))
        .route("/api/device/telemetry", post(receive_telemetry))
        .route("/api/device/commands/next", get(get_commands))
        .route("/api/device/commands/{id}/ack", post(acknowledge_command))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let address = std::env::var("BIND_ADDRESS")
        .unwrap_or_else(|_| "0.0.0.0:3000".to_string());

    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .expect("Could not bind server");

    println!("Vendica IoT API running on {}", address);

    axum::serve(listener, app)
        .await
        .expect("Server failed");
}
