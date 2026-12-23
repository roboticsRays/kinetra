//! Small, bounded integer sketch compiler. No external tools, file access or host calls.
use crate::pixels::Command;
use std::collections::HashMap;
type Res<T> = Result<T, String>;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Var {
    Global(usize),
    Local(usize),
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum PrintValue {
    Text(usize),
    Number,
    Byte,
}
#[derive(Clone, Copy)]
struct Type {
    constant: bool,
    character: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    Number(i32),
    Read(Var),
    Store(Var),
    Drop,
    Unary(&'static str),
    Binary(&'static str),
    Jump(usize),
    Unless(usize),
    Call(usize, usize, usize),
    Return,
    Builtin(&'static str),
    Print(PrintValue, bool),
    Pixel(usize, Command),
    Servo(usize, crate::servo::Command),
    EndSetup,
    EndLoop,
}
pub struct Sketch {
    pub(crate) code: Vec<(Op, usize)>,
    pub(crate) strings: Vec<String>,
    pub(crate) globals: usize,
}
const FUNCTIONS: &[(&str, usize)] = &[
    ("pinMode", 2),
    ("digitalWrite", 2),
    ("digitalRead", 1),
    ("analogRead", 1),
    ("analogWrite", 2),
    ("millis", 0),
    ("micros", 0),
    ("delay", 1),
    ("delayMicroseconds", 1),
    ("pulseIn", 3),
    ("Serial.begin", 1),
    ("Serial.available", 0),
    ("Serial.read", 0),
    ("Serial.peek", 0),
    ("map", 5),
    ("constrain", 3),
    ("abs", 1),
    ("min", 2),
    ("max", 2),
];
const OPS: &[(&str, u8)] = &[
    ("||", 1),
    ("&&", 2),
    ("|", 3),
    ("^", 4),
    ("&", 5),
    ("==", 6),
    ("!=", 6),
    ("<", 7),
    (">", 7),
    ("<=", 7),
    (">=", 7),
    ("<<", 8),
    (">>", 8),
    ("+", 9),
    ("-", 9),
    ("*", 10),
    ("/", 10),
    ("%", 10),
];

fn lex(source: &str) -> Res<Vec<(String, usize)>> {
    if source.len() > 512 * 1024 {
        return Err("Скетч больше 512 КБ".into());
    }
    let mut tokens = Vec::new();
    let mut block = false;
    for (n, line) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        let mut s = line.trim();
        let define = !block && s.starts_with("#define ");
        let expanded;
        if define {
            let tail = s[8..].trim();
            let Some((name, v)) = tail.split_once(char::is_whitespace) else {
                return Err(format!("Строка {}. Ожидается имя и значение", n + 1));
            };
            expanded = format!("const int {name} = {};", v.split("//").next().unwrap());
            s = &expanded;
        } else if !block
            && matches!(
                s.split("//").next().unwrap().trim(),
                "#include <Arduino.h>"
                    | "#pragma once"
                    | "#include <Servo.h>"
                    | "#include \"Servo.h\""
                    | "#include <Adafruit_NeoPixel.h>"
                    | "#include \"Adafruit_NeoPixel.h\""
            )
        {
            continue;
        }
        while !s.is_empty() {
            if block {
                if let Some((_, tail)) = s.split_once("*/") {
                    s = tail.trim_start();
                    block = false;
                    continue;
                }
                break;
            }
            if s.starts_with("//") {
                break;
            }
            if let Some(tail) = s.strip_prefix("/*") {
                block = true;
                s = tail;
                continue;
            }
            let c = s.as_bytes()[0];
            let end = if c == b'"' || c == b'\'' {
                let mut escaped = false;
                let mut end = 0;
                for (i, ch) in s.char_indices().skip(1) {
                    if ch == char::from(c) && !escaped {
                        end = i + 1;
                        break;
                    }
                    escaped = ch == '\\' && !escaped;
                }
                if end == 0 || end > 1024 {
                    return Err(format!(
                        "Строка {}. Проверьте кавычки и длину текста",
                        n + 1
                    ));
                }
                end
            } else if c.is_ascii_alphanumeric() || c == b'_' {
                s.bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count()
            } else if [
                "++", "--", "+=", "-=", "*=", "/=", "%=", "==", "!=", "<=", ">=", "&&", "||", "<<",
                ">>",
            ]
            .iter()
            .any(|op| s.starts_with(op))
            {
                2
            } else {
                s.chars().next().unwrap().len_utf8()
            };
            if tokens.len() >= 64_000 || end > 1024 {
                return Err(format!("Строка {}. Превышен размер программы", n + 1));
            }
            tokens.push((s[..end].to_owned(), n + 1));
            s = s[end..].trim_start();
        }
    }
    if block {
        return Err("Незакрытый комментарий /*".into());
    }
    tokens.push((String::new(), source.lines().count().max(1)));
    Ok(tokens)
}

fn character(token: &str) -> Option<u8> {
    match token.strip_prefix('\'')?.strip_suffix('\'')?.as_bytes() {
        [ch] if ch.is_ascii() && *ch != b'\\' => Some(*ch),
        [b'\\', escape] => match escape {
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b't' => Some(b'\t'),
            b'0' => Some(0),
            b'\\' | b'\'' | b'"' => Some(*escape),
            _ => None,
        },
        _ => None,
    }
}

struct Parser {
    t: Vec<(String, usize)>,
    i: usize,
    out: Sketch,
    depth: usize,
    vars: Vec<(String, Var, Type)>,
    scopes: Vec<usize>,
    locals: usize,
    functions: HashMap<String, (usize, usize, usize)>,
    calls: Vec<(usize, String, usize)>,
    strips: Vec<String>,
    servos: Vec<String>,
}

pub fn compile(source: &str) -> Res<Sketch> {
    let mut p = Parser {
        t: lex(source)?,
        i: 0,
        depth: 0,
        out: Sketch {
            code: vec![],
            strings: vec![],
            globals: 0,
        },
        vars: vec![],
        scopes: vec![0],
        locals: 0,
        functions: HashMap::new(),
        calls: vec![],
        strips: vec![],
        servos: vec![],
    };
    while !p.peek().is_empty() {
        if p.eat("Servo") {
            let name = p.name()?;
            if p.servos.len() >= 12 || p.servos.contains(&name) || p.strips.contains(&name) {
                return p.err("Повтор имени или больше 12 объектов Servo");
            }
            p.expect(";")?;
            p.servos.push(name);
            continue;
        }
        if p.eat("Adafruit_NeoPixel") {
            let name = p.name()?;
            if p.strips.len() >= 16 || p.strips.contains(&name) || p.servos.contains(&name) {
                return p.err("Повтор имени ленты или больше 16 объектов NeoPixel");
            }
            if p.eat("=") {
                p.expect("Adafruit_NeoPixel")?;
            }
            p.expect("(")?;
            p.expr(0)?;
            p.expect(",")?;
            p.expr(0)?;
            if p.eat(",") {
                p.expr(0)?;
                p.emit(Op::Drop);
            }
            p.expect(")")?;
            p.expect(";")?;
            p.emit(Op::Pixel(p.strips.len(), Command::Init));
            p.emit(Op::Drop);
            p.strips.push(name);
            continue;
        }
        let constant = p.ty()?;
        let name = p.name()?;
        if p.eat("(") {
            let skip = p.emit(Op::Jump(0));
            let addr = p.here();
            p.locals = 0;
            p.enter();
            if p.eat("void") {
                p.expect(")")?
            } else if !p.eat(")") {
                loop {
                    let c = p.ty()?;
                    let param = p.name()?;
                    p.declare(param, c)?;
                    if p.eat(")") {
                        break;
                    }
                    p.expect(",")?;
                }
            }
            let argc = p.locals;
            p.expect("{")?;
            p.body()?;
            p.emit(Op::Number(0));
            p.emit(Op::Return);
            if p.functions
                .insert(name.clone(), (addr, argc, p.locals))
                .is_some()
            {
                return p.err(&format!("Повтор функции {name}"));
            }
            p.leave();
            p.patch(skip);
        } else {
            p.declaration(name, constant)?;
            p.expect(";")?;
        }
    }
    for (name, end) in [("setup", Op::EndSetup), ("loop", Op::EndLoop)] {
        p.call(name.to_owned(), 0);
        p.emit(Op::Drop);
        p.emit(end);
    }
    for (at, name, count) in p.calls {
        let line = p.out.code[at].1;
        let Some(&(address, params, locals)) = p.functions.get(&name) else {
            return Err(format!(
                "Строка {line}. Нет функции {name}() в симуляторе или скетче"
            ));
        };
        if count != params {
            return Err(format!("Строка {line}. {name}() ожидает {params} арг."));
        }
        p.out.code[at].0 = Op::Call(address, locals, params);
    }
    Ok(p.out)
}
impl Parser {
    fn peek(&self) -> &str {
        &self.t[self.i].0
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek() != s {
            return false;
        }
        self.i += 1;
        true
    }
    fn err<T>(&self, msg: &str) -> Res<T> {
        Err(format!(
            "Строка {}. {msg} · {}",
            self.t[self.i].1,
            self.peek()
        ))
    }
    fn expect(&mut self, s: &str) -> Res<()> {
        if self.eat(s) {
            Ok(())
        } else {
            self.err(&format!("Ожидается «{s}»"))
        }
    }
    fn name(&mut self) -> Res<String> {
        if !self
            .peek()
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        {
            return self.err("Ожидается имя");
        }
        self.i += 1;
        Ok(self.t[self.i - 1].0.clone())
    }
    fn is_type(&self) -> bool {
        matches!(
            self.peek(),
            "void"
                | "const"
                | "int"
                | "long"
                | "byte"
                | "char"
                | "short"
                | "unsigned"
                | "bool"
                | "uint8_t"
                | "uint16_t"
                | "uint32_t"
                | "int16_t"
                | "int32_t"
        )
    }
    fn ty(&mut self) -> Res<Type> {
        let c = self.eat("const");
        let u = self.eat("unsigned");
        let character = !u && self.peek() == "char";
        if self.is_type() {
            self.i += 1;
        } else if !u {
            return self.err("Ожидается целочисленный тип или void");
        }
        Ok(Type {
            constant: c,
            character,
        })
    }
    fn enter(&mut self) {
        self.scopes.push(self.vars.len())
    }
    fn leave(&mut self) {
        self.vars.truncate(self.scopes.pop().unwrap())
    }
    fn declare(&mut self, name: String, c: Type) -> Res<Var> {
        if self.vars[*self.scopes.last().unwrap()..]
            .iter()
            .any(|v| v.0 == name)
        {
            return self.err(&format!("Повтор имени {name}"));
        }
        if self.vars.len() >= 512 || self.locals >= 512 {
            return self.err("Слишком много переменных");
        }
        let v = if self.scopes.len() == 1 {
            self.out.globals += 1;
            Var::Global(self.out.globals - 1)
        } else {
            self.locals += 1;
            Var::Local(self.locals - 1)
        };
        self.vars.push((name, v, c));
        Ok(v)
    }
    fn lookup(&self, name: &str, write: bool) -> Res<Var> {
        if let Some((_, v, c)) = self.vars.iter().rev().find(|v| v.0 == name) {
            if write && c.constant {
                return self.err(&format!("{name} объявлена const"));
            }
            return Ok(*v);
        }
        self.err(&format!("Неизвестное имя {name}"))
    }
    fn here(&self) -> usize {
        self.out.code.len()
    }
    fn emit(&mut self, op: Op) -> usize {
        let n = self.here();
        self.out.code.push((op, self.t[self.i.saturating_sub(1)].1));
        n
    }
    fn patch(&mut self, at: usize) {
        let addr = self.here();
        match &mut self.out.code[at].0 {
            Op::Jump(i) | Op::Unless(i) => *i = addr,
            _ => unreachable!(),
        }
    }
    fn call(&mut self, name: String, n: usize) {
        let at = self.emit(Op::Call(0, 0, 0));
        self.calls.push((at, name, n))
    }
    fn nested(&mut self, f: impl FnOnce(&mut Self) -> Res<()>) -> Res<()> {
        if self.depth >= 48 {
            return self.err("Слишком глубокая вложенность");
        }
        self.depth += 1;
        f(self)?;
        self.depth -= 1;
        Ok(())
    }
    fn body(&mut self) -> Res<()> {
        while !self.eat("}") {
            self.statement()?
        }
        Ok(())
    }
    fn statement(&mut self) -> Res<()> {
        self.nested(|p| {
            if p.eat("{") {
                p.enter();
                p.body()?;
                p.leave()
            } else if p.eat("if") {
                p.expect("(")?;
                p.expr(0)?;
                p.expect(")")?;
                let no = p.emit(Op::Unless(0));
                p.statement()?;
                if p.eat("else") {
                    let end = p.emit(Op::Jump(0));
                    p.patch(no);
                    p.statement()?;
                    p.patch(end)
                } else {
                    p.patch(no)
                }
            } else if matches!(p.peek(), "for" | "while") {
                let counted = p.eat("for");
                if !counted {
                    p.expect("while")?
                }
                p.enter();
                p.expect("(")?;
                if counted {
                    p.simple(";")?;
                    p.expect(";")?
                }
                let head = p.here();
                if counted && p.peek() == ";" {
                    p.emit(Op::Number(1));
                } else {
                    p.expr(0)?
                }
                let end = p.emit(Op::Unless(0));
                let next = if counted {
                    p.expect(";")?;
                    let body = p.emit(Op::Jump(0));
                    let inc = p.here();
                    p.simple(")")?;
                    p.emit(Op::Jump(head));
                    p.patch(body);
                    inc
                } else {
                    head
                };
                p.expect(")")?;
                p.statement()?;
                p.emit(Op::Jump(next));
                p.patch(end);
                p.leave();
            } else if p.eat("return") {
                if p.peek() == ";" {
                    p.emit(Op::Number(0));
                } else {
                    p.expr(0)?
                }
                p.expect(";")?;
                p.emit(Op::Return);
            } else {
                p.simple(";")?;
                p.expect(";")?
            }
            Ok(())
        })
    }
    fn declaration(&mut self, mut name: String, c: Type) -> Res<()> {
        loop {
            if self.eat("=") {
                self.expr(0)?
            } else if c.constant {
                return self.err("Задайте значение константы");
            } else {
                self.emit(Op::Number(0));
            }
            let v = self.declare(name, c)?;
            self.emit(Op::Store(v));
            if !self.eat(",") {
                return Ok(());
            }
            name = self.name()?;
        }
    }
    fn simple(&mut self, end: &str) -> Res<()> {
        if self.peek() == end {
            return Ok(());
        }
        if self.is_type() {
            let c = self.ty()?;
            let name = self.name()?;
            return self.declaration(name, c);
        }
        let prefix = matches!(self.peek(), "++" | "--");
        if prefix
            || self.t.get(self.i + 1).is_some_and(|t| {
                matches!(
                    t.0.as_str(),
                    "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "++" | "--"
                )
            })
        {
            let op = self.t[self.i + usize::from(!prefix)].0.clone();
            self.i += usize::from(prefix);
            let name = self.name()?;
            self.i += usize::from(!prefix);
            let v = self.lookup(&name, true)?;
            if op != "=" {
                self.emit(Op::Read(v));
            }
            if op == "++" || op == "--" {
                self.emit(Op::Number(1));
            } else {
                self.expr(0)?
            }
            if op != "=" {
                self.emit(Op::Binary(match op.as_bytes()[0] {
                    b'+' => "+",
                    b'-' => "-",
                    b'*' => "*",
                    b'/' => "/",
                    _ => "%",
                }));
            }
            self.emit(Op::Store(v));
        } else {
            self.expr(0)?;
            self.emit(Op::Drop);
        }
        Ok(())
    }
    fn expr(&mut self, min: u8) -> Res<()> {
        self.nested(|p| {
            p.atom()?;
            while let Some(&(op, prec)) = OPS.iter().find(|&&(op, k)| k >= min && p.peek() == op) {
                p.i += 1;
                if op == "&&" || op == "||" {
                    if op == "||" {
                        p.emit(Op::Unary("!"));
                    }
                    let short = p.emit(Op::Unless(0));
                    p.expr(prec + 1)?;
                    p.emit(Op::Unary("!"));
                    p.emit(Op::Unary("!"));
                    let end = p.emit(Op::Jump(0));
                    p.patch(short);
                    p.emit(Op::Number(i32::from(op == "||")));
                    p.patch(end);
                } else {
                    p.expr(prec + 1)?;
                    p.emit(Op::Binary(op));
                }
            }
            if min == 0 && p.eat("?") {
                let no = p.emit(Op::Unless(0));
                p.expr(0)?;
                p.expect(":")?;
                let end = p.emit(Op::Jump(0));
                p.patch(no);
                p.expr(0)?;
                p.patch(end);
            }
            Ok(())
        })
    }
    fn atom(&mut self) -> Res<()> {
        if self.eat("(") {
            self.expr(0)?;
            return self.expect(")");
        }
        for op in ["!", "+", "-", "~"] {
            if self.eat(op) {
                self.expr(11)?;
                self.emit(Op::Unary(op));
                return Ok(());
            }
        }
        if self.peek().starts_with('\'') {
            let Some(ch) = character(self.peek()) else {
                return self.err("В одинарных кавычках ожидается один символ ASCII");
            };
            self.i += 1;
            self.emit(Op::Number(i32::from(ch)));
            return Ok(());
        }
        if self.peek().starts_with(|c: char| c.is_ascii_digit()) {
            let s = self.peek().trim_end_matches(['u', 'U', 'l', 'L']);
            let n = if let Some(hex) = s.strip_prefix("0x") {
                u32::from_str_radix(hex, 16)
            } else {
                s.parse()
            };
            let Ok(n) = n else {
                return self.err("Нужна целая константа");
            };
            self.i += 1;
            self.emit(Op::Number(n as i32));
            return Ok(());
        }
        let mut name = self.name()?;
        if self.eat(".") {
            name.push('.');
            name.push_str(&self.name()?)
        }
        if self.eat("(") {
            if matches!(
                name.as_str(),
                "Serial.print" | "Serial.println" | "Serial.write"
            ) {
                if name == "Serial.write" && self.peek() == ")" {
                    return self.err("Serial.write() ожидает байт или строку");
                }
                let value = if self.peek().starts_with('"') || self.peek() == ")" {
                    let s = if self.peek() == ")" {
                        String::new()
                    } else {
                        let Ok(s) = serde_json::from_str::<String>(self.peek()) else {
                            return self.err("Проверьте строку Serial");
                        };
                        self.i += 1;
                        s
                    };
                    self.out.strings.push(s);
                    PrintValue::Text(self.out.strings.len() - 1)
                } else {
                    let is_char = self.t.get(self.i + 1).is_some_and(|t| t.0 == ")")
                        && (self.peek().starts_with('\'')
                            || self
                                .vars
                                .iter()
                                .rev()
                                .find(|v| v.0 == self.peek())
                                .is_some_and(|v| v.2.character));
                    self.expr(0)?;
                    if name == "Serial.write" || is_char {
                        PrintValue::Byte
                    } else {
                        PrintValue::Number
                    }
                };
                self.expect(")")?;
                self.emit(Op::Print(value, name == "Serial.println"));
                return Ok(());
            }
            let mut n = 0;
            if !self.eat(")") {
                loop {
                    self.expr(0)?;
                    n += 1;
                    if self.eat(")") {
                        break;
                    }
                    self.expect(",")?;
                }
            }
            if let Some((object, method)) = name.split_once('.')
                && let Some(id) = self.servos.iter().position(|s| s == object)
            {
                let Some(command) = crate::servo::Command::method(method, n) else {
                    return self.err(&format!("Не поддерживается Servo.{method} с {n} арг."));
                };
                self.emit(Op::Servo(id, command));
            } else if let Some((object, method)) = name.split_once('.')
                && let Some(id) = self.strips.iter().position(|s| s == object)
            {
                let Some(command) = Command::method(method, n) else {
                    return self.err(&format!("Не поддерживается NeoPixel.{method} с {n} арг."));
                };
                if matches!(command, Command::Set) && n == 4 {
                    self.emit(Op::Pixel(id, Command::Color));
                }
                self.emit(Op::Pixel(id, command));
            } else if let Some(&(f, argc)) = FUNCTIONS.iter().find(|&&(f, _)| name == f) {
                if f == "pulseIn" && n == 2 {
                    self.emit(Op::Number(1_000_000));
                    n += 1;
                }
                if n != argc {
                    return self.err(&format!("{name}() ожидает {argc} арг."));
                }
                self.emit(Op::Builtin(f));
            } else {
                self.call(name, n)
            }
        } else {
            let value = match name.as_str() {
                "HIGH" | "true" | "OUTPUT" => 1,
                "LOW" | "false" | "INPUT" => 0,
                "INPUT_PULLUP" => 2,
                "LED_BUILTIN" => 13,
                "NEO_GRB" | "NEO_RGB" | "NEO_KHZ800" => 0,
                "SDA" => 18,
                "SCL" => 19,
                "SS" => 10,
                "MOSI" => 11,
                "MISO" => 12,
                "SCK" => 13,
                "A0" | "A1" | "A2" | "A3" | "A4" | "A5" | "A6" | "A7" => {
                    14 + i32::from(name.as_bytes()[1] - b'0')
                }
                _ => {
                    let v = self.lookup(&name, false)?;
                    self.emit(Op::Read(v));
                    return Ok(());
                }
            };
            self.emit(Op::Number(value));
        }
        Ok(())
    }
}
