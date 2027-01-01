use crate::diag::{Diag, Span};
use crate::lexer::{Part, Tok, Token};

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    I32,
    I64,
    I8,
    I16,
    U8,
    U16,
    U32,
    U64,
    Usize,
    Isize,
    Bool,
    Str,
    Void,
    Ptr(Box<Type>),
    Opt(Box<Type>),
    Err(Box<Type>),
    Array(usize, Box<Type>),
    Slice(Box<Type>),
    Struct(String),
    App(String, Vec<Type>),
}

impl Type {
    pub fn from_name(s: &str) -> Option<Type> {
        match s {
            "i32" => Some(Type::I32),
            "i64" => Some(Type::I64),
            "i8" => Some(Type::I8),
            "i16" => Some(Type::I16),
            "u8" => Some(Type::U8),
            "u16" => Some(Type::U16),
            "u32" => Some(Type::U32),
            "u64" => Some(Type::U64),
            "usize" => Some(Type::Usize),
            "isize" => Some(Type::Isize),
            "bool" => Some(Type::Bool),
            "str" => Some(Type::Str),
            _ => None,
        }
    }
    pub fn name(&self) -> String {
        match self {
            Type::I32 => "i32".into(),
            Type::I64 => "i64".into(),
            Type::I8 => "i8".into(),
            Type::I16 => "i16".into(),
            Type::U8 => "u8".into(),
            Type::U16 => "u16".into(),
            Type::U32 => "u32".into(),
            Type::U64 => "u64".into(),
            Type::Usize => "usize".into(),
            Type::Isize => "isize".into(),
            Type::Bool => "bool".into(),
            Type::Str => "str".into(),
            Type::Void => "void".into(),
            Type::Ptr(inner) => format!("*{}", inner.name()),
            Type::Opt(inner) => format!("?{}", inner.name()),
            Type::Err(inner) => format!("!{}", inner.name()),
            Type::Array(n, inner) => format!("[{}]{}", n, inner.name()),
            Type::Slice(inner) => format!("[]{}", inner.name()),
            Type::Struct(name) => name.clone(),
            Type::App(base, args) => format!("{}<{}>", base, args.iter().map(|a| a.name()).collect::<Vec<_>>().join(", ")),
        }
    }
    pub fn is_optional(&self) -> bool { matches!(self, Type::Opt(_)) }
    pub fn inner(&self) -> Option<&Type> { if let Type::Opt(i)=self { Some(i) } else { None } }
    pub fn is_int(&self) -> bool { matches!(self, Type::I32|Type::I64|Type::I8|Type::I16|Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize|Type::Isize) }
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp { Add,Sub,Mul,Div,Mod,Eq,Neq,Lt,Le,Gt,Ge,And,Or,NullCoalesce }
#[derive(Debug, Clone, Copy)]
pub enum UnOp { Neg, Not }
#[derive(Debug, Clone, Copy)]
pub enum AssignOp { Assign,Add,Sub,Mul,Div,Mod }

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i128, Span),
    Bool(bool, Span),
    Char(char, Span),
    Str(Vec<Part>, Span),
    Var(String, Span),
    Null(Span),
    Unary { op: UnOp, expr: Box<Expr>, span: Span },
    Binary { op: BinOp, left: Box<Expr>, right: Box<Expr>, span: Span },
    Group(Box<Expr>, Span),
    Call { name: String, type_args: Vec<Type>, args: Vec<Expr>, span: Span },
    Field { expr: Box<Expr>, field: String, span: Span },
    ArrowField { expr: Box<Expr>, field: String, span: Span },
    Index { expr: Box<Expr>, index: Box<Expr>, span: Span },
    Slice { expr: Box<Expr>, span: Span },
    AddrOf(Box<Expr>, Span),
    Deref(Box<Expr>, Span),
    Cast { expr: Box<Expr>, ty: Type, span: Span },
    StructLit { name: String, type_args: Vec<Type>, fields: Vec<(String, Expr)>, span: Span },
    SizeOf(Type, Span),
    AlignOf(Type, Span),
    Zero(Span),
}
impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Int(_,s)|Expr::Bool(_,s)|Expr::Char(_,s)|Expr::Str(_,s)|Expr::Var(_,s)|Expr::Null(s)
            |Expr::Unary{span:s,..}|Expr::Binary{span:s,..}|Expr::Group(_,s)|Expr::Call{span:s,..}
            |Expr::Field{span:s,..}|Expr::ArrowField{span:s,..}|Expr::Index{span:s,..}|Expr::Slice{span:s,..}
            |Expr::AddrOf(_,s)|Expr::Deref(_,s)|Expr::Cast{span:s,..}|Expr::StructLit{span:s,..}|Expr::SizeOf(_,s)|Expr::AlignOf(_,s)|Expr::Zero(s) => *s,
        }
    }
}

#[derive(Debug, Clone)]
pub enum MatchPattern {
    Int(i128, Span),
    Range(i128, i128, bool, Span), // inclusive range flag
    EnumVariant(String, String, Option<String>, Span), // enum, variant, optional binding
    Wildcard(Span),
}
#[derive(Debug, Clone)]
pub struct MatchArm { pub pattern: MatchPattern, pub body: Vec<Stmt> }

#[derive(Debug, Clone)]
pub enum Stmt {
    Let { ty: Type, name: String, span: Span, value: Expr, volatile: bool },
    LetElse { ty: Type, name: String, span: Span, value: Expr, else_bind: Option<(String, Span)>, else_body: Vec<Stmt>, else_span: Span, volatile: bool },
    Assign { name: String, span: Span, op: AssignOp, value: Expr },
    AssignTarget { target: Expr, value: Expr },
    Print { args: Vec<Expr>, newline: bool },
    Return(Option<Expr>, Span),
    CallElse { call: Expr, else_bind: Option<(String, Span)>, else_body: Vec<Stmt>, else_span: Span },
    If { cond: Expr, then_body: Vec<Stmt>, else_body: Vec<Stmt> },
    While { cond: Expr, body: Vec<Stmt> },
    For { init: Box<Stmt>, cond: Expr, step: Box<Stmt>, body: Vec<Stmt> },
    Break(Span),
    Continue(Span),
    Defer(Box<Stmt>),
    DeferBlock(Vec<Stmt>),
    Write { target: Expr, value: Expr },
    Fail(Expr, Span),
    Match { expr: Expr, arms: Vec<MatchArm>, span: Span },
    ExprStmt(Expr),
}

#[derive(Debug, Clone)]
pub struct Param { pub ty: Type, pub name: String, pub span: Span }
#[derive(Debug, Clone)]
pub struct Func { pub name: String, pub type_params: Vec<String>, pub params: Vec<Param>, pub ret: Type, pub body: Vec<Stmt>, pub span: Span, pub no_mangle: bool, pub section: Option<String> }
#[derive(Debug, Clone)]
pub struct Field { pub ty: Type, pub name: String, pub span: Span }
#[derive(Debug, Clone)]
pub struct StructDef { pub name: String, pub type_params: Vec<String>, pub fields: Vec<Field>, pub packed: bool, pub span: Span }
#[derive(Debug, Clone)]
pub struct ExternFunc { pub name: String, pub params: Vec<Param>, pub ret: Type, pub span: Span }
#[derive(Debug, Clone)]
pub struct EnumVariant { pub name: String, pub value: i64, pub payload: Option<Type>, pub span: Span }
#[derive(Debug, Clone)]
pub struct EnumDef { pub name: String, pub variants: Vec<EnumVariant>, pub span: Span }
#[derive(Debug, Clone)]
pub struct UseDecl { pub path: String, pub alias: Option<String>, pub items: Vec<(String, Option<String>)>, pub span: Span }
#[derive(Debug)]
pub struct Program { pub funcs: Vec<Func>, pub structs: Vec<StructDef>, pub externs: Vec<ExternFunc>, pub uses: Vec<UseDecl>, pub enums: Vec<EnumDef> }

