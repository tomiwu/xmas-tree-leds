//! The parser of the program language. It writes stack code in one pass.
//!
//! The first error stops the parser: the current token becomes `End`, thus all
//! loops end. The functions do not return errors one by one.

use heapless::Vec;

use super::lexer::{Lexer, Sym, Tok, Token};
use super::{
    BUILTINS, CONSTS_MAX, ErrorKind, GLOBALS_MAX, LOCALS_MAX, NEST_MAX, Op, OpCode, Part,
    ProgError, Program, SOURCE_MAX, STACK_MAX,
};

/// The binding power of `? :`, of the unary operators and of the binary operators.
const TERNARY_BP: u8 = 1;
const UNARY_BP: u8 = 8;
const INFIX: [(Sym, u8, Option<OpCode>); 14] = [
    (Sym::Question, TERNARY_BP, None),
    (Sym::OrOr, 2, Some(OpCode::Or)),
    (Sym::AndAnd, 3, Some(OpCode::And)),
    (Sym::EqEq, 4, Some(OpCode::Eq)),
    (Sym::Ne, 4, Some(OpCode::Ne)),
    (Sym::Lt, 5, Some(OpCode::Lt)),
    (Sym::Le, 5, Some(OpCode::Le)),
    (Sym::Gt, 5, Some(OpCode::Gt)),
    (Sym::Ge, 5, Some(OpCode::Ge)),
    (Sym::Plus, 6, Some(OpCode::Add)),
    (Sym::Minus, 6, Some(OpCode::Sub)),
    (Sym::Star, 7, Some(OpCode::Mul)),
    (Sym::Slash, 7, Some(OpCode::Div)),
    (Sym::Percent, 7, Some(OpCode::Mod)),
];

const ASSIGN: [(Sym, Option<OpCode>); 5] = [
    (Sym::Assign, None),
    (Sym::PlusEq, Some(OpCode::Add)),
    (Sym::MinusEq, Some(OpCode::Sub)),
    (Sym::StarEq, Some(OpCode::Mul)),
    (Sym::SlashEq, Some(OpCode::Div)),
];

const FUNCTIONS: [(&str, Part); 2] = [("beforeRender", Part::Before), ("render3D", Part::Render)];

/// The built-in values. `None` is the number of pixels.
const VALUES: [(&str, Option<f32>); 3] = [
    ("PI", Some(core::f32::consts::PI)),
    ("PI2", Some(core::f32::consts::TAU)),
    ("pixelCount", None),
];

/// A variable: local or global, with its index.
#[derive(Clone, Copy)]
struct Var(OpCode, u16);

impl Var {
    fn store(self) -> OpCode {
        match self.0 {
            OpCode::Local => OpCode::SetLocal,
            _ => OpCode::SetGlobal,
        }
    }
}

/// A marker `Var` for a built-in value: `Const` for all of them.
fn value_var(name: &str) -> Option<Var> {
    VALUES
        .iter()
        .any(|(n, _)| *n == name)
        .then_some(Var(OpCode::Const, 0))
}

/// The place of a token: line and column.
type At = (u16, u16);

struct Parser<'a, 'p> {
    lexer: Lexer<'a>,
    token: Token<'a>,
    prog: &'p mut Program,
    part: Part,
    seen: [bool; 3],
    globals: Vec<&'a str, GLOBALS_MAX>,
    locals: Vec<&'a str, LOCALS_MAX>,
    depth: i32,
    nest: usize,
    error: Option<ProgError>,
}

/// Compile the source text. The result runs in the VM.
pub fn compile(src: &str) -> Result<Program, ProgError> {
    let mut prog = Program::default();
    compile_into(src, &mut prog).map(|()| prog)
}

/// Compile the source text into `prog`. The caller owns the memory (the
/// firmware keeps it on the heap). After an error, `prog` has no use.
pub fn compile_into(src: &str, prog: &mut Program) -> Result<(), ProgError> {
    *prog = Program::default();
    if src.len() > SOURCE_MAX {
        return Err(ProgError::new(ErrorKind::TooLong, 1, 1));
    }
    let mut parser = Parser::new(src, prog);
    while parser.token.tok != Tok::End {
        parser.item();
    }
    parser.finish()
}

