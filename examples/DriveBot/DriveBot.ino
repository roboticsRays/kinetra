// L298N с установленными перемычками ENA и ENB.
// Левая сторона на D8/D7, правая на D5/D4. D13 показывает прямой ход.
void setup() {
  pinMode(8, OUTPUT);
  pinMode(7, OUTPUT);
  pinMode(5, OUTPUT);
  pinMode(4, OUTPUT);
  pinMode(13, OUTPUT);
}

void loop() {
  digitalWrite(13, HIGH);
  digitalWrite(8, HIGH);
  digitalWrite(7, LOW);
  digitalWrite(5, HIGH);
  digitalWrite(4, LOW);
  delay(450);
  digitalWrite(13, LOW);
  digitalWrite(5, LOW);
  digitalWrite(4, HIGH);
  delay(145);
  digitalWrite(8, LOW);
  digitalWrite(4, LOW);
  delay(400);
}