struct Parser { toks: Vec<Token>, i: usize }
impl Parser {
    fn peek(&self) -> &Tok { &self.toks[self.i].tok }
    fn peek_span(&self) -> Span { self.toks[self.i].span }
    fn next(&mut self) -> Token { let t=self.toks[self.i].clone(); if self.i+1<self.toks.len(){self.i+=1;} t }
    fn eat(&mut self, tok: &Tok) -> bool { if &self.toks[self.i].tok==tok { self.next(); true } else { false } }
    fn expect(&mut self, want: Tok, what:&str) -> Result<Token,Diag> { let t=self.next(); if t.tok==want {Ok(t)} else {Err(Diag::new("E010", format!("expected {}", what), t.span))} }
    fn ident(&mut self) -> Result<(String,Span),Diag> { let t=self.next(); match t.tok { Tok::Ident(s)=>Ok((s,t.span)), _=>Err(Diag::new("E011","expected a name",t.span).with_help("use an identifier made of letters, digits, and `_` (it cannot start with a digit or be a keyword)")) } }
    fn skip_newlines(&mut self){ while *self.peek()==Tok::Newline { self.next(); } }
    fn peek_past_newlines(&self)->&Tok{ let mut j=self.i; while j<self.toks.len() && self.toks[j].tok==Tok::Newline {j+=1;} &self.toks[j.min(self.toks.len()-1)].tok }

    fn parse_type(&mut self) -> Result<Type, Diag> {
        if self.eat(&Tok::Question) { let inner=self.parse_type()?; return Ok(Type::Opt(Box::new(inner))); }
        if self.eat(&Tok::Bang) { let inner=self.parse_type()?; return Ok(Type::Err(Box::new(inner))); }
        if self.eat(&Tok::Star) { let inner=self.parse_type()?; return Ok(Type::Ptr(Box::new(inner))); }
        if self.eat(&Tok::LBracket) {
            if self.eat(&Tok::RBracket) { let inner=self.parse_type()?; return Ok(Type::Slice(Box::new(inner))); }
            let n_tok=self.next();
            let n = match n_tok.tok { Tok::Int(v)=>v as usize, _=>return Err(Diag::new("E010","expected array length", n_tok.span)) };
            self.expect(Tok::RBracket, "`]`")?;
            let inner=self.parse_type()?; return Ok(Type::Array(n, Box::new(inner)));
        }
        let (mut ty_name, _ty_span)=self.ident()?;
        while *self.peek()==Tok::Dot {
            if matches!(self.toks.get(self.i+1).map(|t|&t.tok), Some(Tok::Ident(_))) {
                self.next(); // dot
                let (part, _) = self.ident()?;
                ty_name.push('.');
                ty_name.push_str(&part);
            } else {
                break;
            }
        }
        if *self.peek() == Tok::Lt {
            // Generic type application: Name<T, U>
            self.next();
            let mut args = Vec::new();
            if *self.peek() != Tok::Gt {
                loop {
                    args.push(self.parse_type()?);
                    if self.eat(&Tok::Comma) { continue; }
                    break;
                }
            }
            self.expect(Tok::Gt, "`>`")?;
            if args.is_empty() {
                return Err(Diag::new("E132", format!("generic type `{}` needs at least one type argument", ty_name), self.peek_span()));
            }
            return Ok(Type::App(ty_name, args));
        }
        if ty_name == "void" { return Ok(Type::Void); }
        if let Some(t)=Type::from_name(&ty_name) { return Ok(t); }
        Ok(Type::Struct(ty_name))
    }

    fn try_type_args(&mut self) -> Option<Vec<Type>> {
        if *self.peek() != Tok::Lt { return None; }
        let save = self.i;
        self.next();
        let mut args = Vec::new();
        loop {
            match self.parse_type() {
                Ok(t) => args.push(t),
                Err(_) => { self.i = save; return None; }
            }
            if self.eat(&Tok::Comma) { continue; }
            if self.eat(&Tok::Gt) { break; }
            self.i = save;
            return None;
        }
        if args.is_empty() { self.i = save; return None; }
        Some(args)
    }

    fn parse_match_atom(&mut self) -> Result<MatchPattern, Diag> {
        if *self.peek()==Tok::Ident("_".to_string()) { let t=self.next(); return Ok(MatchPattern::Wildcard(t.span)); }
        match self.peek().clone() {
            Tok::Int(n) => { let t=self.next(); Ok(MatchPattern::Int(n as i128, t.span)) }
            Tok::Minus => { let t=self.next(); let t2=self.next(); match t2.tok { Tok::Int(n)=>Ok(MatchPattern::Int(-(n as i128), Span{start:t.span.start,end:t2.span.end})), _=>Err(Diag::new("E010","expected integer match pattern", t2.span)) } }
            Tok::Ident(name) => {
                let t=self.next();
                if *self.peek()==Tok::Dot {
                    self.next();
                    let (v,vs)=self.ident()?;
                    let mut bind = None;
                    let mut end = vs.end;
                    if *self.peek()==Tok::LParen {
                        self.next();
                        let (bname,bspan)=self.ident()?;
                        bind = Some(bname);
                        let close=self.expect(Tok::RParen, "`)`")?;
                        end = close.span.end;
                        let _ = bspan;
                    }
                    Ok(MatchPattern::EnumVariant(name, v, bind, Span{start:t.span.start,end}))
                } else if name=="_" {
                    Ok(MatchPattern::Wildcard(t.span))
                } else {
                    Err(Diag::new("E010", format!("expected enum variant pattern like `Enum.Variant` or `_` (got `{}`)", name), t.span).with_help("use `EnumName.Variant`, `Enum.Variant(x)`, an integer literal, a range, or `_`"))
                }
            }
            _ => Err(Diag::new("E010","expected match pattern", self.peek_span()))
        }
    }

    fn parse_match_pattern(&mut self) -> Result<MatchPattern, Diag> {
        let first = self.parse_match_atom()?;
        if let MatchPattern::Int(lo, sp) = first {
            let mut inclusive = false;
            let mut is_range = false;
            if self.eat(&Tok::DotDotEq) { inclusive = true; is_range = true; }
            else if self.eat(&Tok::DotDot) { is_range = true; }
            if is_range {
                let hi = match self.parse_match_atom()? {
                    MatchPattern::Int(v, _) => v,
                    _ => return Err(Diag::new("E010", "expected integer range bound", sp)),
                };
                return Ok(MatchPattern::Range(lo, hi, inclusive, sp));
            }
            return Ok(MatchPattern::Int(lo, sp));
        }
        Ok(first)
    }

