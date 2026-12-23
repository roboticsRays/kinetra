// Колесо на валу TT, драйвер L298N, канал A
// Наблюдайте за оранжевой меткой в режиме «Симуляция».
// Знак скорости задаёт направление. Ноль останавливает мотор.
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
  if (speed == 0) {
    // Оба выхода на одном уровне. Драйвер тормозит колесо.
    analogWrite(ENA, 255);
  } else {
    analogWrite(ENA, abs(speed));
  }
}

void loop() {
  drive(255);
  delay(3000);
  drive(0);
  delay(900);
  drive(-255);
  delay(3000);
  drive(0);
  delay(900);
}
