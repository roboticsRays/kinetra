// HC-SR04 и два мотора TT. На L298N установлены перемычки ENA и ENB.
const int TRIG = 11;
const int ECHO = 12;
const int STOP_MM = 110;
const int TURN_MS = 605;  // 90° с колёсами 64 мм при 60 об/мин

void setup() {
  Serial.begin(9600);
  pinMode(TRIG, OUTPUT);
  pinMode(ECHO, INPUT);
  pinMode(8, OUTPUT);
  pinMode(7, OUTPUT);
  pinMode(6, OUTPUT);
  pinMode(5, OUTPUT);
}

void drive(int left, int right) {
  digitalWrite(8, left < 0);
  digitalWrite(7, left > 0);
  digitalWrite(6, right > 0);
  digitalWrite(5, right < 0);
}

int distanceMM() {
  digitalWrite(TRIG, LOW);
  delayMicroseconds(2);
  digitalWrite(TRIG, HIGH);
  delayMicroseconds(10);
  digitalWrite(TRIG, LOW);
  unsigned long echo = pulseIn(ECHO, HIGH, 25000);
  int mm = echo * 10 / 58;
  Serial.println(mm);
  return mm;
}

void brake() {
  drive(0, 0);
  delay(300);
}

void turn(int side) {
  drive(side, -side);
  delay(TURN_MS);
  brake();
}

void loop() {
  int front = distanceMM();
  if (front == 0) {
    brake();  // Нет эха
  } else if (front > STOP_MM) {
    drive(1, 1);
    delay(65);
  } else {
    brake();
    turn(1);
    int side = distanceMM();
    if (side > 0 && side < STOP_MM + 40) {
      // Тесный угол. Проверим обратное направление.
      turn(1);
    } else if (side > 320) {
      // Смещаемся на соседнюю полосу, продолжая проверять путь.
      for (int i = 0; i < 18 && side > STOP_MM; i++) {
        drive(1, 1);
        delay(65);
        side = distanceMM();
      }
      brake();
      turn(-1);
    }
    delay(65);
  }
}