    fn primary(&mut self) -> Result<Expr,Diag> {
        let t=self.next();
        Ok(match t.tok {
            Tok::Int(n)=>Expr::Int(n as i128,t.span),
            Tok::Char(c)=>Expr::Char(c,t.span),
            Tok::Str(parts)=>Expr::Str(parts,t.span),
            Tok::Ident(ref s) if s=="true"=>Expr::Bool(true,t.span),
            Tok::Ident(ref s) if s=="false"=>Expr::Bool(false,t.span),
            Tok::Ident(ref s) if s=="null"=>Expr::Null(t.span),
            Tok::Ident(s)=>{
                if (s=="sizeof" || s=="alignof") && *self.peek()==Tok::LParen {
                    let save = self.i;
                    self.next(); // (
                    if let Ok(ty) = self.parse_type() {
                        if *self.peek()==Tok::RParen {
                            let close=self.expect(Tok::RParen, "`)`")?;
                            let sp=Span{start:t.span.start,end:close.span.end};
                            if s=="sizeof" { return Ok(Expr::SizeOf(ty, sp)); }
                            return Ok(Expr::AlignOf(ty, sp));
                        }
                    }
                    self.i = save;
                }
                let mut type_args = Vec::new();
                if *self.peek()==Tok::Lt {
                    let save = self.i;
                    if let Some(args) = self.try_type_args() {
                        if *self.peek()==Tok::LParen || *self.peek()==Tok::LBrace {
                            type_args = args;
                        } else {
                            self.i = save;
                        }
                    }
                }
                if *self.peek()==Tok::LParen {
                    self.next(); let mut args=Vec::new(); self.skip_newlines();
                    if *self.peek()!=Tok::RParen { args.push(self.expr()?); while self.eat(&Tok::Comma){ self.skip_newlines(); args.push(self.expr()?);} }
                    let close=self.expect(Tok::RParen, "`)`")?;
                    Expr::Call{ name:s, type_args, args, span:Span{start:t.span.start,end:close.span.end} }
                } else if *self.peek()==Tok::LBrace {
                    let is_struct = match self.toks.get(self.i+1).map(|x|&x.tok) { Some(Tok::RBrace)=>true, Some(Tok::Ident(_))=>matches!(self.toks.get(self.i+2).map(|x|&x.tok), Some(Tok::Colon)), _=>false };
                    if is_struct {
                        self.next(); let mut fields=Vec::new(); self.skip_newlines();
                        if *self.peek()!=Tok::RBrace { loop { let (fname,_)=self.ident()?; self.expect(Tok::Colon, "`:`")?; let val=self.expr()?; fields.push((fname,val)); if !self.eat(&Tok::Comma){break;} self.skip_newlines(); if *self.peek()==Tok::RBrace {break;} } }
                        let close=self.expect(Tok::RBrace,"`}`")?;
                        Expr::StructLit{ name:s, type_args, fields, span:Span{start:t.span.start,end:close.span.end} }
                    } else { Expr::Var(s,t.span) }
                } else { Expr::Var(s,t.span) }
            }
            Tok::LParen=>{ let e=self.expr()?; let close=self.expect(Tok::RParen, "`)`")?; Expr::Group(Box::new(e), Span{start:t.span.start,end:close.span.end}) }
            _=>return Err(Diag::new("E013","expected a value", t.span).with_help("expected an expression such as a literal, variable, call, or parenthesized value")),
        })
    }

    fn flatten_name(e: &Expr) -> Option<String> {
        match e {
            Expr::Var(n,_) => Some(n.clone()),
            Expr::Field{expr, field, ..} => Self::flatten_name(expr).map(|b| format!("{}.{}", b, field)),
            _ => None,
        }
    }

    fn postfix(&mut self) -> Result<Expr,Diag> {
        let mut e=self.primary()?;
        loop {
            match self.peek() {
                Tok::Dot => { self.next(); let (field,fspan)=self.ident()?;
                    let mut type_args = Vec::new();
                    if *self.peek()==Tok::Lt {
                        let save = self.i;
                        if let Some(args_t) = self.try_type_args() {
                            if *self.peek()==Tok::LParen { type_args = args_t; } else { self.i = save; }
                        }
                    }
                    if *self.peek()==Tok::LParen {
                        // method call: flatten module/type chains like io.write() or net.UdpSocket.bind()
                        let base_name = Self::flatten_name(&e);
                        self.next(); let mut args=Vec::new(); self.skip_newlines(); if *self.peek()!=Tok::RParen { args.push(self.expr()?); while self.eat(&Tok::Comma){ self.skip_newlines(); args.push(self.expr()?);} } let close=self.expect(Tok::RParen, "`)`")?;
                        let span=Span{start:e.span().start,end:close.span.end};
                        if let Some(base)=base_name { e=Expr::Call{name:format!("{}.{}", base, field), type_args, args, span}; } else { e=Expr::Call{name:field, type_args, args, span}; }
                    } else { let span=Span{start:e.span().start,end:fspan.end}; e=Expr::Field{expr:Box::new(e), field, span}; } }
                Tok::Arrow => { self.next(); let (field,fspan)=self.ident()?; let span=Span{start:e.span().start,end:fspan.end}; e=Expr::ArrowField{expr:Box::new(e), field, span}; }
                Tok::LBracket => { self.next(); if self.eat(&Tok::Colon) { let end=self.expect(Tok::RBracket, "`]`")?; let span=Span{start:e.span().start,end:end.span.end}; e=Expr::Slice{expr:Box::new(e), span}; } else { let idx=self.expr()?; let end=self.expect(Tok::RBracket, "`]`")?; let span=Span{start:e.span().start,end:end.span.end}; e=Expr::Index{expr:Box::new(e), index:Box::new(idx), span}; } }
                _ => break,
            }
        }
        Ok(e)
    }