impl<'a, 'p> Parser<'a, 'p> {
    fn new(src: &'a str, prog: &'p mut Program) -> Self {
        let mut parser = Self {
            lexer: Lexer::new(src),
            token: Token {
                tok: Tok::End,
                line: 1,
                col: 1,
            },
            prog,
            part: Part::Start,
            seen: [true, false, false],
            globals: Vec::new(),
            locals: Vec::new(),
            depth: 0,
            nest: 0,
            error: None,
        };
        parser.advance();
        parser
    }

    fn finish(mut self) -> Result<(), ProgError> {
        if !self.seen[Part::Render as usize] {
            self.fail(ErrorKind::NoRender);
        }
        self.prog.globals = self.globals.len() as u8;
        self.prog.has_before = self.seen[Part::Before as usize];
        self.error.map_or(Ok(()), Err)
    }

    fn at(&self) -> At {
        (self.token.line, self.token.col)
    }

    fn fail_at(&mut self, kind: ErrorKind, (line, col): At) {
        self.error.get_or_insert(ProgError::new(kind, line, col));
        self.token.tok = Tok::End;
    }

    fn fail(&mut self, kind: ErrorKind) {
        self.fail_at(kind, self.at());
    }

    fn advance(&mut self) {
        if self.error.is_some() {
            return;
        }
        match self.lexer.next_token() {
            Ok(token) => self.token = token,
            Err(error) => self.fail_at(error.kind, (error.line, error.col)),
        }
    }

