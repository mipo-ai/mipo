use crate::math::K_PI;
use serde_json::{Map, Value};
use std::collections::HashSet;

struct ExprParser<'a> {
    chars: Vec<char>,
    pos: usize,
    params: &'a Map<String, Value>,
    depth: usize,
    visiting: HashSet<String>,
    error: bool,
}

impl<'a> ExprParser<'a> {
    fn new(text: &str, params: &'a Map<String, Value>, depth: usize, visiting: HashSet<String>) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
            params,
            depth,
            visiting,
            error: false,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn consume(&mut self, ch: char) -> bool {
        self.skip_ws();
        if self.pos < self.chars.len() && self.chars[self.pos] == ch {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse(&mut self) -> Option<f64> {
        self.skip_ws();
        if self.pos >= self.chars.len() {
            return None;
        }
        let val = self.parse_expr();
        self.skip_ws();
        if !self.error && self.pos == self.chars.len() && val.is_finite() {
            Some(val)
        } else {
            None
        }
    }

    fn parse_expr(&mut self) -> f64 {
        let mut lhs = self.parse_term();
        while !self.error {
            self.skip_ws();
            if self.pos < self.chars.len() && self.chars[self.pos] == '+' {
                self.pos += 1;
                lhs += self.parse_term();
            } else if self.pos < self.chars.len() && self.chars[self.pos] == '-' {
                self.pos += 1;
                lhs -= self.parse_term();
            } else {
                break;
            }
        }
        lhs
    }

    fn parse_term(&mut self) -> f64 {
        let mut lhs = self.parse_unary();
        while !self.error {
            self.skip_ws();
            if self.pos < self.chars.len() && self.chars[self.pos] == '*' {
                self.pos += 1;
                lhs *= self.parse_unary();
            } else if self.pos < self.chars.len() && self.chars[self.pos] == '/' {
                self.pos += 1;
                let rhs = self.parse_unary();
                if rhs.abs() < 1e-12 {
                    self.error = true;
                    return 0.0;
                }
                lhs /= rhs;
            } else {
                break;
            }
        }
        lhs
    }

    fn parse_unary(&mut self) -> f64 {
        self.skip_ws();
        if self.pos < self.chars.len() && self.chars[self.pos] == '+' {
            self.pos += 1;
            return self.parse_unary();
        }
        if self.pos < self.chars.len() && self.chars[self.pos] == '-' {
            self.pos += 1;
            return -self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> f64 {
        self.skip_ws();
        if self.pos >= self.chars.len() {
            self.error = true;
            return 0.0;
        }
        if self.chars[self.pos] == '(' {
            self.pos += 1;
            let val = self.parse_expr();
            if !self.consume(')') {
                self.error = true;
                return 0.0;
            }
            return val;
        }
        let ch = self.chars[self.pos];
        if ch.is_ascii_digit() || ch == '.' {
            let start = self.pos;
            let mut seen_dot = false;
            while self.pos < self.chars.len() {
                let c = self.chars[self.pos];
                if c.is_ascii_digit() {
                    self.pos += 1;
                } else if c == '.' && !seen_dot {
                    seen_dot = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos < self.chars.len() && matches!(self.chars[self.pos], 'e' | 'E') {
                let exp_save = self.pos;
                self.pos += 1;
                if self.pos < self.chars.len() && matches!(self.chars[self.pos], '+' | '-') {
                    self.pos += 1;
                }
                if self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                    while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                        self.pos += 1;
                    }
                } else {
                    self.pos = exp_save;
                }
            }
            let s: String = self.chars[start..self.pos].iter().collect();
            return match s.parse::<f64>() {
                Ok(v) if v.is_finite() => v,
                _ => {
                    self.error = true;
                    0.0
                }
            };
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = self.pos;
            while self.pos < self.chars.len()
                && (self.chars[self.pos].is_alphanumeric() || self.chars[self.pos] == '_')
            {
                self.pos += 1;
            }
            let ident: String = self.chars[start..self.pos].iter().collect();
            self.skip_ws();
            if self.pos < self.chars.len() && self.chars[self.pos] == '(' {
                self.pos += 1;
                let mut args = Vec::new();
                self.skip_ws();
                if self.pos < self.chars.len() && self.chars[self.pos] != ')' {
                    args.push(self.parse_expr());
                    while self.consume(',') {
                        args.push(self.parse_expr());
                    }
                }
                if !self.consume(')') {
                    self.error = true;
                    return 0.0;
                }
                let fn_name = ident.to_ascii_lowercase();
                if args.len() == 1 {
                    let x = args[0];
                    return match fn_name.as_str() {
                        "sin" => (x * K_PI / 180.0).sin(),
                        "cos" => (x * K_PI / 180.0).cos(),
                        "tan" => (x * K_PI / 180.0).tan(),
                        "sqrt" if x >= 0.0 => x.sqrt(),
                        "abs" => x.abs(),
                        "round" => x.round(),
                        "floor" => x.floor(),
                        "ceil" => x.ceil(),
                        _ => {
                            self.error = true;
                            0.0
                        }
                    };
                } else if args.len() == 2 {
                    return match fn_name.as_str() {
                        "min" => args[0].min(args[1]),
                        "max" => args[0].max(args[1]),
                        "pow" => args[0].powf(args[1]),
                        _ => {
                            self.error = true;
                            0.0
                        }
                    };
                }
                self.error = true;
                return 0.0;
            }

            if ident.eq_ignore_ascii_case("pi") {
                return K_PI;
            }
            let Some(val) = self.params.get(&ident) else {
                self.error = true;
                return 0.0;
            };
            if let Some(s) = val.as_str() {
                if self.depth >= 16 || self.visiting.contains(&ident) {
                    self.error = true;
                    return 0.0;
                }
                let mut next_vis = self.visiting.clone();
                next_vis.insert(ident);
                let mut sub = ExprParser::new(s, self.params, self.depth + 1, next_vis);
                return match sub.parse() {
                    Some(v) => v,
                    None => {
                        self.error = true;
                        0.0
                    }
                };
            }
            if let Some(n) = val.as_f64()
                && n.is_finite()
            {
                return n;
            }
            self.error = true;
            return 0.0;
        }
        self.error = true;
        0.0
    }
}

pub fn evaluate_expression(expr: &str, params: &Map<String, Value>) -> Option<f64> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(v) = trimmed.parse::<f64>()
        && v.is_finite()
    {
        return Some(v);
    }
    let mut parser = ExprParser::new(trimmed, params, 0, HashSet::new());
    parser.parse()
}

pub fn resolve_param_number(obj: &Map<String, Value>, key: &str, params: &Map<String, Value>, fallback: f64) -> f64 {
    let expr_key = format!("{key}Expr");
    if let Some(s) = obj.get(&expr_key).and_then(Value::as_str) {
        let t = s.trim();
        if !t.is_empty()
            && let Some(val) = evaluate_expression(t, params)
        {
            return val;
        }
    }
    let Some(raw) = obj.get(key) else {
        return fallback;
    };
    if let Some(s) = raw.as_str() {
        return evaluate_expression(s, params).unwrap_or(fallback);
    }
    if let Some(n) = raw.as_f64()
        && n.is_finite()
    {
        return n;
    }
    fallback
}
