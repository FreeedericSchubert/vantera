//! Small expression language for "Set Column Values" (see MECHANICS.md, Worksheet).

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Var(String),
    Col(String),
    Neg(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

pub fn parse(src: &str) -> Result<Expr, String> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0 };
    let e = p.expr()?;
    if p.pos != p.toks.len() {
        return Err(format!("Unexpected '{}'", p.toks[p.pos]));
    }
    Ok(e)
}

fn lex(s: &str) -> Result<Vec<String>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || ch == '.' {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let save = i;
                i += 1;
                if i < c.len() && (c[i] == '+' || c[i] == '-') {
                    i += 1;
                }
                if i < c.len() && c[i].is_ascii_digit() {
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                } else {
                    i = save;
                }
            }
            out.push(c[st..i].iter().collect());
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(c[st..i].iter().collect());
        } else if "+-*/^(),".contains(ch) {
            out.push(ch.to_string());
            i += 1;
        } else {
            return Err(format!("Unknown character '{ch}'"));
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<String>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&str> {
        self.toks.get(self.pos).map(|s| s.as_str())
    }
    fn eat(&mut self, t: &str) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Result<Expr, String> {
        let mut l = self.term()?;
        loop {
            if self.eat("+") {
                l = Expr::Bin('+', Box::new(l), Box::new(self.term()?));
            } else if self.eat("-") {
                l = Expr::Bin('-', Box::new(l), Box::new(self.term()?));
            } else {
                return Ok(l);
            }
        }
    }
    fn term(&mut self) -> Result<Expr, String> {
        let mut l = self.unary()?;
        loop {
            if self.eat("*") {
                l = Expr::Bin('*', Box::new(l), Box::new(self.unary()?));
            } else if self.eat("/") {
                l = Expr::Bin('/', Box::new(l), Box::new(self.unary()?));
            } else {
                return Ok(l);
            }
        }
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat("-") {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.eat("+") {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Result<Expr, String> {
        let base = self.atom()?;
        if self.eat("^") {
            let exp = self.unary()?;
            return Ok(Expr::Bin('^', Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }
    fn atom(&mut self) -> Result<Expr, String> {
        let t = self.peek().ok_or("Formula ends too early")?.to_string();
        self.pos += 1;
        if t == "(" {
            let e = self.expr()?;
            if !self.eat(")") {
                return Err("Missing ')'".into());
            }
            return Ok(e);
        }
        if let Ok(v) = t.parse::<f64>() {
            return Ok(Expr::Num(v));
        }
        if t.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
            if self.eat("(") {
                if t.eq_ignore_ascii_case("col") {
                    let name = self.peek().ok_or("col() needs a column name")?.to_string();
                    self.pos += 1;
                    if !self.eat(")") {
                        return Err("Missing ')' after col(".into());
                    }
                    return Ok(Expr::Col(name));
                }
                let mut args = Vec::new();
                if !self.eat(")") {
                    loop {
                        args.push(self.expr()?);
                        if self.eat(")") {
                            break;
                        }
                        if !self.eat(",") {
                            return Err("Expected ',' or ')'".into());
                        }
                    }
                }
                return Ok(Expr::Call(t.to_lowercase(), args));
            }
            return Ok(Expr::Var(t));
        }
        Err(format!("Unexpected '{t}'"))
    }
}

/// Looks up variables (column short names, parameters, `x`, `i`).
pub trait Env {
    fn var(&self, name: &str) -> Option<f64>;
    fn col(&self, name: &str) -> Option<f64> {
        self.var(name)
    }
}

pub fn eval(e: &Expr, env: &dyn Env) -> Result<f64, String> {
    Ok(match e {
        Expr::Num(v) => *v,
        Expr::Var(n) => match env.var(n) {
            Some(v) => v,
            None if n.eq_ignore_ascii_case("pi") => std::f64::consts::PI,
            None => return Err(format!("Unknown name '{n}'")),
        },
        Expr::Col(n) => env.col(n).ok_or(format!("Unknown column '{n}'"))?,
        Expr::Neg(a) => -eval(a, env)?,
        Expr::Bin(op, a, b) => {
            let (a, b) = (eval(a, env)?, eval(b, env)?);
            match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' => a / b,
                _ => a.powf(b),
            }
        }
        Expr::Call(f, args) => {
            let v: Vec<f64> = args.iter().map(|a| eval(a, env)).collect::<Result<_, _>>()?;
            let a = *v.first().ok_or(format!("{f}() needs an argument"))?;
            match f.as_str() {
                "sin" => a.sin(),
                "cos" => a.cos(),
                "tan" => a.tan(),
                "asin" => a.asin(),
                "acos" => a.acos(),
                "atan" => a.atan(),
                "exp" => a.exp(),
                "ln" => a.ln(),
                "log" => a.log10(),
                "sqrt" => a.sqrt(),
                "abs" => a.abs(),
                "int" => a.trunc(),
                "round" => a.round(),
                "rnd" | "ran" => pseudo_random(a),
                "pow" => a.powf(*v.get(1).unwrap_or(&1.0)),
                _ => return Err(format!("Unknown function '{f}'")),
            }
        }
    })
}

fn pseudo_random(seed: f64) -> f64 {
    let mut x = (seed.to_bits() ^ 0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}