    fn peek(&self) -> Tok<'a> {
        let mut lexer = self.lexer.clone();
        lexer.next_token().map_or(Tok::End, |token| token.tok)
    }

    fn eat(&mut self, sym: Sym) -> bool {
        let found = self.token.tok == Tok::Sym(sym);
        if found {
            self.advance();
        }
        found
    }

    fn expect(&mut self, sym: Sym) {
        if !self.eat(sym) {
            self.fail(ErrorKind::Unexpected);
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.token.tok == Tok::Name(word);
        if found {
            self.advance();
        }
        found
    }

    fn name(&mut self) -> &'a str {
        let Tok::Name(name) = self.token.tok else {
            self.fail(ErrorKind::Unexpected);
            return "";
        };
        self.advance();
        name
    }

    /// Add one step. Return its index.
    fn emit_with(&mut self, op: Op, effect: i32) -> usize {
        self.depth = (self.depth + effect).max(0);
        if self.depth > STACK_MAX as i32 {
            self.fail(ErrorKind::StackTooDeep);
        }
        let index = self.prog.code[self.part as usize].len();
        if index >= self.part.limit() {
            self.fail(ErrorKind::CodeTooLong);
        }
        if self.error.is_none() {
            let _ = self.prog.code[self.part as usize].push(op);
        }
        index
    }

    fn emit(&mut self, code: OpCode, arg: u16) -> usize {
        self.emit_with(Op::new(code, arg), code.stack_effect())
    }

    /// Point the jump at `index` to the next step.
    fn patch(&mut self, index: usize) {
        let code = &mut self.prog.code[self.part as usize];
        let target = code.len() as u16;
        if let Some(op) = code.get_mut(index) {
            op.arg = target;
        }
    }

    fn constant(&mut self, value: f32) {
        let consts = &mut self.prog.consts;
        let found = consts.iter().position(|c| c.to_bits() == value.to_bits());
        let index = found.unwrap_or(consts.len());
        if found.is_none() && consts.push(value).is_err() {
            self.fail(ErrorKind::TooManyConsts);
        }
        self.emit(OpCode::Const, index.min(CONSTS_MAX) as u16);
    }

    fn enter(&mut self) -> bool {
        self.nest += 1;
        if self.nest > NEST_MAX {
            self.fail(ErrorKind::NestTooDeep);
        }
        self.error.is_none()
    }

    fn item(&mut self) {
        self.eat_word("export");
        if self.eat_word("function") {
            self.function();
        } else {
            self.statement();
        }
    }

    fn function(&mut self) {
        let at = self.at();
        let name = self.name();
        let Some(&(_, part)) = FUNCTIONS.iter().find(|(n, _)| *n == name) else {
            return self.fail_at(ErrorKind::BadFunction, at);
        };
        if self.seen[part as usize] {
            return self.fail_at(ErrorKind::Duplicate, at);
        }
        self.seen[part as usize] = true;
        self.part = part;
        self.params();
        self.block();
        self.prog.locals[part as usize] = self.locals.len() as u8;
        self.locals.clear();
        self.part = Part::Start;
    }

    fn params(&mut self) {
        self.expect(Sym::LParen);
        while let Tok::Name(name) = self.token.tok {
            self.advance();
            self.declare_local(name);
            if !self.eat(Sym::Comma) {
                break;
            }
        }
        if self.locals.len() > self.part.params_max() {
            self.fail(ErrorKind::TooManyParams);
        }
        self.expect(Sym::RParen);
    }

    fn declare_local(&mut self, name: &'a str) -> u16 {
        if self.locals.push(name).is_err() {
            self.fail(ErrorKind::TooManyLocals);
        }
        self.locals.len().saturating_sub(1) as u16
    }

    fn declare(&mut self, name: &'a str) -> Var {
        if self.part != Part::Start {
            return Var(OpCode::Local, self.declare_local(name));
        }
        if self.globals.push(name).is_err() {
            self.fail(ErrorKind::TooManyGlobals);
        }
        Var(OpCode::Global, self.globals.len().saturating_sub(1) as u16)
    }

    fn resolve(&self, name: &str) -> Option<Var> {
        let local = self.locals.iter().rposition(|n| *n == name);
        let global = || self.globals.iter().rposition(|n| *n == name);
        local
            .map(|i| Var(OpCode::Local, i as u16))
            .or_else(|| global().map(|i| Var(OpCode::Global, i as u16)))
    }

    fn block(&mut self) {
        self.expect(Sym::LBrace);
        while !matches!(self.token.tok, Tok::Sym(Sym::RBrace) | Tok::End) {
            self.statement();
        }
        self.expect(Sym::RBrace);
    }

    fn statement(&mut self) {
        if self.enter() {
            self.statement_kind();
        }
        self.nest -= 1;
    }

    fn statement_kind(&mut self) {
        match self.token.tok {
            Tok::Name("var") => self.var_decl(),
            Tok::Name("if") => self.if_statement(),
            Tok::Sym(Sym::LBrace) => self.block(),
            Tok::Sym(Sym::Semi) => self.advance(),
            _ => self.simple(),
        }
    }

    fn var_decl(&mut self) {
        self.advance();
        loop {
            let name = self.name();
            self.initial_value();
            let var = self.declare(name);
            self.emit(var.store(), var.1);
            if !self.eat(Sym::Comma) {
                break;
            }
        }
        self.eat(Sym::Semi);
    }

    fn initial_value(&mut self) {
        if self.eat(Sym::Assign) {
            self.expr(0);
        } else {
            self.constant(0.0);
        }
    }

    fn if_statement(&mut self) {
        self.advance();
        self.expect(Sym::LParen);
        self.expr(0);
        self.expect(Sym::RParen);
        let skip = self.emit(OpCode::JumpIfZero, 0);
        self.statement();
        if self.eat_word("else") {
            let end = self.emit(OpCode::Jump, 0);
            self.patch(skip);
            self.statement();
            self.patch(end);
        } else {
            self.patch(skip);
        }
    }

    /// The assignment operator after a name at the current token, if any.
    fn assign_op(&self) -> Option<(&'a str, Option<OpCode>)> {
        let Tok::Name(name) = self.token.tok else {
            return None;
        };
        let next = self.peek();
        let found = ASSIGN.iter().find(|(sym, _)| next == Tok::Sym(*sym))?;
        Some((name, found.1))
    }

    fn simple(&mut self) {
        match self.assign_op() {
            Some((name, op)) => self.assign(name, op),
            None => {
                self.expr(0);
                self.emit(OpCode::Pop, 0);
            }
        }
        self.eat(Sym::Semi);
    }

    fn assign(&mut self, name: &'a str, op: Option<OpCode>) {
        let at = self.at();
        self.advance();
        self.advance();
        let Some(var) = self.resolve(name) else {
            let read_only = VALUES.iter().any(|(n, _)| *n == name);
            let kind = [ErrorKind::UnknownName, ErrorKind::ReadOnly][usize::from(read_only)];
            return self.fail_at(kind, at);
        };
        if op.is_some() {
            self.emit(var.0, var.1);
        }
        self.expr(0);
        if let Some(code) = op {
            self.emit(code, 0);
        }
        self.emit(var.store(), var.1);
    }

    fn expr(&mut self, min_bp: u8) {
        if self.enter() {
            self.prefix();
            while let Some((bp, op)) = self.infix(min_bp) {
                self.advance();
                self.operator(bp, op);
            }
        }
        self.nest -= 1;
    }

    fn infix(&self, min_bp: u8) -> Option<(u8, Option<OpCode>)> {
        let Tok::Sym(sym) = self.token.tok else {
            return None;
        };
        let found = INFIX.iter().find(|(s, bp, _)| *s == sym && *bp >= min_bp)?;
        Some((found.1, found.2))
    }

    fn operator(&mut self, bp: u8, op: Option<OpCode>) {
        match op {
            Some(code) => {
                self.expr(bp + 1);
                self.emit(code, 0);
            }
            None => self.ternary(),
        }
    }

    fn ternary(&mut self) {
        let skip = self.emit(OpCode::JumpIfZero, 0);
        self.expr(0);
        self.expect(Sym::Colon);
        let end = self.emit(OpCode::Jump, 0);
        self.depth -= 1;
        self.patch(skip);
        self.expr(TERNARY_BP);
        self.patch(end);
    }

    fn prefix(&mut self) {
        let at = self.at();
        let tok = self.token.tok;
        self.advance();
        match tok {
            Tok::Num(value) => self.constant(value),
            Tok::Name(name) => self.name_expr(name, at),
            Tok::Sym(sym) => self.prefix_sym(sym, at),
            Tok::End => self.fail_at(ErrorKind::Unexpected, at),
        }
    }

    fn prefix_sym(&mut self, sym: Sym, at: At) {
        match sym {
            Sym::LParen => {
                self.expr(0);
                self.expect(Sym::RParen);
            }
            Sym::Minus => self.unary(OpCode::Neg),
            Sym::Bang => self.unary(OpCode::Not),
            _ => self.fail_at(ErrorKind::Unexpected, at),
        }
    }

    fn unary(&mut self, code: OpCode) {
        self.expr(UNARY_BP);
        self.emit(code, 0);
    }

    fn name_expr(&mut self, name: &'a str, at: At) {
        if self.eat(Sym::LParen) {
            return self.call(name, at);
        }
        let var = self.resolve(name).or_else(|| value_var(name));
        match var {
            Some(Var(OpCode::Const, _)) => self.value(name),
            Some(var) => {
                self.emit(var.0, var.1);
            }
            None => self.fail_at(ErrorKind::UnknownName, at),
        }
    }

    /// Push a built-in value. The name is in `VALUES`.
    fn value(&mut self, name: &str) {
        let value = VALUES.iter().find(|(n, _)| *n == name).and_then(|v| v.1);
        match value {
            Some(value) => self.constant(value),
            None => {
                self.emit(OpCode::PixelCount, 0);
            }
        }
    }

    fn call(&mut self, name: &str, at: At) {
        let Some(index) = BUILTINS.iter().position(|b| b.name == name) else {
            return self.fail_at(ErrorKind::UnknownFunction, at);
        };
        let arity = i32::from(BUILTINS[index].arity);
        if self.args() != arity {
            self.fail_at(ErrorKind::WrongArgCount, at);
        }
        self.emit_with(Op::new(OpCode::Call, index as u16), 1 - arity);
    }

    fn args(&mut self) -> i32 {
        let mut count = 0;
        while !matches!(self.token.tok, Tok::Sym(Sym::RParen) | Tok::End) {
            self.expr(0);
            count += 1;
            if !self.eat(Sym::Comma) {
                break;
            }
        }
        self.expect(Sym::RParen);
        count
    }
}

#[cfg(test)]
mod tests;
