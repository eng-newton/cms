# Controller Management System (CMS)

A centralized platform for registering, connecting, monitoring, and managing multiple hardware controllers (such as ESP32 nodes and industrial/IoT relays) from a single interface. It supports device onboarding, live status tracking, remote control, and history-aware checks.

## System Architecture

CMS is split into three layers:
- **Firmware (`firmware/`)**: PlatformIO ESP32 codebase handling Wi-Fi/MQTT/HTTP telemetry, relay actuation, and a local 3-sample sliding buffer for edge debounce/fault checks.
- **Server (`server/`)**: Rust/Axum backend with SQLx migrations and persistence for controller registration, command dispatch, and event history.
- **Dashboard (`dashboard/`)**: Static web UI (`index.html`, `app.js`, `style.css`) for viewing controllers, toggling states, and inspecting recent transitions.

### 1. Dashboard Overview
![CMS Dashboard](screenshots/overview.png)

### 2. Registering a Controller
![Controller Registration](screenshots/registering.png)

### 3. Replace the Token in the firmware Code to Connect the Controller
![Device Management](screenshots/token.png)

### 4. Registered Controllers
![Registered Controllers](screenshots/registered.png)

### 5. Server Running
![CMS Server](screenshots/server.png)

## Technology Stack

- **Embedded / Firmware**: C/C++, PlatformIO, ESP32
- **Backend**: Rust, Axum, Tokio, SQLx, Serde, PostgreSQL
- **Frontend**: HTML5, CSS3, Vanilla JavaScript
- **Tooling**: Git, Windows Terminal / WSL2

## Communication Architecture

1. **Registration & Heartbeat**: Controllers register with a unique ID and report periodic telemetry/health to the Axum API.
2. **Control Path**: Dashboard actions dispatch state commands to the server, which queues or forwards them to the target controller.
3. **Last-3 Detection (Edge + Server)**:
   - **Firmware**: Circular buffer of length 3 suppresses spurious relay/alert triggers until 3 matching samples/events occur.
   - **Server**: Windowed query (`ROW_NUMBER() OVER (PARTITION BY device_id ORDER BY recorded_at DESC)`) exposes the latest 3 events per controller for UI badges and fault rules.

## Future Improvements

- Replace HTTP polling with WebSockets or MQTT broker fan-out for sub-second state updates.
- Add per-device auth tokens, TLS termination, and role-based access control.
- Persist configurable "last-3" alert rules (consecutive faults, flap detection, or offline streaks) per controller.
- Add automated integration tests for API routes and PlatformIO CI builds.