    fn cast_expr(&mut self) -> Result<Expr,Diag> {
        let mut e = self.unary()?;
        while let Tok::Ident(s) = self.peek() {
            if s == "as" {
                self.next();
                let ty=self.parse_type()?;
                let end=self.toks[self.i.saturating_sub(1)].span;
                let span=Span{start:e.span().start,end:end.end};
                e=Expr::Cast{expr:Box::new(e), ty, span};
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn unary(&mut self) -> Result<Expr,Diag> {
        match self.peek() {
            Tok::Minus => { let t=self.next(); let expr=self.unary()?; let span=Span{start:t.span.start,end:expr.span().end}; Ok(Expr::Unary{op:UnOp::Neg, expr:Box::new(expr), span}) }
            Tok::Bang => { let t=self.next(); let expr=self.unary()?; let span=Span{start:t.span.start,end:expr.span().end}; Ok(Expr::Unary{op:UnOp::Not, expr:Box::new(expr), span}) }
            Tok::Amp => { let t=self.next(); let expr=self.unary()?; let span=Span{start:t.span.start,end:expr.span().end}; Ok(Expr::AddrOf(Box::new(expr), span)) }
            Tok::Star => { let t=self.next(); let expr=self.unary()?; let span=Span{start:t.span.start,end:expr.span().end}; Ok(Expr::Deref(Box::new(expr), span)) }
            _ => self.postfix(),
        }
    }

    fn binary<F>(&mut self, mut lhs: Expr, ops:F) -> Result<Expr,Diag> where F: Fn(&Tok)->Option<BinOp> {
        while let Some(op)=ops(self.peek()) {
            self.next();
            let rhs = match op {
                BinOp::Or=>self.and(), BinOp::And=>self.equality(), BinOp::Eq|BinOp::Neq=>self.compare(),
                BinOp::Lt|BinOp::Le|BinOp::Gt|BinOp::Ge=>self.add(), BinOp::Add|BinOp::Sub=>self.mul(),
                BinOp::Mul|BinOp::Div|BinOp::Mod=>self.cast_expr(), BinOp::NullCoalesce=>self.or(),
            }?;
            let span=Span{start:lhs.span().start,end:rhs.span().end};
            lhs=Expr::Binary{op,left:Box::new(lhs),right:Box::new(rhs),span};
        }
        Ok(lhs)
    }
    fn mul(&mut self)->Result<Expr,Diag>{ let lhs=self.cast_expr()?; self.binary(lhs,|t|match t{Tok::Star=>Some(BinOp::Mul),Tok::Slash=>Some(BinOp::Div),Tok::Percent=>Some(BinOp::Mod),_=>None}) }
    fn add(&mut self)->Result<Expr,Diag>{ let lhs=self.mul()?; self.binary(lhs,|t|match t{Tok::Plus=>Some(BinOp::Add),Tok::Minus=>Some(BinOp::Sub),_=>None}) }
    fn compare(&mut self)->Result<Expr,Diag>{ let lhs=self.add()?; self.binary(lhs,|t|match t{Tok::Lt=>Some(BinOp::Lt),Tok::LtEq=>Some(BinOp::Le),Tok::Gt=>Some(BinOp::Gt),Tok::GtEq=>Some(BinOp::Ge),_=>None}) }
    fn equality(&mut self)->Result<Expr,Diag>{ let lhs=self.compare()?; self.binary(lhs,|t|match t{Tok::EqEq=>Some(BinOp::Eq),Tok::BangEq=>Some(BinOp::Neq),_=>None}) }
    fn and(&mut self)->Result<Expr,Diag>{ let lhs=self.equality()?; self.binary(lhs,|t|match t{Tok::AmpAmp=>Some(BinOp::And),_=>None}) }
    fn or(&mut self)->Result<Expr,Diag>{ let lhs=self.and()?; self.binary(lhs,|t|match t{Tok::PipePipe=>Some(BinOp::Or),_=>None}) }
    fn expr(&mut self)->Result<Expr,Diag>{ let mut lhs=self.or()?; while *self.peek()==Tok::Question { if self.toks.get(self.i+1).map(|t|&t.tok)==Some(&Tok::Question) { self.next(); self.next(); let rhs=self.or()?; let span=Span{start:lhs.span().start,end:rhs.span().end}; lhs=Expr::Binary{op:BinOp::NullCoalesce,left:Box::new(lhs),right:Box::new(rhs),span}; } else { break; } } Ok(lhs) }

    fn assign_op(tok:&Tok)->Option<AssignOp>{ match tok { Tok::Assign=>Some(AssignOp::Assign),Tok::PlusEq=>Some(AssignOp::Add),Tok::MinusEq=>Some(AssignOp::Sub),Tok::StarEq=>Some(AssignOp::Mul),Tok::SlashEq=>Some(AssignOp::Div),Tok::PercentEq=>Some(AssignOp::Mod),_=>None } }

    fn expect_paren_cond(&mut self, keyword:&str)->Result<Expr,Diag>{ if !self.eat(&Tok::LParen) { return Err(Diag::new("E004", format!("expected '(' after '{}' keyword", keyword), self.peek_span())); } let cond=self.expr()?; self.expect(Tok::RParen, "`)`")?; Ok(cond) }
    fn block(&mut self)->Result<Vec<Stmt>,Diag>{ if *self.peek()!=Tok::LBrace { return Err(Diag::new("E010","expected `{`", self.peek_span()).with_help("add a block body with `{ ... }` after the signature")); } self.expect(Tok::LBrace, "`{`")?; let mut body=Vec::new(); loop { self.skip_newlines(); if *self.peek()==Tok::RBrace {break;} if *self.peek()==Tok::Eof { return Err(Diag::new("E010","expected `}`", self.peek_span()).with_help("add a closing `}` to finish this block")); } body.push(self.stmt()?); if !matches!(self.peek(), Tok::Newline|Tok::RBrace) { return Err(Diag::new("E015","expected a new line", self.peek_span()).with_help("separate statements with a new line")); } } self.expect(Tok::RBrace, "`}`")?; Ok(body) }

    fn parse_else_handler(&mut self) -> Result<Option<(Option<(String, Span)>, Vec<Stmt>, Span)>, Diag> {
        let is_else = matches!(self.peek(), Tok::Ident(s) if s == "else");
        if !is_else { return Ok(None); }
        let else_span = self.peek_span();
        self.next(); // else
        let mut bind = None;
        if let Tok::Ident(name) = self.peek().clone() {
            if matches!(self.toks.get(self.i + 1).map(|t| &t.tok), Some(Tok::LBrace)) {
                let sp = self.peek_span();
                self.next();
                bind = Some((name, sp));
            }
        }
        if *self.peek() != Tok::LBrace {
            return Err(Diag::new("E016", "expected `{` after `else` handler", self.peek_span())
                .with_help("write `else { ... }` or `else err { ... }`"));
        }
        let body = self.block()?;
        Ok(Some((bind, body, else_span)))
    }

    fn simple_stmt(&mut self)->Result<Stmt,Diag>{
        // optional type let: ?T x = ...
        if *self.peek()==Tok::Question {
            let ty=self.parse_type()?; let (name,span)=self.ident()?; self.expect(Tok::Assign,"`=`")?; let value=self.expr()?;
            if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty,name,span,value,else_bind,else_body,else_span,volatile:false}); }
            return Ok(Stmt::Let{ty,name,span,value,volatile:false});
        }
        // pointer/array/slice typed let or deref assign: *ptr = ...
        if *self.peek()==Tok::Star || *self.peek()==Tok::LBracket {
            // Try parse as type first by saving position? easier: handle *deref = expr as AssignTarget
            // but *i32 ptr = ... is a type decl.
            // Distinguish: if starts with * and next-next looks like type decl pattern? 
            // We'll parse as expression target for *expr = ...
            // Type decl like *i32 ptr = &value: Star, Ident(i32), Ident(ptr), Assign
            let save=self.i;
            if let Ok(ty)=self.parse_type() {
                if let Tok::Ident(_) = self.peek() {
                    let (name,span)=self.ident()?;
                    if *self.peek()==Tok::Assign {
                        self.next(); let value=self.expr()?;
                        if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty,name,span,value,else_bind,else_body,else_span,volatile:false}); }
                        return Ok(Stmt::Let{ty,name,span,value,volatile:false});
                    }
                    if matches!(self.peek(), Tok::Newline | Tok::RBrace) {
                        return Ok(Stmt::Let{ty,name,span,value:Expr::Zero(span),volatile:false});
                    }
                }
            }
            self.i=save;
            // fall through to expr-based statement
            let e=self.expr()?;
            if Self::assign_op(self.peek()).is_some() { self.next(); let value=self.expr()?; return Ok(Stmt::AssignTarget{target:e,value}); }
            if matches!(e, Expr::Call{..}) {
                if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::CallElse{call:e,else_bind,else_body,else_span}); }
                return Ok(Stmt::ExprStmt(e));
            }
            return Err(Diag::new("E010","expected a statement", e.span()));
        }
        let (word,span)=self.ident()?;
        if word=="volatile" {
            let ty=self.parse_type()?;
            let (name,nspan)=self.ident()?;
            if self.eat(&Tok::Assign) {
                let value=self.expr()?;
                if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty,name,span:nspan,value,else_bind,else_body,else_span,volatile:true}); }
                return Ok(Stmt::Let{ty,name,span:nspan,value,volatile:true});
            }
            return Ok(Stmt::Let{ty,name,span:nspan,value:Expr::Zero(nspan),volatile:true});
        }
        if word=="print" || word=="println" {
            let newline=word=="println"; let mut args=Vec::new();
            if !matches!(self.peek(), Tok::Newline|Tok::RBrace|Tok::RParen) { args.push(self.expr()?); while self.eat(&Tok::Comma){ self.skip_newlines(); args.push(self.expr()?);} }
            return Ok(Stmt::Print{args,newline});
        }
        if word=="return" { if matches!(self.peek(), Tok::Newline|Tok::RBrace) { return Ok(Stmt::Return(None,span)); } let e=self.expr()?; let end=e.span().end; return Ok(Stmt::Return(Some(e), Span{start:span.start,end})); }
        if word=="fail" { let e=self.expr()?; let end=e.span().end; return Ok(Stmt::Fail(e, Span{start:span.start,end})); }
        if word=="break" { return Ok(Stmt::Break(span)); }
        if word=="continue" { return Ok(Stmt::Continue(span)); }
        if word=="defer" {
            if *self.peek() == Tok::LBrace {
                let body = self.block()?;
                return Ok(Stmt::DeferBlock(body));
            }
            let inner = self.simple_stmt()?;
            return Ok(Stmt::Defer(Box::new(inner)));
        }
        if word=="match" {
            self.expect(Tok::LParen, "`(`")?;
            let expr = self.expr()?;
            self.expect(Tok::RParen, "`)`")?;
            self.expect(Tok::LBrace, "`{`")?;
            let mut arms: Vec<MatchArm> = Vec::new();
            loop {
                self.skip_newlines();
                if *self.peek()==Tok::RBrace { break; }
                let first = self.parse_match_pattern()?;
                let mut patterns = vec![first];
                while self.eat(&Tok::Pipe) {
                    self.skip_newlines();
                    patterns.push(self.parse_match_pattern()?);
                }
                let has_bind = patterns.iter().any(|p| matches!(p, MatchPattern::EnumVariant(_, _, Some(_), _)));
                let has_wild = patterns.iter().any(|p| matches!(p, MatchPattern::Wildcard(_)));
                if patterns.len() > 1 && has_bind {
                    return Err(Diag::new("E010", "or-pattern bindings are not supported yet", self.peek_span()).with_help("use separate match arms when binding payloads"));
                }
                if patterns.len() > 1 && has_wild {
                    return Err(Diag::new("E010", "`_` cannot be combined with other patterns using `|`", self.peek_span()));
                }
                // accept => or :
                if !self.eat(&Tok::FatArrow) {
                    self.expect(Tok::Colon, "`=>` or `:`")?;
                }
                let body = if *self.peek()==Tok::LBrace { self.block()? } else { let st=self.simple_stmt()?; if *self.peek()==Tok::Newline { self.next(); } vec![st] };
                for pattern in patterns {
                    arms.push(MatchArm{pattern, body: body.clone()});
                }
                self.skip_newlines();
                if *self.peek()==Tok::RBrace { break; }
            }
            let close=self.expect(Tok::RBrace, "`}`")?;
            if arms.is_empty() { return Err(Diag::new("E010","match must have at least one arm", Span{start:span.start,end:close.span.end})); }
            return Ok(Stmt::Match{expr, arms, span:Span{start:span.start,end:close.span.end}});
        }
        if let Some(ty)=Type::from_name(&word) {
            let (name,nspan)=self.ident()?; if name=="true"||name=="false"||Type::from_name(&name).is_some() { return Err(Diag::new("E014","this word cannot be used as a variable name", nspan).with_help("choose a different name; keywords and built-in type names are reserved")); }
            if self.eat(&Tok::Assign) {
                let value=self.expr()?;
                if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty,name,span:nspan,value,else_bind,else_body,else_span,volatile:false}); }
                return Ok(Stmt::Let{ty,name,span:nspan,value,volatile:false});
            }
            return Ok(Stmt::Let{ty,name,span:nspan,value:Expr::Zero(nspan),volatile:false});
        }
        // generic type declaration or explicit generic call statement: Name<T> var = ... / fn<T>(...)
        if *self.peek()==Tok::Lt {
            let save = self.i;
            if let Some(type_args) = self.try_type_args() {
                if let Tok::Ident(_) = self.peek() {
                    let (name,nspan)=self.ident()?;
                    if self.eat(&Tok::Assign) {
                        let value=self.expr()?;
                        let ty=Type::App(word,type_args);
                        if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty,name,span:nspan,value,else_bind,else_body,else_span,volatile:false}); }
                        return Ok(Stmt::Let{ty,name,span:nspan,value,volatile:false});
                    }
                    if matches!(self.peek(), Tok::Newline | Tok::RBrace) {
                        let ty=Type::App(word,type_args);
                        return Ok(Stmt::Let{ty,name,span:nspan,value:Expr::Zero(nspan),volatile:false});
                    }
                } else if *self.peek()==Tok::LParen {
                    self.next(); let mut args=Vec::new(); self.skip_newlines();
                    if *self.peek()!=Tok::RParen { args.push(self.expr()?); while self.eat(&Tok::Comma){ self.skip_newlines(); args.push(self.expr()?);} }
                    let close=self.expect(Tok::RParen,"`)`")?;
                    let e=Expr::Call{name:word,type_args,args,span:Span{start:span.start,end:close.span.end}};
                    if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::CallElse{call:e,else_bind,else_body,else_span}); }
                    return Ok(Stmt::ExprStmt(e));
                }
            }
            self.i = save;
        }
        // qualified/user-defined type name: Name var = ... / alias.Type var = ...
        if *self.peek()==Tok::Dot && matches!(self.toks.get(self.i+1).map(|t|&t.tok), Some(Tok::Ident(_))) {
            // Maybe module-qualified type declaration: alias.Type name = expr
            let save = self.i;
            let mut ty_name = word.clone();
            let mut ok = true;
            while *self.peek()==Tok::Dot {
                if matches!(self.toks.get(self.i+1).map(|t|&t.tok), Some(Tok::Ident(_))) {
                    self.next();
                    let (part,_) = self.ident()?;
                    ty_name.push('.');
                    ty_name.push_str(&part);
                } else { ok = false; break; }
            }
            if ok {
                // optional generic args on qualified type
                let mut ty = if *self.peek()==Tok::Lt {
                    if let Some(type_args)=self.try_type_args() { Type::App(ty_name.clone(), type_args) } else { Type::Struct(ty_name.clone()) }
                } else {
                    Type::Struct(ty_name.clone())
                };
                if let Tok::Ident(name) = self.peek().clone() {
                    if name!="true" && name!="false" && Type::from_name(&name).is_none() {
                        // `Type name = ...` or `Type name` (zero init)
                        if self.toks.get(self.i+1).map(|t|&t.tok)==Some(&Tok::Assign) {
                            let (name,nspan)=self.ident()?; self.expect(Tok::Assign,"`=`")?; let value=self.expr()?;
                            if let Type::App(..)=ty { /* keep */ } else { ty = Type::Struct(ty_name.clone()); }
                            if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty,name,span:nspan,value,else_bind,else_body,else_span,volatile:false}); }
                            return Ok(Stmt::Let{ty,name,span:nspan,value,volatile:false});
                        }
                        if matches!(self.toks.get(self.i+1).map(|t|&t.tok), Some(Tok::Newline) | Some(Tok::RBrace)) {
                            let (name,nspan)=self.ident()?;
                            if let Type::App(..)=ty { /* keep */ } else { ty = Type::Struct(ty_name.clone()); }
                            return Ok(Stmt::Let{ty,name,span:nspan,value:Expr::Zero(nspan),volatile:false});
                        }
                    }
                }
                // Not a type declaration; restore and let postfix/field handling below run.
                self.i = save;
            } else {
                self.i = save;
            }
        }
        // user-defined type / struct type name: Name var = ...
        if matches!(self.peek(), Tok::Ident(_)) && !matches!(self.peek(), Tok::Ident(s) if s=="true"||s=="false") {
            // could be `ServerConfig cfg = ...` (struct type)
            // but also could be `name = ...` handled below
            // Heuristic: two idents followed by '=' means typed let
            if self.toks.get(self.i+1).map(|t|&t.tok)==Some(&Tok::Assign) {
                let (name,nspan)=self.ident()?; self.expect(Tok::Assign,"`=`")?; let value=self.expr()?;
                if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::LetElse{ty:Type::Struct(word), name, span:nspan, value, else_bind, else_body, else_span, volatile:false}); }
                return Ok(Stmt::Let{ty:Type::Struct(word), name, span:nspan, value, volatile:false});
            }
            if matches!(self.toks.get(self.i+1).map(|t|&t.tok), Some(Tok::Newline) | Some(Tok::RBrace)) {
                let (name,nspan)=self.ident()?; return Ok(Stmt::Let{ty:Type::Struct(word), name, span:nspan, value:Expr::Zero(nspan),volatile:false});
            }
        }
        if let Some(op)=Self::assign_op(self.peek()) { self.next(); let value=self.expr()?; return Ok(Stmt::Assign{name:word,span,op,value}); }
        if *self.peek()==Tok::LParen { self.next(); let mut args=Vec::new(); self.skip_newlines(); if *self.peek()!=Tok::RParen { args.push(self.expr()?); while self.eat(&Tok::Comma){ self.skip_newlines(); args.push(self.expr()?);} } let close=self.expect(Tok::RParen,"`)`")?; let e=Expr::Call{name:word,type_args:Vec::new(),args,span:Span{start:span.start,end:close.span.end}}; if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::CallElse{call:e,else_bind,else_body,else_span}); } return Ok(Stmt::ExprStmt(e)); }
        // could be field assignment like p.port = ... or p->port = ... (parsed as expr target above is better, but we already consumed ident)
        // reconstruct: treat as var then postfix? too late.
        // Handle ident.field / ident->field assignment by backing up not possible.
        // Instead detect dot/arrow here.
        if *self.peek()==Tok::Dot || *self.peek()==Tok::Arrow || *self.peek()==Tok::LBracket {
            let mut e = Expr::Var(word, span);
            loop {
                match self.peek() {
                    Tok::Dot => { self.next(); let (field,fspan)=self.ident()?;
                        let mut type_args = Vec::new();
                        if *self.peek()==Tok::Lt {
                            let save = self.i;
                            if let Some(args_t) = self.try_type_args() {
                                if *self.peek()==Tok::LParen { type_args = args_t; } else { self.i = save; }
                            }
                        }
                        if *self.peek()==Tok::LParen {
                            let base_name = Self::flatten_name(&e);
                            self.next(); let mut args=Vec::new(); self.skip_newlines(); if *self.peek()!=Tok::RParen { args.push(self.expr()?); while self.eat(&Tok::Comma){ self.skip_newlines(); args.push(self.expr()?);} } let close=self.expect(Tok::RParen, "`)`")?;
                            let sp=Span{start:e.span().start,end:close.span.end};
                            if let Some(base)=base_name { e=Expr::Call{name:format!("{}.{}", base, field), type_args, args, span:sp}; } else { e=Expr::Call{name:field, type_args, args, span:sp}; }
                        } else { let sp=Span{start:e.span().start,end:fspan.end}; e=Expr::Field{expr:Box::new(e), field, span:sp}; }
                    }
                    Tok::Arrow => { self.next(); let (field,fspan)=self.ident()?; let sp=Span{start:e.span().start,end:fspan.end}; e=Expr::ArrowField{expr:Box::new(e), field, span:sp}; }
                    Tok::LBracket => { self.next(); let idx=self.expr()?; let end=self.expect(Tok::RBracket, "`]`")?; let sp=Span{start:e.span().start,end:end.span.end}; e=Expr::Index{expr:Box::new(e), index:Box::new(idx), span:sp}; }
                    _ => break,
                }
            }
            if *self.peek()==Tok::LArrow { self.next(); let value=self.expr()?; return Ok(Stmt::Write{target:e, value}); }
            if Self::assign_op(self.peek()).is_some() { self.next(); let value=self.expr()?; return Ok(Stmt::AssignTarget{target:e,value}); }
            if matches!(e, Expr::Call{..}) {
                if let Some((else_bind, else_body, else_span)) = self.parse_else_handler()? { return Ok(Stmt::CallElse{call:e,else_bind,else_body,else_span}); }
                return Ok(Stmt::ExprStmt(e));
            }
            return Err(Diag::new("E010","expected a statement", e.span()));
        }
        Err(Diag::new("E010", "expected a statement", span))
    }

    fn stmt(&mut self)->Result<Stmt,Diag>{
        match self.peek() {
            Tok::Ident(s) if s=="if" => {
                self.next(); let cond=self.expect_paren_cond("if")?; let then_body=self.block()?; let mut else_body=Vec::new();
                if let Tok::Ident(name)=self.peek_past_newlines() { if name=="else" { self.skip_newlines(); self.next(); self.skip_newlines(); if let Tok::Ident(name2)=self.peek() { if name2=="if" { else_body=vec![self.stmt()?]; } else { return Err(Diag::new("E010","expected `{` or `if` after `else`", self.peek_span())); } } else { else_body=self.block()?; } } }
                Ok(Stmt::If{cond,then_body,else_body})
            }
            Tok::Ident(s) if s=="while" => { self.next(); let cond=self.expect_paren_cond("while")?; let body=self.block()?; Ok(Stmt::While{cond,body}) }
            Tok::Ident(s) if s=="for" => self.parse_for(),
            _ => self.simple_stmt(),
        }
    }

    fn parse_for(&mut self)->Result<Stmt,Diag>{
        self.next(); self.expect(Tok::LParen,"`(`")?; self.skip_newlines();
        let init=self.simple_stmt()?;
        self.skip_newlines();
        let cond=self.expr()?;
        self.skip_newlines();
        let step=self.simple_stmt()?;
        self.skip_newlines();
        self.expect(Tok::RParen,"`)`")?;
        let body=self.block()?;
        Ok(Stmt::For{init:Box::new(init), cond, step:Box::new(step), body})
    }

    fn func(&mut self)->Result<Func,Diag>{
        let start=self.peek_span(); let (kw,kw_span)=self.ident()?; if kw!="fn" { return Err(Diag::new("E010","expected `fn`", kw_span)); }
        let (name,_)=self.ident()?;
        let mut type_params=Vec::new();
        if self.eat(&Tok::Lt) {
            if *self.peek()!=Tok::Gt {
                loop {
                    let (p,_)=self.ident()?;
                    if type_params.contains(&p) { return Err(Diag::new("E130", format!("duplicate generic parameter `{}`", p), self.peek_span())); }
                    type_params.push(p);
                    if self.eat(&Tok::Comma) { continue; }
                    break;
                }
            }
            self.expect(Tok::Gt, "`>`")?;
        }
        self.expect(Tok::LParen,"`(`")?; let mut params=Vec::new(); self.skip_newlines();
        if *self.peek()!=Tok::RParen { loop { let ty=self.parse_type()?; let (pname,pspan)=self.ident()?; params.push(Param{ty,name:pname,span:pspan}); if !self.eat(&Tok::Comma){break;} self.skip_newlines(); } }
        self.expect(Tok::RParen,"`)`")?; let ret = if self.eat(&Tok::Arrow) { self.parse_type()? } else { Type::Void };
        let body=self.block()?; let end=self.toks[self.i.saturating_sub(1)].span;
        Ok(Func{name,type_params,params,ret,body,span:Span{start:start.start,end:end.end}, no_mangle:false, section:None})
    }

    fn parse_extern(&mut self)->Result<Vec<ExternFunc>,Diag>{
        let (kw,kw_span)=self.ident()?; if kw!="extern" { return Err(Diag::new("E010","expected `extern`", kw_span)); }
        // expect "C"
        let abi_tok=self.next();
        match &abi_tok.tok { Tok::Str(parts) => { let mut s=String::new(); for p in parts { if let crate::lexer::Part::Lit(x)=p { s.push_str(x); } } if s!="C" { return Err(Diag::new("E010","only extern \\\"C\\\" is supported", abi_tok.span)); } }, _ => return Err(Diag::new("E010","expected ABI string like \\\"C\\\"", abi_tok.span)) }
        self.expect(Tok::LBrace,"`{`")?;
        let mut out=Vec::new();
        loop {
            self.skip_newlines();
            if *self.peek()==Tok::RBrace { break; }
            let start=self.peek_span();
            let (fw,fw_span)=self.ident()?; if fw!="fn" { return Err(Diag::new("E010","expected `fn` in extern block", fw_span)); }
            let (name,_)=self.ident()?; self.expect(Tok::LParen,"`(`")?;
            let mut params=Vec::new(); self.skip_newlines();
            if *self.peek()!=Tok::RParen { loop { let ty=self.parse_type()?; let (pname,pspan)=self.ident()?; params.push(Param{ty,name:pname,span:pspan}); if !self.eat(&Tok::Comma){break;} self.skip_newlines(); } }
            self.expect(Tok::RParen,"`)`")?;
            let ret = if self.eat(&Tok::Arrow) { self.parse_type()? } else { Type::Void };
            let end=self.toks[self.i.saturating_sub(1)].span;
            out.push(ExternFunc{name,params,ret,span:Span{start:start.start,end:end.end}});
            if !matches!(self.peek(), Tok::Newline|Tok::RBrace) { /* allow */ }
            self.skip_newlines();
        }
        self.expect(Tok::RBrace,"`}`")?;
        Ok(out)
    }

    fn skip_attribute(&mut self)->Result<bool,Diag>{
        if *self.peek()==Tok::Hash {
            self.next(); self.expect(Tok::LBracket,"`[`")?; let mut depth=1;
            while depth>0 { match self.peek() { Tok::LBracket=>{depth+=1; self.next();} Tok::RBracket=>{depth-=1; self.next();} Tok::Eof=>return Err(Diag::new("E010","expected `]`", self.peek_span())), _=>{self.next();} } }
            self.skip_newlines(); return Ok(true);
        }
        Ok(false)
    }
}

