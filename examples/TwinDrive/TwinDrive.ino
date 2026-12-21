// A — левый мотор, B — правый.
// Перемычки ENA и ENB включены.
const int IN1 = 8;
const int IN2 = 7;
const int IN3 = 6;
const int IN4 = 5;

void setup() {
  pinMode(IN1, OUTPUT);
  pinMode(IN2, OUTPUT);
  pinMode(IN3, OUTPUT);
  pinMode(IN4, OUTPUT);
}

void drive(int left, int right) {
  digitalWrite(IN1, left < 0);
  digitalWrite(IN2, left > 0);
  digitalWrite(IN3, right < 0);
  digitalWrite(IN4, right > 0);
}

void loop() {
  drive(1, 1);   // Прямой ход
  delay(2000);
  drive(1, -1);  // Разворот
  delay(1500);
  drive(-1, -1); // Задний ход
  delay(2000);
  drive(0, 0);   // Торможение
  delay(1500);
}
