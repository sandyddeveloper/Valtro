//! Sums typed into Search ("12*7+3", "200*15%"), worked out (pure).

pub fn eval(text: &str) -> Option<f64> {
    if is_date(text) {
        return None;
    }
    let mut s = Sum { chars: text.chars().map(|c| if c == '−' { '-' } else { c }).collect(), at: 0, depth: 0, worked: false };
    let v = s.expr()?;
    s.skip_spaces();
    (s.at == s.chars.len() && s.worked && v.is_finite()).then_some(v)
}

fn is_date(text: &str) -> bool {
    let text = text.trim();
    ['-', '/', '.'].iter().any(|sep| {
        let parts: Vec<&str> = text.split(*sep).collect();
        let [a, b, c] = parts.as_slice() else { return false };
        if !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
            return false;
        }
        let year = |p: &str| matches!(p.len(), 2 | 4);
        let day_month = |x: &str, y: &str| {
            if x.len() > 2 || y.len() > 2 {
                return false;
            }
            let x = x.parse::<u8>().unwrap_or(0);
            let y = y.parse::<u8>().unwrap_or(0);
            (1..=12).contains(&x.min(y)) && x.max(y) <= 31
        };
        (year(a) && day_month(b, c)) || (year(c) && day_month(a, b))
    })
}

pub fn shown(v: f64) -> String {
    if v != 0.0 && v.abs() < 1e-10 {
        return format!("{v:e}");
    }
    let text = format!("{v:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

struct Sum {
    chars: Vec<char>,
    at: usize,
    depth: u8,
    worked: bool,
}

fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

impl Sum {
    fn nested(&mut self, read: fn(&mut Self) -> Option<f64>) -> Option<f64> {
        if self.depth >= 32 {
            return None;
        }
        self.depth += 1;
        let result = read(self);
        self.depth -= 1;
        result
    }

    fn skip_spaces(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn next(&mut self) -> Option<char> {
        self.skip_spaces();
        self.peek()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, any: &[char]) -> Option<char> {
        let c = self.next().filter(|c| any.contains(c))?;
        self.at += 1;
        Some(c)
    }

    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        while let Some(op) = self.eat(&['+', '-']) {
            let r = self.term()?;
            v = finite(if op == '+' { v + r } else { v - r })?;
            self.worked = true;
        }
        Some(v)
    }

    fn term(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(op) = self.eat(&['*', 'x', 'X', '×', '/', '÷']) {
            let r = self.unary()?;
            v = finite(if matches!(op, '/' | '÷') {
                if r == 0.0 {
                    return None;
                }
                v / r
            } else {
                v * r
            })?;
            self.worked = true;
        }
        Some(v)
    }

    fn unary(&mut self) -> Option<f64> {
        if self.eat(&['-']).is_some() {
            return Some(-self.nested(Self::unary)?);
        }
        if self.eat(&['+']).is_some() {
            return self.nested(Self::unary);
        }
        self.power()
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.percent()?;
        if self.eat(&['^']).is_none() {
            return Some(base);
        }
        self.worked = true;
        finite(base.powf(self.nested(Self::unary)?))
    }

    fn percent(&mut self) -> Option<f64> {
        let v = self.atom()?;
        if self.eat(&['%']).is_some() {
            self.worked = true;
            return Some(v / 100.0);
        }
        Some(v)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat(&['(']).is_some() {
            let v = self.nested(Self::expr)?;
            self.eat(&[')'])?;
            return Some(v);
        }
        self.skip_spaces();
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.at += 1;
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.at += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.at += 1;
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.at += 1;
            }
        }
        finite(self.chars[start..self.at].iter().collect::<String>().parse().ok()?)
    }
}
