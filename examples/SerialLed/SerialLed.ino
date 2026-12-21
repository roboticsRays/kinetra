// Отправьте 1, 0 или ? через монитор порта.
const byte LED = 13;
bool enabled = false;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
  Serial.println("1 — включить, 0 — выключить, ? — состояние");
}

void loop() {
  while (Serial.available() > 0) {
    char cmd = Serial.read();
    if (cmd == '1' || cmd == '0') {
      enabled = cmd == '1';
      digitalWrite(LED, enabled);
    }

    if (cmd == '1' || cmd == '0' || cmd == '?') {
      if (enabled) Serial.println("Светодиод включён");
      else Serial.println("Светодиод выключен");
    } else if (cmd != '\r' && cmd != '\n') {
      Serial.println("Введите 1, 0 или ?");
    }
  }
}