pub fn parse(toks: Vec<Token>) -> Result<Program, Diag> {
    let mut p=Parser{toks,i:0}; let mut funcs=Vec::new(); let mut structs=Vec::new(); let mut externs=Vec::new(); let mut uses=Vec::new(); let mut enums=Vec::new();
    p.skip_newlines();
    while *p.peek()!=Tok::Eof {
        if *p.peek()==Tok::Hash {
            if p.toks.get(p.i+1).map(|t|&t.tok)==Some(&Tok::LBracket) {
                let mut packed=false;
                let mut no_mangle=false;
                let mut section=None::<String>;
                while *p.peek()==Tok::Hash {
                    let mut j=p.i+2; let mut inner=Vec::new(); let mut strval=None::<String>;
                    while j<p.toks.len() {
                        if p.toks[j].tok==Tok::RBracket {break;}
                        match &p.toks[j].tok {
                            Tok::Ident(s)=> inner.push(s.clone()),
                            Tok::Str(parts)=>{ let mut ss=String::new(); for part in parts { if let crate::lexer::Part::Lit(x)=part { ss.push_str(x); } } strval=Some(ss); }
                            _=>{}
                        }
                        j+=1;
                    }
                    if inner.iter().any(|s| s=="packed") { packed=true; }
                    if inner.iter().any(|s| s=="no_mangle") { no_mangle=true; }
                    if inner.iter().any(|s| s=="section") { section=strval; }
                    p.skip_attribute()?;
                }
                match p.peek() {
                    Tok::Ident(s) if s=="struct" => { structs.push(p.parse_struct_with_packed(packed)?); }
                    Tok::Ident(s) if s=="fn" => { let mut f=p.func()?; f.no_mangle=no_mangle; f.section=section; funcs.push(f); }
                    _ => return Err(Diag::new("E010","expected `struct` or `fn` after attribute", p.peek_span())) }
                p.skip_newlines(); continue;
            } else {
                // #using / #from
                let use_start = p.peek_span().start;
                p.next(); // #
                let (dir,_) = p.ident()?;
                if dir == "using" {
                    // #using <name> or #using "path" [as alias]
                    let mut path = String::new();
                    if *p.peek()==Tok::Lt {
                        p.next();
                        while *p.peek()!=Tok::Gt && *p.peek()!=Tok::Newline && *p.peek()!=Tok::Eof {
                            match p.next().tok { Tok::Ident(s)=>{ if !path.is_empty() && !path.ends_with('/') {path.push('/');} path.push_str(&s); }, Tok::Slash=>{ if !path.ends_with('/') { path.push('/'); } }, Tok::Dot=>path.push('.'), Tok::Minus=>path.push('-'), Tok::Int(n)=>{ if !path.is_empty(){path.push('/');} path.push_str(&n.to_string()); }, _=>{} }
                        }
                        if *p.peek()==Tok::Gt { p.next(); }
                    } else if let Tok::Str(parts)=p.peek().clone() {
                        p.next();
                        for part in parts { if let crate::lexer::Part::Lit(s)=part { path.push_str(&s); } }
                    } else {
                        return Err(Diag::new("E010","expected module path after #using", p.peek_span()));
                    }
                    let mut alias = None;
                    if let Tok::Ident(s)=p.peek().clone() { if s=="as" { p.next(); let (a,_)=p.ident()?; alias = Some(a); } }
                    let use_end = p.toks[p.i.saturating_sub(1)].span.end;
                    uses.push(UseDecl{ path, alias, items: Vec::new(), span: Span{start:use_start,end:use_end} });
                } else if dir == "from" {
                    // #from <path> using { name, name as alias }
                    let mut path = String::new();
                    if *p.peek()==Tok::Lt {
                        p.next();
                        while *p.peek()!=Tok::Gt && *p.peek()!=Tok::Newline && *p.peek()!=Tok::Eof {
                            match p.next().tok { Tok::Ident(s)=>{ if !path.is_empty() && !path.ends_with('/') {path.push('/');} path.push_str(&s); }, Tok::Slash=>{ if !path.ends_with('/') { path.push('/'); } }, Tok::Dot=>path.push('.'), Tok::Minus=>path.push('-'), Tok::Int(n)=>{ if !path.is_empty(){path.push('/');} path.push_str(&n.to_string()); }, _=>{} }
                        }
                        if *p.peek()==Tok::Gt { p.next(); }
                    } else if let Tok::Str(parts)=p.peek().clone() {
                        p.next();
                        for part in parts { if let crate::lexer::Part::Lit(s)=part { path.push_str(&s); } }
                    } else {
                        return Err(Diag::new("E010","expected module path after #from", p.peek_span()));
                    }
                    // expect 'using'
                    let (kw2, kw2s) = p.ident()?;
                    if kw2 != "using" { return Err(Diag::new("E010","expected `using` after #from path", kw2s)); }
                    p.expect(Tok::LBrace, "`{`")?;
                    let mut items: Vec<(String, Option<String>)> = Vec::new();
                    loop {
                        p.skip_newlines();
                        if *p.peek()==Tok::RBrace { break; }
                        let (name, _) = p.ident()?;
                        let mut alias = None;
                        if let Tok::Ident(s)=p.peek().clone() { if s=="as" { p.next(); let (a,_)=p.ident()?; alias = Some(a); } }
                        items.push((name, alias));
                        if !p.eat(&Tok::Comma) { p.skip_newlines(); break; }
                        p.skip_newlines();
                    }
                    p.expect(Tok::RBrace, "`}`")?;
                    let use_end = p.toks[p.i.saturating_sub(1)].span.end;
                    uses.push(UseDecl{ path, alias: None, items, span: Span{start:use_start,end:use_end} });
                } else {
                    while *p.peek()!=Tok::Newline && *p.peek()!=Tok::Eof { p.next(); }
                }
                p.skip_newlines(); continue;
            }
        }
        match p.peek() {
            Tok::Ident(s) if s=="fn" => { funcs.push(p.func()?); }
            Tok::Ident(s) if s=="struct" => { structs.push(p.parse_struct_with_packed(false)?); }
            Tok::Ident(s) if s=="enum" => { enums.push(p.parse_enum()?); }
            Tok::Ident(s) if s=="extern" => { externs.extend(p.parse_extern()?); }
            _ => return Err(Diag::new("E010", format!("expected `fn`, `struct`, `enum`, `extern`, or directive (got {:?})", p.peek()), p.peek_span())),
        }
        p.skip_newlines();
    }
    if funcs.is_empty() && structs.is_empty() && externs.is_empty() && enums.is_empty() { return Err(Diag::new("E010","expected a function, struct, enum, or extern block", p.peek_span())); }
    Ok(Program{funcs,structs,externs,uses,enums})
}

