// Два аналоговых датчика линии. Чёрный даёт 1023, белый — 0.
// Снять перемычки ENA и ENB на L298N для регулирования скорости.
const int ENA = 9;
const int ENB = 10;
const int IN1 = 8;
const int IN2 = 7;
const int IN3 = 6;
const int IN4 = 5;
int lastTurn = 1;

void setup() {
  pinMode(ENA, OUTPUT);
  pinMode(ENB, OUTPUT);
  pinMode(IN1, OUTPUT);
  pinMode(IN2, OUTPUT);
  pinMode(IN3, OUTPUT);
  pinMode(IN4, OUTPUT);
}

void loop() {
  int left = analogRead(A0);
  int right = analogRead(A1);
  int correction = (right - left) / 9;
  int speed = 140;

  if (correction > 2) lastTurn = 1;
  if (correction < -2) lastTurn = -1;
  if (left + right < 80) {
    // Ищем потерянную линию со стороны последнего отклонения.
    speed = 0;
    correction = 75 * lastTurn;
  }

  // Двигатели закреплены зеркально.
  int a = speed + correction;
  int b = speed - correction;
  digitalWrite(IN1, a < 0);
  digitalWrite(IN2, a > 0);
  digitalWrite(IN3, b > 0);
  digitalWrite(IN4, b < 0);
  if (a < 0) a = -a;
  if (b < 0) b = -b;
  analogWrite(ENA, a);
  analogWrite(ENB, b);
  delay(10);
}
