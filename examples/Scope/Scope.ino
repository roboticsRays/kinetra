// Сравните ШИМ на двух пинах Arduino Nano.
// A — D9, B — D6. Общая земля — GND.
const byte A_PIN = 9;
const byte B_PIN = 6;

void setup() {
  pinMode(A_PIN, OUTPUT);
  pinMode(B_PIN, OUTPUT);
  analogWrite(A_PIN, 64);
  analogWrite(B_PIN, 160);
}

void loop() {
  delay(100);
}