impl Parser {
    fn parse_enum(&mut self) -> Result<EnumDef,Diag> {
        let start=self.peek_span(); let (kw,kw_span)=self.ident()?; if kw!="enum" { return Err(Diag::new("E010","expected `enum`", kw_span)); }
        let (name,_)=self.ident()?;
        self.expect(Tok::LBrace,"`{`")?;
        let mut variants=Vec::new(); let mut next_val:i64 = 0;
        loop {
            self.skip_newlines();
            if *self.peek()==Tok::RBrace { break; }
            let (vname,vspan)=self.ident()?;
            let mut value = next_val;
            let mut payload = None;
            if self.eat(&Tok::LParen) {
                let ty = self.parse_type()?;
                self.expect(Tok::RParen, "`)`")?;
                payload = Some(ty);
            } else if self.eat(&Tok::Assign) {
                let t=self.next();
                match t.tok {
                    Tok::Int(n)=> value = n as i64,
                    Tok::Minus => {
                        let t2=self.next();
                        match t2.tok { Tok::Int(n)=> value = -(n as i64), _=>return Err(Diag::new("E010","expected integer enum value", t2.span)) }
                    }
                    _=> return Err(Diag::new("E010","expected integer enum value", t.span))
                }
            }
            variants.push(EnumVariant{name:vname,value,payload,span:vspan});
            next_val = value + 1;
            if !self.eat(&Tok::Comma) { /* allow newline */ }
            self.skip_newlines();
            if *self.peek()==Tok::RBrace { break; }
        }
        self.expect(Tok::RBrace,"`}`")?; let end=self.toks[self.i.saturating_sub(1)].span;
        if variants.is_empty() { return Err(Diag::new("E010", format!("enum `{}` must have at least one variant", name), Span{start:start.start,end:end.end})); }
        Ok(EnumDef{name,variants,span:Span{start:start.start,end:end.end}})
    }

