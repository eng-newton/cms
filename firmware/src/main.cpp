
#include <Arduino.h>
#include <WiFi.h>
#include <HTTPClient.h>
#include <ArduinoJson.h>

// ======================================
//  DEVICE CONFIGURATION
// ======================================

const char* WIFI_SSID = "";
const char* WIFI_PASSWORD = "";

const char* API_BASE = "http://192.168.100.55:3000";

const char* DEVICE_ID = "0200300";

const char* DEVICE_TOKEN = "jiUrX77LKVA29R9cZYVY1NdtfivtdVoc";


// ======================================
// HARDWARE
// ======================================

#define RELAY_PIN 26

// Change this if your relay module is active HIGH.
#define RELAY_ON HIGH
#define RELAY_OFF LOW

bool lightOn = false;

// ======================================
// TIMERS
// ======================================

unsigned long lastTelemetry = 0;
unsigned long lastCommandCheck = 0;

const unsigned long TELEMETRY_INTERVAL = 10000;
const unsigned long COMMAND_INTERVAL = 2000;

// ======================================
// WIFI
// ======================================

void connectWiFi() {

    WiFi.mode(WIFI_STA);

    WiFi.begin(WIFI_SSID, WIFI_PASSWORD);

    Serial.print("Connecting to WiFi");

    while (WiFi.status() != WL_CONNECTED) {
        delay(500);
        Serial.print(".");
    }

    Serial.println("\nWiFi connected!");

    Serial.print("Device IP: ");
    Serial.println(WiFi.localIP());
}

// ======================================
// AUTHENTICATED HTTP CLIENT
// ======================================

bool beginRequest(HTTPClient& http, const String& url) {

    if (!http.begin(url)) {
        Serial.println("HTTP initialization failed");
        return false;
    }

    http.addHeader("Content-Type", "application/json");

    http.addHeader(
        "Authorization",
        String("Bearer ") + DEVICE_TOKEN
    );

    http.setTimeout(5000);

    return true;
}

// ======================================
// SEND TELEMETRY
// ======================================

void sendTelemetry() {

    if (WiFi.status() != WL_CONNECTED) {
        return;
    }

    HTTPClient http;

    String url = String(API_BASE) + "/api/device/telemetry";

    if (!beginRequest(http, url)) {
        return;
    }

    JsonDocument doc;

    doc["device_id"] = DEVICE_ID;
    doc["device_type"] = "ESP32-WROVER";

    doc["uptime_seconds"] = millis() / 1000;

    doc["wifi_rssi"] = WiFi.RSSI();

    doc["message"] = "Vendica telemetry update";

    JsonObject outputs = doc["outputs"].to<JsonObject>();

    outputs["living_room_light"] = lightOn;

    String payload;

    serializeJson(doc, payload);

    Serial.println("\nSending telemetry:");
    Serial.println(payload);

    int response = http.POST(payload);

    Serial.print("Telemetry HTTP: ");
    Serial.println(response);

    if (response > 0) {
        Serial.println(http.getString());
    } else {
        Serial.println(http.errorToString(response));
    }

    http.end();
}

// ======================================
// ACKNOWLEDGE COMMAND
// ======================================

void acknowledgeCommand(int commandId, bool success) {

    HTTPClient http;

    String url = String(API_BASE) +
        "/api/device/commands/" +
        String(commandId) +
        "/ack";

    if (!beginRequest(http, url)) {
        return;
    }

    JsonDocument doc;

    doc["success"] = success;

    String payload;

    serializeJson(doc, payload);

    int response = http.POST(payload);

    Serial.print("Command acknowledgement: ");
    Serial.println(response);

    http.end();
}

// ======================================
// APPLY LIGHT COMMAND
// ======================================

bool executeCommand(String command) {

    if (command == "light_on") {

        digitalWrite(RELAY_PIN, RELAY_ON);

        lightOn = true;

        Serial.println("LIGHT TURNED ON");

        return true;
    }

    if (command == "light_off") {

        digitalWrite(RELAY_PIN, RELAY_OFF);

        lightOn = false;

        Serial.println("LIGHT TURNED OFF");

        return true;
    }

    Serial.println("Unknown command!");

    return false;
}

// ======================================
// FETCH COMMANDS
// ======================================

void checkCommands() {

    if (WiFi.status() != WL_CONNECTED) {
        return;
    }

    HTTPClient http;

    String url = String(API_BASE) +
        "/api/device/commands/next";

    if (!beginRequest(http, url)) {
        return;
    }

    int response = http.GET();

    if (response == 200) {

        String body = http.getString();

        JsonDocument doc;

        DeserializationError error =
            deserializeJson(doc, body);

        if (!error) {

            JsonArray commands = doc["commands"].as<JsonArray>();

            for (JsonObject item : commands) {

                int commandId = item["id"] | 0;

                String command = item["command"] | "";

                Serial.print("Received command: ");
                Serial.println(command);

                bool success = executeCommand(command);

                acknowledgeCommand(commandId, success);
            }
        }

    } else if (response < 0) {

        Serial.println(http.errorToString(response));

    }

    http.end();
}

// ======================================
// SETUP
// ======================================

void setup() {

    Serial.begin(115200);

    delay(1000);

    Serial.println("\n================================");
    Serial.println("       VENDICA ESP32");
    Serial.println("================================");

    pinMode(RELAY_PIN, OUTPUT);

    digitalWrite(RELAY_PIN, RELAY_OFF);

    connectWiFi();

    sendTelemetry();

    lastTelemetry = millis();

    lastCommandCheck = millis();
}

// ======================================
// MAIN LOOP
// ======================================

void loop() {

    if (WiFi.status() != WL_CONNECTED) {

        Serial.println("WiFi disconnected!");

        connectWiFi();
    }

    unsigned long now = millis();

    if (now - lastTelemetry >= TELEMETRY_INTERVAL) {

        sendTelemetry();

        lastTelemetry = now;
    }

    if (now - lastCommandCheck >= COMMAND_INTERVAL) {

        checkCommands();

        lastCommandCheck = now;
    }

    delay(50);
}
