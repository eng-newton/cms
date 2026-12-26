const API = "http://localhost:3000";

let adminToken = localStorage.getItem("vendica_admin_token") || "";
let devices = [];

const $ = id => document.getElementById(id);

$("adminToken").value = adminToken;

// =========================
// HELPERS & TOAST
// =========================
function escapeHTML(value) {
    return String(value ?? "").replace(/[&<>"']/g, char => ({
        "&": "&amp;",
        "<": "&lt;",
        ">": "&gt;",
        '"': "&quot;",
        "'": "&#39;"
    })[char]);
}

function showToast(message, type = "success") {
    let container = document.getElementById("toastContainer");
    if (!container) {
        container = document.createElement("div");
        container.id = "toastContainer";
        container.style.cssText = [
            "position: fixed",
            "bottom: 24px",
            "right: 24px",
            "display: flex",
            "flex-direction: column",
            "gap: 10px",
            "z-index: 50"
        ].join(";");
        document.body.appendChild(container);
    }

    const toast = document.createElement("div");
    const isError = type === "error";
    toast.textContent = message;
    toast.style.cssText = [
        "padding: 12px 16px",
        "border-radius: 10px",
        "font-size: 13px",
        "font-weight: 500",
        "color: #ffffff",
        `background: ${isError ? "#dc2626" : "#0f172a"}`,
        "box-shadow: 0 10px 25px rgba(15, 23, 42, 0.22)",
        "border: 1px solid rgba(255,255,255,0.08)",
        "transition: opacity 0.25s ease, transform 0.25s ease",
        "opacity: 0",
        "transform: translateY(8px)"
    ].join(";");

    container.appendChild(toast);
    requestAnimationFrame(() => {
        toast.style.opacity = "1";
        toast.style.transform = "translateY(0)";
    });

    setTimeout(() => {
        toast.style.opacity = "0";
        toast.style.transform = "translateY(8px)";
        setTimeout(() => toast.remove(), 250);
    }, 3200);
}

async function request(path, options = {}) {
    const response = await fetch(API + path, {
        ...options,
        headers: {
            "Content-Type": "application/json",
            "Authorization": `Bearer ${adminToken}`,
            ...options.headers
        }
    });

    const data = await response.json().catch(() => ({}));

    if (!response.ok) {
        throw new Error(data.message || `HTTP ${response.status}`);
    }

    return data;
}

// =========================
// SIDEBAR NAVIGATION
// =========================
document.querySelectorAll("nav a").forEach(link => {
    link.addEventListener("click", () => {
        document.querySelectorAll("nav a").forEach(a => a.classList.remove("active"));
        link.classList.add("active");
    });
});

// =========================
// AUTH
// =========================
$("saveToken").onclick = async () => {
    adminToken = $("adminToken").value.trim();

    if (!adminToken) {
        showToast("Enter your administrator token.", "error");
        return;
    }

    localStorage.setItem("vendica_admin_token", adminToken);
    const loaded = await loadDevices(true);
    if (loaded) showToast("Connected to Vendica API.");
};

// =========================
// REGISTER MODAL
// =========================
function openModal() {
    $("registrationResult").classList.add("hidden");
    $("registerModal").classList.remove("hidden");
}

function closeModal() {
    $("registerModal").classList.add("hidden");
}

$("openRegister").onclick = openModal;
$("closeRegister").onclick = closeModal;

$("registerModal").addEventListener("click", event => {
    if (event.target === $("registerModal")) closeModal();
});

document.addEventListener("keydown", event => {
    if (event.key === "Escape") closeModal();
});

$("registerForm").onsubmit = async event => {
    event.preventDefault();

    const submitBtn = event.target.querySelector('button[type="submit"]');
    const originalText = submitBtn.textContent;
    submitBtn.disabled = true;
    submitBtn.textContent = "Registering...";

    const form = new FormData(event.target);
    const body = Object.fromEntries(form.entries());

    try {
        const result = await request("/api/admin/devices", {
            method: "POST",
            body: JSON.stringify(body)
        });

        $("registrationResult").innerHTML = `
            <strong>Device registered successfully!</strong>
            <p>Device ID: ${escapeHTML(result.device_id)}</p>
            <p>Save this token securely. It will not be shown again.</p>
            <code>${escapeHTML(result.device_token)}</code>
            <button id="copyDeviceToken" type="button">Copy token</button>
        `;

        $("registrationResult").classList.remove("hidden");

        $("copyDeviceToken").onclick = async () => {
            try {
                await navigator.clipboard.writeText(result.device_token);
                $("copyDeviceToken").textContent = "Copied!";
                showToast("Device token copied to clipboard.");
                setTimeout(() => {
                    const btn = $("copyDeviceToken");
                    if (btn) btn.textContent = "Copy token";
                }, 2000);
            } catch {
                showToast("Could not copy token automatically.", "error");
            }
        };

        event.target.reset();
        await loadDevices();
        showToast(`Registered ${result.device_id}.`);
    } catch (error) {
        showToast("Registration failed: " + error.message, "error");
    } finally {
        submitBtn.disabled = false;
        submitBtn.textContent = originalText;
    }
};