    fn parse_struct_with_packed(&mut self, packed: bool) -> Result<StructDef,Diag> {
        let start=self.peek_span(); let (kw,kw_span)=self.ident()?; if kw!="struct" { return Err(Diag::new("E010","expected `struct`", kw_span)); }
        let (name,_)=self.ident()?;
        let mut type_params=Vec::new();
        if self.eat(&Tok::Lt) {
            if *self.peek()!=Tok::Gt {
                loop {
                    let (p,_)=self.ident()?;
                    if type_params.contains(&p) { return Err(Diag::new("E130", format!("duplicate generic parameter `{}`", p), self.peek_span())); }
                    type_params.push(p);
                    if self.eat(&Tok::Comma) { continue; }
                    break;
                }
            }
            self.expect(Tok::Gt, "`>`")?;
        }
        self.expect(Tok::LBrace,"`{`")?; let mut fields=Vec::new();
        loop { self.skip_newlines(); if *self.peek()==Tok::RBrace { break; } let ty=self.parse_type()?; let (fname,fspan)=self.ident()?; fields.push(Field{ty,name:fname,span:fspan}); if !matches!(self.peek(), Tok::Newline|Tok::RBrace) { return Err(Diag::new("E015","expected a new line", self.peek_span())); } self.skip_newlines(); }
        self.expect(Tok::RBrace,"`}`")?; let end=self.toks[self.i.saturating_sub(1)].span;
        Ok(StructDef{name,type_params,fields,packed,span:Span{start:start.start,end:end.end}})
    }
}
