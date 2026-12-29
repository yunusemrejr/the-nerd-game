//! A small, total formula language for content files.
//!
//! A lab device obeys a law, and the law belongs with the content that teaches
//! it: `"force / mass"`, `"2 ^ bits"`, `"atan(turns * amps / 400)"`. A formula is
//! parsed and name-checked once, at load, so a typo is a content error that
//! names the file and never a surprise in play. Evaluation cannot fail: it
//! allocates nothing and yields a number for every input.
//!
//! Grammar, loosest first: `== != < <= > >=` (1 or 0), `+ -`, `* /`, unary `-`,
//! `^` (right to left), then numbers, names, `f(a, b)` and parentheses. Angles
//! are in degrees. Truth is "not 0".

use std::fmt;

/// Deepest nesting a formula may have; content is trusted, a loop is not.
const MAX_DEPTH: usize = 32;

/// Why a formula was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaError(pub String);

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Number(f64),
    Name(usize),
    Neg(Box<Node>),
    Binary(Op, Box<Node>, Box<Node>),
    Call(Func, Vec<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Func {
    Abs,
    Min,
    Max,
    Floor,
    Ceil,
    Round,
    Sqrt,
    Exp,
    Ln,
    Log2,
    Sin,
    Cos,
    Tan,
    Atan,
    Erf,
    Mod,
    PowMod,
    BitAnd,
    And,
    Or,
    Not,
    Xor,
    If,
    Pick,
}

impl Func {
    /// The function and how many arguments it takes, at least and at most.
    fn named(name: &str) -> Option<(Func, usize, usize)> {
        Some(match name {
            "abs" => (Func::Abs, 1, 1),
            "min" => (Func::Min, 2, 2),
            "max" => (Func::Max, 2, 2),
            "floor" => (Func::Floor, 1, 1),
            "ceil" => (Func::Ceil, 1, 1),
            "round" => (Func::Round, 1, 1),
            "sqrt" => (Func::Sqrt, 1, 1),
            "exp" => (Func::Exp, 1, 1),
            "ln" => (Func::Ln, 1, 1),
            "log2" => (Func::Log2, 1, 1),
            "sin" => (Func::Sin, 1, 1),
            "cos" => (Func::Cos, 1, 1),
            "tan" => (Func::Tan, 1, 1),
            "atan" => (Func::Atan, 1, 1),
            "erf" => (Func::Erf, 1, 1),
            "mod" => (Func::Mod, 2, 2),
            "powmod" => (Func::PowMod, 3, 3),
            "band" => (Func::BitAnd, 2, 2),
            "and" => (Func::And, 2, 8),
            "or" => (Func::Or, 2, 8),
            "not" => (Func::Not, 1, 1),
            "xor" => (Func::Xor, 2, 2),
            "if" => (Func::If, 3, 3),
            "pick" => (Func::Pick, 2, 24),
            _ => return None,
        })
    }
}

/// A parsed formula over a fixed list of names.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula(Node);

impl Formula {
    /// Parses `text`; every name in it must be one of `names`.
    pub fn parse(text: &str, names: &[String]) -> Result<Self, FormulaError> {
        let mut parser = Parser {
            text,
            at: 0,
            names,
            depth: 0,
        };
        let node = parser.comparison()?;
        parser.space();
        if parser.at < text.len() {
            return Err(parser.error("unexpected text"));
        }
        Ok(Formula(node))
    }

    /// The value with `values[i]` standing for the i-th name. Never fails: a
    /// division by zero or a root of a negative number gives 0.
    pub fn eval(&self, values: &[f64]) -> f64 {
        let value = eval(&self.0, values);
        if value.is_finite() {
            value
        } else {
            0.0
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    names: &'a [String],
    depth: usize,
}

impl Parser<'_> {
    fn error(&self, message: &str) -> FormulaError {
        FormulaError(format!(
            "{message} at character {} of \"{}\"",
            self.at + 1,
            self.text
        ))
    }

    fn space(&mut self) {
        while self.text[self.at..].starts_with(' ') {
            self.at += 1;
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.space();
        if self.text[self.at..].starts_with(token) {
            self.at += token.len();
            true
        } else {
            false
        }
    }

    fn comparison(&mut self) -> Result<Node, FormulaError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("too deeply nested"));
        }
        let left = self.sum()?;
        let mut node = left;
        // Two-character signs first, or "<=" would read as "<".
        for (token, op) in [
            ("==", Op::Eq),
            ("!=", Op::Ne),
            ("<=", Op::Le),
            (">=", Op::Ge),
            ("<", Op::Lt),
            (">", Op::Gt),
        ] {
            if self.eat(token) {
                node = Node::Binary(op, Box::new(node), Box::new(self.sum()?));
                break;
            }
        }
        self.depth -= 1;
        Ok(node)
    }

    fn sum(&mut self) -> Result<Node, FormulaError> {
        let mut node = self.product()?;
        loop {
            let op = if self.eat("+") {
                Op::Add
            } else if self.eat("-") {
                Op::Sub
            } else {
                return Ok(node);
            };
            node = Node::Binary(op, Box::new(node), Box::new(self.product()?));
        }
    }

    fn product(&mut self) -> Result<Node, FormulaError> {
        let mut node = self.unary()?;
        loop {
            let op = if self.eat("*") {
                Op::Mul
            } else if self.eat("/") {
                Op::Div
            } else {
                return Ok(node);
            };
            node = Node::Binary(op, Box::new(node), Box::new(self.unary()?));
        }
    }

    fn unary(&mut self) -> Result<Node, FormulaError> {
        if self.eat("-") {
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return Err(self.error("too deeply nested"));
            }
            let node = Node::Neg(Box::new(self.unary()?));
            self.depth -= 1;
            return Ok(node);
        }
        let base = self.atom()?;
        if self.eat("^") {
            // `2 ^ -n` and `a ^ b ^ c` both read the exponent as a unary.
            return Ok(Node::Binary(
                Op::Pow,
                Box::new(base),
                Box::new(self.unary()?),
            ));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Node, FormulaError> {
        self.space();
        if self.eat("(") {
            let node = self.comparison()?;
            if !self.eat(")") {
                return Err(self.error("expected )"));
            }
            return Ok(node);
        }
        let rest = &self.text[self.at..];
        let number = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        if number > 0 {
            let value = rest[..number]
                .parse()
                .map_err(|_| self.error("bad number"))?;
            self.at += number;
            return Ok(Node::Number(value));
        }
        let word = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if word == 0 {
            return Err(self.error("expected a number, a name or ("));
        }
        let name = &rest[..word];
        self.at += word;
        if self.eat("(") {
            return self.call(name);
        }
        if name == "pi" {
            return Ok(Node::Number(std::f64::consts::PI));
        }
        self.names
            .iter()
            .position(|known| known == name)
            .map(Node::Name)
            .ok_or_else(|| self.error(&format!("unknown name {name}, ending")))
    }

    fn call(&mut self, name: &str) -> Result<Node, FormulaError> {
        let Some((func, least, most)) = Func::named(name) else {
            return Err(self.error(&format!("unknown function {name}, ending")));
        };
        let mut args = vec![self.comparison()?];
        while self.eat(",") {
            args.push(self.comparison()?);
        }
        if !self.eat(")") {
            return Err(self.error("expected , or )"));
        }
        if args.len() < least || args.len() > most {
            return Err(self.error(&format!("wrong number of arguments for {name}, ending")));
        }
        Ok(Node::Call(func, args))
    }
}

fn truth(value: bool) -> f64 {
    f64::from(u8::from(value))
}

fn eval(node: &Node, values: &[f64]) -> f64 {
    match node {
        Node::Number(value) => *value,
        Node::Name(index) => values.get(*index).copied().unwrap_or(0.0),
        Node::Neg(inner) => -eval(inner, values),
        Node::Binary(op, left, right) => {
            let (a, b) = (eval(left, values), eval(right, values));
            match op {
                Op::Add => a + b,
                Op::Sub => a - b,
                Op::Mul => a * b,
                Op::Div => {
                    if b == 0.0 {
                        0.0
                    } else {
                        a / b
                    }
                }
                Op::Pow => a.powf(b),
                // Slider positions are sums of decimal steps: compare them as the player sees them.
                Op::Eq => truth((a - b).abs() < 1e-9),
                Op::Ne => truth((a - b).abs() >= 1e-9),
                Op::Lt => truth(a < b - 1e-9),
                Op::Le => truth(a <= b + 1e-9),
                Op::Gt => truth(a > b + 1e-9),
                Op::Ge => truth(a >= b - 1e-9),
            }
        }
        Node::Call(func, args) => call(*func, args, values),
    }
}

fn call(func: Func, args: &[Node], values: &[f64]) -> f64 {
    let arg = |index: usize| args.get(index).map_or(0.0, |node| eval(node, values));
    match func {
        Func::Abs => arg(0).abs(),
        Func::Min => arg(0).min(arg(1)),
        Func::Max => arg(0).max(arg(1)),
        Func::Floor => (arg(0) + 1e-9).floor(),
        Func::Ceil => (arg(0) - 1e-9).ceil(),
        Func::Round => arg(0).round(),
        Func::Sqrt => arg(0).max(0.0).sqrt(),
        Func::Exp => arg(0).exp(),
        Func::Ln => arg(0).ln(),
        Func::Log2 => arg(0).log2(),
        Func::Sin => arg(0).to_radians().sin(),
        Func::Cos => arg(0).to_radians().cos(),
        Func::Tan => arg(0).to_radians().tan(),
        Func::Atan => arg(0).atan().to_degrees(),
        Func::Erf => erf(arg(0)),
        Func::Mod => {
            let by = arg(1);
            if by == 0.0 {
                0.0
            } else {
                arg(0).rem_euclid(by)
            }
        }
        Func::PowMod => powmod(arg(0), arg(1), arg(2)),
        Func::BitAnd => (whole(arg(0)) & whole(arg(1))) as f64,
        Func::And => truth((0..args.len()).all(|index| arg(index) != 0.0)),
        Func::Or => truth((0..args.len()).any(|index| arg(index) != 0.0)),
        Func::Not => truth(arg(0) == 0.0),
        Func::Xor => truth((arg(0) != 0.0) != (arg(1) != 0.0)),
        Func::If => {
            if arg(0) != 0.0 {
                arg(1)
            } else {
                arg(2)
            }
        }
        Func::Pick => {
            let last = args.len() - 1;
            arg(1 + (arg(0).round().max(0.0) as usize).min(last - 1))
        }
    }
}

fn whole(value: f64) -> u64 {
    value.round().clamp(0.0, 4.0e9) as u64
}

/// `base ^ exponent mod modulus` over whole numbers up to about four billion.
fn powmod(base: f64, exponent: f64, modulus: f64) -> f64 {
    let modulus = u128::from(whole(modulus));
    if modulus == 0 {
        return 0.0;
    }
    let mut base = u128::from(whole(base)) % modulus;
    let mut exponent = whole(exponent);
    let mut result = 1 % modulus;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = result * base % modulus;
        }
        base = base * base % modulus;
        exponent >>= 1;
    }
    result as f64
}

