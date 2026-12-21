// Nano и N20 с питанием от 6 В
const int ENA = 9;
const int IN1 = 8;
const int IN2 = 7;

void setup() {
  pinMode(ENA, OUTPUT);
  pinMode(IN1, OUTPUT);
  pinMode(IN2, OUTPUT);
}

void loop() {
  digitalWrite(IN1, LOW);
  digitalWrite(IN2, HIGH);
  analogWrite(ENA, 255);
  delay(2500);
  analogWrite(ENA, 128);
  delay(2500);
  analogWrite(ENA, 0);
  delay(1500);
}
