-- Add migration script here

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- Registered ESP32 devices
CREATE TABLE devices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    device_id VARCHAR(100) UNIQUE NOT NULL,
    name VARCHAR(150) NOT NULL,
    device_type VARCHAR(100) DEFAULT 'ESP32-WROVER',
    location VARCHAR(150),

    status VARCHAR(20) NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'banned', 'revoked')),

    token_hash TEXT,

    last_seen TIMESTAMPTZ,
    registered_at TIMESTAMPTZ DEFAULT NOW(),
    banned_at TIMESTAMPTZ,
    ban_reason TEXT
);

-- Device telemetry
CREATE TABLE telemetry (
    id BIGSERIAL PRIMARY KEY,
    device_id VARCHAR(100) NOT NULL REFERENCES devices(device_id),
    payload JSONB NOT NULL,
    received_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX idx_telemetry_device_time
ON telemetry(device_id, received_at DESC);

-- Remote commands
CREATE TABLE device_commands (
    id BIGSERIAL PRIMARY KEY,
    device_id VARCHAR(100) NOT NULL REFERENCES devices(device_id),
    command VARCHAR(50) NOT NULL,
    status VARCHAR(20) DEFAULT 'pending',
    created_at TIMESTAMPTZ DEFAULT NOW(),
    delivered_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ
);

-- Lighting events
CREATE TABLE light_events (
    id BIGSERIAL PRIMARY KEY,
    device_id VARCHAR(100) NOT NULL REFERENCES devices(device_id),
    light_id VARCHAR(100) NOT NULL,
    state BOOLEAN NOT NULL,
    recorded_at TIMESTAMPTZ DEFAULT NOW()
);

-- Administrator audit log
CREATE TABLE audit_logs (
    id BIGSERIAL PRIMARY KEY,
    action VARCHAR(100) NOT NULL,
    device_id VARCHAR(100),
    details JSONB,
    created_at TIMESTAMPTZ DEFAULT NOW()
);



-- Delete all existing data
TRUNCATE TABLE
    telemetry,
    device_commands,
    light_events,
    audit_logs,
    devices
RESTART IDENTITY CASCADE;