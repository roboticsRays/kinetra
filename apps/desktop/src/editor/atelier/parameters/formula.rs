//! Translation between local CAD names and the numeric B column. Only a
//! closed arithmetic subset crosses this boundary. Excel caches are never input.
use super::*;

pub(super) const FIRST: usize = 4;
pub(super) struct Grid<'a>(pub Vec<(usize, &'a Variable)>);

impl Grid<'_> {
    pub fn to_excel(&self, v: &Variable) -> Option<String> {
        self.translate(
            v,
            expr::without_formula_marker(&decimal(&v.expression)),
            false,
        )
        .ok()
    }
    pub fn to_cad(&self, v: &Variable, text: &str) -> Result<String> {
        self.translate(v, text, true)
    }
    fn translate(&self, v: &Variable, text: &str, from_excel: bool) -> Result<String> {
        if text.len() > 4096 {
            return Err("Слишком длинная формула".into());
        }
        let mut p = Parser {
            grid: self,
            rest: text.trim(),
            from_excel,
            target: &v.unit,
            refs: 0,
        };
        let s = p.expression(0, 0)?;
        if !p.rest.is_empty() || s.len() > 4096 {
            return Err("Проверьте формулу и ссылки на ячейки B".into());
        }
        Ok(s)
    }
}

struct Parser<'a> {
    grid: &'a Grid<'a>,
    target: &'a str,
    rest: &'a str,
    from_excel: bool,
    refs: usize,
}

