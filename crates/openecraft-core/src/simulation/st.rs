//! Structured Text (IEC 61131-3) for the PLCs of the simulation: a program is read
//! once ([`Program::compile`]) and run cycle by cycle ([`Program::scan`]) on its
//! memory. The subset: variables of the types BOOL, the whole numbers, REAL and TIME,
//! the inputs and outputs of the PLC by name or by address (`%I0.0`), markers (`%M…`),
//! assignments, IF, CASE, FOR, WHILE, REPEAT, EXIT and RETURN, the usual operators
//! and functions, and the standard function blocks (`blocks`): timers, edges,
//! counters, flip-flops. No own function blocks, arrays, structures or strings.

pub mod blocks;
mod lexer;
mod parser;

use blocks::{Block, Field, Kind};
use openecraft_i18n::tr_fmt;
use std::collections::HashMap;

/// What is wrong with a program, and in which line.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    Int,
    Real,
    Time,
}

impl Type {
    pub fn name(self) -> &'static str {
        match self {
            Type::Bool => "BOOL",
            Type::Int => "INT",
            Type::Real => "REAL",
            Type::Time => "TIME",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Real(f64),
    /// Seconds.
    Time(f64),
}

impl Value {
    pub fn zero(ty: Type) -> Value {
        match ty {
            Type::Bool => Value::Bool(false),
            Type::Int => Value::Int(0),
            Type::Real => Value::Real(0.0),
            Type::Time => Value::Time(0.0),
        }
    }

    pub fn ty(self) -> Type {
        match self {
            Value::Bool(_) => Type::Bool,
            Value::Int(_) => Type::Int,
            Value::Real(_) => Type::Real,
            Value::Time(_) => Type::Time,
        }
    }

    pub fn truth(self) -> bool {
        match self {
            Value::Bool(b) => b,
            Value::Int(v) => v != 0,
            Value::Real(v) | Value::Time(v) => v != 0.0,
        }
    }

    /// As a number: true is 1, a time its seconds.
    pub fn number(self) -> f64 {
        match self {
            Value::Bool(b) => f64::from(u8::from(b)),
            Value::Int(v) => v as f64,
            Value::Real(v) | Value::Time(v) => v,
        }
    }

    /// The value as another type: a real number is rounded to a whole one.
    pub fn cast(self, ty: Type) -> Value {
        match ty {
            _ if self.ty() == ty => self,
            Type::Bool => Value::Bool(self.truth()),
            Type::Int => Value::Int(self.number().round() as i64),
            Type::Real => Value::Real(self.number()),
            Type::Time => Value::Time(self.number()),
        }
    }

    fn negated(self) -> Value {
        match self {
            Value::Bool(b) => Value::Bool(!b),
            Value::Int(v) => Value::Int(v.wrapping_neg()),
            Value::Real(v) => Value::Real(-v),
            Value::Time(v) => Value::Time(-v),
        }
    }

    /// As the language writes it: `TRUE`, `5`, `1.5`, `T#1.5s`.
    pub fn text(self) -> String {
        let real = |v: f64| {
            let text = format!("{v:.4}");
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        match self {
            Value::Bool(true) => "TRUE".into(),
            Value::Bool(false) => "FALSE".into(),
            Value::Int(v) => v.to_string(),
            Value::Real(v) => real(v),
            Value::Time(v) => format!("T#{}s", real(v)),
        }
    }

    /// Reads what `text` writes, and what a user types instead: `on`, `1`, `2,5`.
    pub fn parse(text: &str, ty: Type) -> Option<Value> {
        let t = text.trim().to_uppercase();
        let number = || t.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite());
        match ty {
            Type::Bool => match t.as_str() {
                "TRUE" | "ON" | "1" => Some(Value::Bool(true)),
                "FALSE" | "OFF" | "0" => Some(Value::Bool(false)),
                _ => None,
            },
            Type::Int => number().map(|v| Value::Int(v.round() as i64)),
            Type::Real => number().map(Value::Real),
            Type::Time => match t.strip_prefix("T#").or_else(|| t.strip_prefix("TIME#")) {
                Some(rest) => lexer::time(rest).map(Value::Time),
                None => number().map(Value::Time),
            },
        }
    }
}

/// An input or output of the PLC the program can name.
#[derive(Clone, Debug, PartialEq)]
pub struct Io {
    pub name: String,
    /// `I0.0`, `%QX1.2`, `IW64`.
    pub address: String,
    pub ty: Type,
}

/// A variable of a program: one it declares, an input or output of the PLC or a
/// marker.
#[derive(Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    pub ty: Type,
    pub address: Option<String>,
    /// A function block; its outputs are read as `name.Q`.
    pub block: Option<Kind>,
    init: Value,
}

