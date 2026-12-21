// Мотор TT и L298N, канал A
const int ENA = 9;
const int IN1 = 8;
const int IN2 = 7;

void setup() {
  pinMode(ENA, OUTPUT);
  pinMode(IN1, OUTPUT);
  pinMode(IN2, OUTPUT);
}

void drive(int speed) {
  digitalWrite(IN1, speed < 0);
  digitalWrite(IN2, speed > 0);
  analogWrite(ENA, abs(speed));
}

void loop() {
  drive(255);
  delay(2500);
  drive(0);
  delay(1500);
  drive(-128);
  delay(2500);
  drive(0);
  delay(1500);
}