/// The error function, to 1.5e-7 (Abramowitz and Stegun, 7.1.26).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    let y = 1.0 - poly * (-x * x).exp();
    if x < 0.0 {
        -y
    } else {
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> f64 {
        let names = ["x".to_owned(), "y_2".to_owned()];
        Formula::parse(text, &names)
            .unwrap_or_else(|error| panic!("{text}: {error}"))
            .eval(&[3.0, 0.5])
    }

    #[test]
    fn arithmetic_follows_the_usual_order() {
        for (text, want) in [
            ("1 + 2 * 3", 7.0),
            ("(1 + 2) * 3", 9.0),
            ("10 - 4 - 3", 3.0),
            ("2 ^ 3 ^ 2", 512.0),
            ("-2 ^ 2", -4.0),
            ("2 ^ -1", 0.5),
            ("8 / 4 / 2", 1.0),
            ("x * y_2", 1.5),
            ("- -x", 3.0),
            ("2*x == 6", 1.0),
            ("x < 3", 0.0),
            ("x <= 3", 1.0),
            ("x != 3", 0.0),
            ("(x > 2) + (x > 5)", 1.0),
        ] {
            assert!((value(text) - want).abs() < 1e-12, "{text}");
        }
    }

    #[test]
    fn functions_give_known_values() {
        for (text, want) in [
            ("sin(30)", 0.5),
            ("tan(45)", 1.0),
            ("atan(1)", 45.0),
            ("log2(1024)", 10.0),
            ("mod(-3, 26)", 23.0),
            ("powmod(5, 3, 33)", 26.0),
            ("powmod(powmod(9, 3, 33), 7, 33)", 9.0),
            ("band(6, 3)", 2.0),
            ("and(1, x, 0)", 0.0),
            ("or(0, x)", 1.0),
            ("xor(1, x)", 0.0),
            ("if(x > 2, 10, 20)", 10.0),
            ("pick(1, 4, 5, 6)", 5.0),
            ("pick(9, 4, 5, 6)", 6.0),
            ("pick(0-1, 4, 5, 6)", 4.0),
            ("round(2.4) + ceil(2.1) + floor(2.9)", 7.0),
            ("ceil(0.1 + 0.2 - 0.3)", 0.0),
        ] {
            assert!(
                (value(text) - want).abs() < 1e-9,
                "{text} = {}",
                value(text)
            );
        }
        assert!((value("erf(1)") - 0.842_700_79).abs() < 2e-7);
        assert!((value("erf(0-1)") + 0.842_700_79).abs() < 2e-7);
    }

    #[test]
    fn evaluation_never_leaves_the_number_line() {
        for text in [
            "1 / 0",
            "sqrt(0-1)",
            "ln(0)",
            "(0-8) ^ 0.5",
            "mod(1, 0)",
            "powmod(2, 9, 0)",
            "exp(9999)",
        ] {
            assert_eq!(value(text), 0.0, "{text}");
        }
    }

    #[test]
    fn mistakes_are_refused_with_the_place() {
        for (text, needle) in [
            ("1 +", "expected a number"),
            ("(1", "expected )"),
            ("z * 2", "unknown name z"),
            ("cube(2)", "unknown function cube"),
            ("min(1)", "wrong number of arguments"),
            ("1 2", "unexpected text"),
            ("1.2.3", "bad number"),
            ("é", "expected a number"),
            ("", "expected a number"),
        ] {
            let error = Formula::parse(text, &[]).expect_err(text).to_string();
            assert!(error.contains(needle), "{text}: {error}");
        }
        for deep in ["(".repeat(500), "-".repeat(500)] {
            assert!(Formula::parse(&deep, &[]).is_err());
        }
    }
}