// =========================
// LOAD & RENDER DEVICES
// =========================
async function loadDevices(showErrors = false) {
    if (!adminToken) return false;

    try {
        devices = await request("/api/admin/devices");
        renderDevices();
        renderLights();
        return true;
    } catch (error) {
        console.error(error);
        if (showErrors) {
            showToast("Could not load devices: " + error.message, "error");
        }
        return false;
    }
}

function renderDevices() {
    $("totalDevices").textContent = devices.length;
    $("onlineDevices").textContent =
        devices.filter(d => d.connectivity === "online").length;
    $("bannedDevices").textContent =
        devices.filter(d => d.status === "banned").length;

    $("deviceList").innerHTML = devices.map(device => {
        const statusClass =
            device.status === "banned" ? "banned" :
            device.connectivity === "online" ? "online" : "offline";

        const statusLabel =
            device.status === "active" ? device.connectivity : device.status;

        const safeId = encodeURIComponent(device.device_id);

        const action = device.status === "active"
            ? `<button class="danger" onclick="banDevice('${safeId}')">Ban</button>
               <button onclick="lightCommand('${safeId}','light_on')">Light ON</button>
               <button class="secondary" onclick="lightCommand('${safeId}','light_off')">Light OFF</button>`
            : device.status === "banned"
            ? `<button onclick="unbanDevice('${safeId}')">Unban</button>`
            : `<span class="badge offline">Access revoked</span>`;

        return `
            <div class="device-card">
                <h3>${escapeHTML(device.name)}</h3>
                <p>${escapeHTML(device.device_id)}</p>
                <p>${escapeHTML(device.device_type)}</p>
                <p>Location: ${escapeHTML(device.location || "Not specified")}</p>
                <span class="badge ${statusClass}">
                    ${escapeHTML(statusLabel)}
                </span>
                <p>Last seen: ${device.last_seen
                    ? escapeHTML(new Date(device.last_seen).toLocaleString())
                    : "Never"}</p>
                <div class="actions">${action}</div>
            </div>
        `;
    }).join("") || `<p style="color: var(--muted); font-size: 13.5px;">No devices registered yet.</p>`;
}

function renderLights() {
    const activeDevices = devices.filter(d => d.status === "active");

    $("lightList").innerHTML = activeDevices.map(device => {
        const safeId = encodeURIComponent(device.device_id);
        const lightState = device.outputs?.living_room_light ?? device.living_room_light;
        const isKnown = typeof lightState === "boolean";
        const stateText = isKnown ? (lightState ? "ON" : "OFF") : "Unknown";
        const stateClass = isKnown ? (lightState ? "light-on" : "light-off") : "light-off";
        const connectivityClass = device.connectivity === "online" ? "online" : "offline";

        return `
            <div class="device-card">
                <h3>${escapeHTML(device.name)}</h3>
                <p>${escapeHTML(device.location || "Not specified")}</p>
                <span class="badge ${connectivityClass}">
                    ${escapeHTML(device.connectivity || "offline")}
                </span>
                <p>Relay output: <span class="${stateClass}">${stateText}</span></p>
                <div class="actions">
                    <button onclick="lightCommand('${safeId}','light_on')">Turn ON</button>
                    <button class="secondary" onclick="lightCommand('${safeId}','light_off')">Turn OFF</button>
                </div>
            </div>
        `;
    }).join("") || `<p style="color: var(--muted); font-size: 13.5px;">Light states will appear after devices report telemetry.</p>`;
}

// =========================
// DEVICE ACTIONS
// =========================
async function banDevice(id) {
    if (!confirm("Are you sure you want to ban this device?")) return;

    try {
        await request(`/api/admin/devices/${id}/ban`, { method: "POST" });
        await loadDevices();
        showToast("Device banned.");
    } catch (error) {
        showToast(error.message, "error");
    }
}

async function unbanDevice(id) {
    try {
        await request(`/api/admin/devices/${id}/unban`, { method: "POST" });
        await loadDevices();
        showToast("Device unbanned.");
    } catch (error) {
        showToast(error.message, "error");
    }
}

async function lightCommand(id, command) {
    try {
        await request(`/api/admin/devices/${id}/commands`, {
            method: "POST",
            body: JSON.stringify({ command })
        });
        showToast(`Sent ${command === "light_on" ? "Light ON" : "Light OFF"} command.`);
        setTimeout(() => loadDevices(), 1500);
    } catch (error) {
        showToast(error.message, "error");
    }
}

// Refresh online/offline status every 5 seconds.
setInterval(() => {
    if (adminToken) loadDevices(false);
}, 5000);

if (adminToken) loadDevices(true);