/// An address as a key: in capitals, without the percent sign and without the X of a
/// bit, so that `%IX0.0` and `I0.0` are the same.
pub fn address_key(address: &str) -> String {
    let a = address.trim().trim_start_matches('%').to_uppercase();
    let mut chars = a.chars();
    match (chars.next(), chars.next()) {
        (Some(area @ ('I' | 'Q' | 'M' | 'E' | 'A')), Some('X')) => format!("{}{}", german(area), chars.as_str()),
        (Some(area), _) => format!("{}{}", german(area), &a[area.len_utf8()..]),
        _ => a,
    }
}

/// E and A are the inputs and outputs of German programs.
fn german(area: char) -> char {
    match area {
        'E' => 'I',
        'A' => 'Q',
        other => other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Or,
    Xor,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Func {
    Abs,
    Sqrt,
    Sin,
    Cos,
    Tan,
    Exp,
    Ln,
    Log,
    Trunc,
    Min,
    Max,
    Limit,
    Sel,
}

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Lit(Value),
    Var(usize),
    /// An input or output of a block.
    Field(usize, Field),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
    Cast(Type, Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
enum Target {
    Var(usize),
    Field(usize, Field),
}

/// A branch of a CASE: the ranges of its values and what is done for them.
type Branch = (Vec<(i64, i64)>, Vec<Stmt>);

#[derive(Clone, Debug, PartialEq)]
enum Stmt {
    Assign(Target, Expr),
    /// The call of a block: its inputs are set, it works, its outputs are handed on.
    Call { slot: usize, kind: Kind, inputs: Vec<(Field, Expr)>, outputs: Vec<(usize, Expr)> },
    If(Vec<(Expr, Vec<Stmt>)>, Vec<Stmt>),
    Case(Expr, Vec<Branch>, Vec<Stmt>),
    For { var: usize, from: Expr, to: Expr, by: Expr, body: Vec<Stmt>, line: usize },
    While(Expr, Vec<Stmt>, usize),
    Repeat(Vec<Stmt>, Expr, usize),
    Exit,
    Return,
}

/// A program ready to run.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub vars: Vec<Var>,
    /// The names in capitals; a variable can have several.
    names: HashMap<String, usize>,
    code: Vec<Stmt>,
}

/// What a program keeps between its cycles: the values of its variables and the
/// states of its function blocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub values: Vec<Value>,
    blocks: Vec<Block>,
    /// Passes through loops in all cycles so far.
    pub passes: u64,
}

/// The passes through loops a cycle may take: a loop that does not end stops the PLC
/// instead of the application.
const LOOPS: usize = 100_000;

enum Flow {
    Next,
    Exit,
    Return,
}

fn compare(op: Op, a: f64, b: f64) -> bool {
    match op {
        Op::Eq => a == b,
        Op::Ne => a != b,
        Op::Lt => a < b,
        Op::Le => a <= b,
        Op::Gt => a > b,
        _ => a >= b,
    }
}

fn whole(op: Op, a: i64, b: i64) -> i64 {
    match op {
        Op::Add => a.wrapping_add(b),
        Op::Sub => a.wrapping_sub(b),
        Op::Mul => a.wrapping_mul(b),
        // A division by zero gives zero instead of a fault.
        Op::Div => a.checked_div(b).unwrap_or(0),
        Op::Mod => a.checked_rem(b).unwrap_or(0),
        Op::Or => a | b,
        Op::Xor => a ^ b,
        _ => a & b,
    }
}

fn real(op: Op, a: f64, b: f64) -> f64 {
    let v = match op {
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
        _ => a % b,
    };
    if v.is_finite() { v } else { 0.0 }
}

fn binary(op: Op, a: Value, b: Value) -> Value {
    use Value::{Bool, Int, Real, Time};
    match (op, a, b) {
        (Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge, a, b) => Bool(compare(op, a.number(), b.number())),
        (_, Int(a), Int(b)) => Int(whole(op, a, b)),
        (Op::Or, a, b) => Bool(a.truth() || b.truth()),
        (Op::Xor, a, b) => Bool(a.truth() != b.truth()),
        (Op::And, a, b) => Bool(a.truth() && b.truth()),
        (_, Time(_), _) | (_, _, Time(_)) => Time(real(op, a.number(), b.number())),
        (_, a, b) => Real(real(op, a.number(), b.number())),
    }
}

fn call(func: Func, args: &[Value]) -> Value {
    let x = args.first().map_or(0.0, |v| v.number());
    let finite = |v: f64| Value::Real(if v.is_finite() { v } else { 0.0 });
    let pick = |best: fn(f64, f64) -> bool| args.iter().copied().reduce(|a, b| if best(b.number(), a.number()) { b } else { a }).unwrap_or(Value::Int(0));
    match func {
        Func::Abs => match args.first() {
            Some(Value::Int(v)) => Value::Int(v.wrapping_abs()),
            Some(Value::Time(v)) => Value::Time(v.abs()),
            _ => Value::Real(x.abs()),
        },
        Func::Sqrt => finite(x.sqrt()),
        Func::Sin => finite(x.sin()),
        Func::Cos => finite(x.cos()),
        Func::Tan => finite(x.tan()),
        Func::Exp => finite(x.exp()),
        Func::Ln => finite(x.ln()),
        Func::Log => finite(x.log10()),
        Func::Trunc => Value::Int(x.trunc() as i64),
        Func::Min => pick(|new, old| new < old),
        Func::Max => pick(|new, old| new > old),
        // LIMIT(lowest, value, highest).
        Func::Limit => match args {
            [low, v, _] if v.number() < low.number() => *low,
            [_, v, high] if v.number() > high.number() => *high,
            [_, v, _] => *v,
            _ => Value::Int(0),
        },
        // SEL(chooser, when false, when true).
        Func::Sel => match args {
            [g, a, b] => if g.truth() { *b } else { *a },
            _ => Value::Int(0),
        },
    }
}

struct Machine<'a> {
    program: &'a Program,
    mem: &'a mut Memory,
    now: f64,
    loops: usize,
}