impl<'a> Parser<'a> {
    fn take(&mut self, n: usize) -> &'a str {
        let (token, rest) = self.rest.split_at(n);
        self.rest = rest.trim_start();
        token
    }
    fn eat(&mut self, c: char) -> bool {
        if !self.rest.starts_with(c) {
            return false;
        }
        self.take(c.len_utf8());
        true
    }
    fn word(&mut self) -> &'a str {
        let len = self
            .rest
            .find(|c: char| {
                !(c.is_alphanumeric() || matches!(c, '_' | '°') || self.from_excel && c == '$')
            })
            .unwrap_or(self.rest.len());
        self.take(len)
    }
    // Excel applies a unary sign before exponentiation and associates powers
    // left-to-right. CAD uses the mathematical conventions. Group explicitly.
    fn expression(&mut self, min: u8, depth: u8) -> Result<String> {
        if depth > 48 {
            return Err("Слишком глубокая формула".into());
        }
        let mut left = if let Some(sign @ ('+' | '-')) = self.rest.chars().next() {
            self.take(1);
            let arg = self.expression(if self.from_excel { 4 } else { 3 }, depth + 1)?;
            format!("({sign}{arg})")
        } else if self.eat('(') {
            let inner = self.expression(0, depth + 1)?;
            if !self.eat(')') {
                return Err("Пропущена скобка".into());
            }
            format!("({inner})")
        } else {
            self.atom(depth)?
        };
        while let Some(op) = self.rest.chars().next() {
            let prec = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                '^' => 3,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.take(1);
            let right =
                self.expression(prec + u8::from(op != '^' || self.from_excel), depth + 1)?;
            left = if op == '^' {
                format!("({left}^{right})")
            } else {
                format!("{left}{op}{right}")
            };
        }
        Ok(left)
    }
    fn atom(&mut self, depth: u8) -> Result<String> {
        if self
            .rest
            .starts_with(|c: char| c.is_ascii_digit() || c == '.')
        {
            let bytes = self.rest.as_bytes();
            let mut n = 0;
            while bytes
                .get(n)
                .is_some_and(|c| c.is_ascii_digit() || *c == b'.')
            {
                n += 1;
            }
            if matches!(bytes.get(n), Some(b'e' | b'E')) {
                n += 1;
                if matches!(bytes.get(n), Some(b'+' | b'-')) {
                    n += 1;
                }
                while bytes.get(n).is_some_and(u8::is_ascii_digit) {
                    n += 1;
                }
            }
            let s = self.take(n);
            if !s.parse::<f64>()?.is_finite() {
                return Err("Недопустимое число".into());
            }
            if !self.from_excel
                && self
                    .rest
                    .starts_with(|c: char| c.is_alphabetic() || c == '°')
            {
                let unit = self.word();
                if expr::unit_info(unit) != expr::unit_info(self.target)
                    || self.rest.starts_with('^')
                {
                    return Err("Единицы в формуле CAD".into());
                }
            }
            return Ok(s.into());
        }
        let token = self.word();
        if token.is_empty() {
            return Err("Ожидается число или ссылка на B".into());
        }
        if self.eat('(') {
            return self.call(&token.to_ascii_lowercase(), depth);
        }
        if !self.from_excel && matches!(token, "pi" | "PI") {
            return Ok("PI()".into());
        }
        self.reference(token)
    }
    fn cell(s: &str) -> Result<usize> {
        let row = s
            .trim_start_matches('$')
            .strip_prefix(['B', 'b'])
            .ok_or("Ссылайтесь на значения столбца B")?;
        Ok(row
            .trim_start_matches('$')
            .parse::<usize>()
            .map_err(|_| format!("Неверная ссылка {s}"))?)
    }
    fn reference(&mut self, token: &str) -> Result<String> {
        self.refs += 1;
        if self.refs > 512 {
            return Err("Слишком много ссылок".into());
        }
        let rows = &self.grid.0;
        let found = if self.from_excel {
            let i = Self::cell(token)?;
            rows.iter().find(|(row, _)| *row == i)
        } else {
            rows.iter().find(|(_, p)| p.name == token)
        };
        let (i, p) = found.ok_or_else(|| format!("Нет параметра {token}"))?;
        // Cells use the unit printed on the same row. Mixed scales cannot
        // simply be relabelled, e.g. 1 cm + 1 mm is not 2 mm.
        let compatible =
            |unit: &str| expr::unit_info(unit).is_some_and(|(k, f)| k == Kind::Unitless || f == 1.);
        if expr::unit_info(&p.unit) != expr::unit_info(self.target)
            && Kind::from_unit(&p.unit) != Kind::Unitless
            && !(compatible(&p.unit) && compatible(self.target))
        {
            return Err("Для формулы Excel приведите значения к одинаковым единицам".into());
        }
        Ok(if self.from_excel {
            p.name.clone()
        } else {
            format!("B{i}")
        })
    }
    fn call(&mut self, f: &str, depth: u8) -> Result<String> {
        if self.from_excel && f == "pi" && self.eat(')') {
            return Ok("pi".into());
        }
        // Bare trig arguments in CAD are degrees. Excel expects radians.
        // Use the canonical wrapper for the reversible subset.
        if matches!(f, "sin" | "cos" | "tan") {
            if self.from_excel && (!self.word().eq_ignore_ascii_case("radians") || !self.eat('(')) {
                return Err("Для углов в градусах используйте RADIANS в Excel".into());
            }
            let unit = self.target;
            self.target = "deg";
            let angle = self.expression(0, depth + 1)?;
            self.target = unit;
            if !self.eat(')') || self.from_excel && !self.eat(')') {
                return Err("Проверьте аргумент тригонометрической функции".into());
            }
            return Ok(if self.from_excel {
                format!("{f}({angle})")
            } else {
                format!("{}(RADIANS({angle}))", f.to_ascii_uppercase())
            });
        }
        let mut args = Vec::new();
        loop {
            let before = self.rest;
            let arg = self.expression(0, depth + 1)?;
            if self.from_excel && self.rest.starts_with(':') {
                let first = Self::cell(before[..before.len() - self.rest.len()].trim())?;
                self.take(1);
                let last = Self::cell(self.word())?;
                if last < first || last - first >= 256 {
                    return Err("Неверный диапазон".into());
                }
                args.push(arg);
                for i in first..last {
                    args.push(self.reference(&format!("B{}", i + 1))?);
                }
            } else {
                args.push(arg);
            }
            if self.eat(')') {
                break;
            }
            if !self.eat(',') && !self.eat(';') {
                return Err("Проверьте аргументы функции".into());
            }
        }
        let n = args.len();
        if self.from_excel && matches!(f, "sum" | "average") {
            let sum = format!("({})", args.join("+"));
            return Ok(if f == "sum" {
                sum
            } else {
                format!("({sum}/{n})")
            });
        }
        let name = match f {
            "min" | "max" => f,
            "sqrt" | "abs" | "exp" | "ln" | "log10" | "sign" if n == 1 => f,
            "pow" if !self.from_excel && n == 2 => "power",
            "power" if self.from_excel && n == 2 => "pow",
            "round" if !self.from_excel && n == 1 => {
                args.push("0".into());
                "round"
            }
            "round" if self.from_excel && n == 2 && args[1] == "0" => {
                args.pop();
                "round"
            }
            _ => {
                return Err(
                    format!("Функция {f} с таким набором аргументов не поддерживается").into(),
                );
            }
        };
        let name = if self.from_excel {
            name.into()
        } else {
            name.to_ascii_uppercase()
        };
        Ok(format!("{name}({})", args.join(",")))
    }
}
