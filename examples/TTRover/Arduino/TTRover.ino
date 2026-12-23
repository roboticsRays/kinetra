// Два мотора TT с зеркальной установкой. L298N, перемычки ENA и ENB.
// Положительная команда для каждого колеса означает ход вперёд.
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
  digitalWrite(IN3, right > 0);
  digitalWrite(IN4, right < 0);
}

void moveFor(int left, int right, int ms) {
  drive(left, right);
  delay(ms);
  drive(0, 0);
  delay(400);
}

void loop() {
  moveFor(1, 1, 1800);    // Вперёд
  moveFor(-1, -1, 650);   // Назад до перекрёстка
  moveFor(1, -1, 605);    // Направо
  moveFor(1, 1, 1200);
  moveFor(-1, -1, 1200);
  moveFor(-1, 1, 605);    // Налево
  moveFor(-1, -1, 1200);  // Возврат на старт
  delay(900);
}