impl Machine<'_> {
    fn eval(&self, e: &Expr) -> Value {
        match e {
            Expr::Lit(v) => *v,
            Expr::Var(slot) => self.mem.values[*slot],
            Expr::Field(slot, field) => self.mem.blocks[*slot].get(*field),
            Expr::Not(e) => match self.eval(e) {
                Value::Int(v) => Value::Int(!v),
                v => Value::Bool(!v.truth()),
            },
            Expr::Neg(e) => self.eval(e).negated(),
            Expr::Bin(op, a, b) => binary(*op, self.eval(a), self.eval(b)),
            Expr::Call(func, args) => call(*func, &args.iter().map(|a| self.eval(a)).collect::<Vec<_>>()),
            Expr::Cast(ty, e) => self.eval(e).cast(*ty),
        }
    }

    fn store(&mut self, slot: usize, value: Value) {
        self.mem.values[slot] = value.cast(self.program.vars[slot].ty);
    }

    /// Counts a pass through a loop.
    fn pass(&mut self, line: usize) -> Result<(), Error> {
        self.loops += 1;
        self.mem.passes += 1;
        if self.loops > LOOPS {
            return Err(Error { line, message: tr_fmt!("The loop does not end within a cycle") });
        }
        Ok(())
    }

    fn run(&mut self, code: &[Stmt]) -> Result<Flow, Error> {
        for stmt in code {
            match self.step(stmt)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    /// A pass through the body of a loop: how the loop ends, if it does.
    fn body(&mut self, body: &[Stmt], line: usize) -> Result<Option<Flow>, Error> {
        self.pass(line)?;
        Ok(match self.run(body)? {
            Flow::Next => None,
            Flow::Exit => Some(Flow::Next),
            Flow::Return => Some(Flow::Return),
        })
    }

    fn step(&mut self, stmt: &Stmt) -> Result<Flow, Error> {
        match stmt {
            Stmt::Assign(Target::Var(slot), value) => self.store(*slot, self.eval(value)),
            Stmt::Assign(Target::Field(slot, field), value) => {
                let v = self.eval(value);
                self.mem.blocks[*slot].set(*field, v);
            }
            Stmt::Call { slot, kind, inputs, outputs } => {
                for (field, value) in inputs {
                    let v = self.eval(value);
                    self.mem.blocks[*slot].set(*field, v);
                }
                self.mem.blocks[*slot].call(*kind, self.now);
                for (var, value) in outputs {
                    self.store(*var, self.eval(value));
                }
            }
            Stmt::If(branches, otherwise) => {
                let chosen = branches.iter().find(|(cond, _)| self.eval(cond).truth()).map_or(otherwise, |(_, body)| body);
                return self.run(chosen);
            }
            Stmt::Case(on, cases, otherwise) => {
                let v = self.eval(on).number().round() as i64;
                let chosen = cases.iter().find(|(labels, _)| labels.iter().any(|(from, to)| (*from..=*to).contains(&v))).map_or(otherwise, |(_, body)| body);
                return self.run(chosen);
            }
            Stmt::For { var, from, to, by, body, line } => return self.for_loop(*var, (from, to, by), body, *line),
            Stmt::While(cond, body, line) => {
                while self.eval(cond).truth() {
                    if let Some(flow) = self.body(body, *line)? {
                        return Ok(flow);
                    }
                }
            }
            Stmt::Repeat(body, until, line) => loop {
                if let Some(flow) = self.body(body, *line)? {
                    return Ok(flow);
                }
                if self.eval(until).truth() {
                    break;
                }
            },
            Stmt::Exit => return Ok(Flow::Exit),
            Stmt::Return => return Ok(Flow::Return),
        }
        Ok(Flow::Next)
    }

    fn for_loop(&mut self, var: usize, (from, to, by): (&Expr, &Expr, &Expr), body: &[Stmt], line: usize) -> Result<Flow, Error> {
        let whole = |m: &Machine, e: &Expr| m.eval(e).number().round() as i64;
        let (to, by) = (whole(self, to), whole(self, by));
        self.store(var, self.eval(from));
        loop {
            let i = self.mem.values[var].number().round() as i64;
            if (by >= 0 && i > to) || (by < 0 && i < to) {
                return Ok(Flow::Next);
            }
            if let Some(flow) = self.body(body, line)? {
                return Ok(flow);
            }
            let i = self.mem.values[var].number().round() as i64;
            self.store(var, Value::Int(i.wrapping_add(by)));
        }
    }
}

impl Program {
    /// Reads a program for a PLC with the inputs and outputs `io`.
    pub fn compile(source: &str, io: &[Io]) -> Result<Program, Error> {
        let mut parser = parser::Parser::new(lexer::words(source)?, io);
        let code = parser.program()?;
        Ok(Program { vars: parser.vars, names: parser.names, code })
    }

    /// The memory of the program before its first cycle.
    pub fn memory(&self) -> Memory {
        Memory { values: self.vars.iter().map(|v| v.init).collect(), blocks: vec![Block::default(); self.vars.len()], passes: 0 }
    }

    /// The variable with the name (capitals or not) or the address.
    pub fn var(&self, name: &str) -> Option<usize> {
        self.names.get(&name.trim().to_uppercase()).copied().or_else(|| {
            let key = address_key(name);
            self.vars.iter().position(|v| v.address.as_deref().is_some_and(|a| address_key(a) == key))
        })
    }

    /// One cycle at the time `now` (s). An error stops the PLC: a loop that does not
    /// end.
    pub fn scan(&self, mem: &mut Memory, now: f64) -> Result<(), Error> {
        Machine { program: self, mem, now, loops: 0 }.run(&self.code).map(|_| ())
    }
}

impl Memory {
    /// What a block shows at one of its inputs or outputs (name in capitals).
    pub fn field(&self, program: &Program, slot: usize, name: &str) -> Option<Value> {
        let kind = program.vars.get(slot)?.block?;
        kind.field(name).map(|(field, _, _)| self.blocks[slot].get(field))
    }
}

#[cfg(test)]
mod tests;
