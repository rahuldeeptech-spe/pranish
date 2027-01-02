use crate::diag::Span;
pub type Id = usize;

#[derive(Clone, Debug)]
pub struct Ident {
    pub name: String,
    pub span: Span,
    pub id: Id,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Read,
    Mut,
    Take,
}
#[derive(Clone, Debug)]
pub enum TyExpr {
    Name(String, Span),
    List(Box<TyExpr>),
    Array(Box<TyExpr>, i128, Span),
    Map(Box<TyExpr>, Box<TyExpr>, Span),
    Opt(Box<TyExpr>),
    Of(String, Vec<TyExpr>, Span),
    Tuple(Vec<TyExpr>),
    Fn(Vec<TyExpr>, Option<Box<TyExpr>>),
}
#[derive(Clone, Debug)]
pub struct Expr {
    pub id: Id,
    pub span: Span,
    pub kind: EK,
}
#[derive(Clone, Debug)]
pub enum Part {
    Text(String),
    Expr(Expr),
}
#[derive(Clone, Debug)]
pub struct Arg {
    pub mode: Mode,
    pub expr: Expr,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsmKind {
    In,
    Out,
    InOut,
    Clobber,
}
#[derive(Clone, Debug)]
pub struct AsmOp {
    pub kind: AsmKind,
    pub reg: Expr,
    pub expr: Option<Expr>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub enum EK {
    Int(u64),
    Float(f64),
    Str(Vec<Part>),
    Bool(bool),
    Name(String),
    List(Vec<Expr>),
    Repeat(Box<Expr>, Box<Expr>),
    MapOf(Vec<(Expr, Expr)>),
    Sql(Vec<Part>),
    Html(Vec<Part>),
    Struct(Ident, Vec<(Ident, Expr)>),
    Tuple(Vec<Expr>),
    Variant(Option<Ident>, Ident, Option<Vec<Arg>>),
    Static(Ident, Ident),
    Call(Box<Expr>, Vec<Arg>),
    TyCall(Box<Expr>, Vec<TyExpr>, Vec<Arg>),
    Asm(Box<Expr>, Vec<AsmOp>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, Ident),
    Try(Box<Expr>),
    Neg(Box<Expr>),
    BitNot(Box<Expr>),
    Not(Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Coalesce(Box<Expr>, Box<Expr>),
    Range(Box<Expr>, Box<Expr>),
    Cast(Box<Expr>, String),
    Match(Box<Expr>, Vec<Arm>),
    Lambda(Vec<(Ident, Option<TyExpr>)>, Option<TyExpr>, Box<ArmBody>),
    Comptime(Box<ArmBody>),
    Spawn(Box<Expr>),
    With(Box<Expr>, Ident, Box<ArmBody>),
    Bad,
}
#[derive(Clone, Debug)]
pub struct Arm {
    pub pats: Vec<Pat>,
    pub guard: Option<Expr>,
    pub body: ArmBody,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub enum ArmBody {
    Expr(Expr),
    Block(Block),
}
#[derive(Clone, Debug)]
pub struct Pat {
    pub span: Span,
    pub kind: PK,
}
#[derive(Clone, Debug)]
pub enum PK {
    Any,
    Bind(Ident),
    Int(i128),
    Range(i128, i128),
    Str(String),
    Bool(bool),
    Then,
    Variant(Option<Ident>, Ident, Vec<Pat>),
}
#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Stmt {
    pub span: Span,
    pub kind: SK,
}
#[derive(Clone, Debug)]
pub enum Handler {
    Catch(Ident, Block),
    Else(Block),
}
#[derive(Clone, Debug)]
pub enum Target {
    One(Ident),
    Tuple(Vec<Target>, Span),
}
impl Target {
    pub fn span(&self) -> Span {
        match self {
            Target::One(n) => n.span,
            Target::Tuple(_, s) => *s,
        }
    }
}
#[derive(Clone, Debug)]
pub enum SK {
    Let { mutable: bool, target: Target, ty: Option<TyExpr>, value: Expr, handler: Option<Handler> },
    Assign(Expr, Option<&'static str>, Expr),
    Expr(Expr),
    Return(Option<Expr>),
    Fail(Expr),
    Break,
    Continue,
    If(Expr, Block, Option<Box<Stmt>>),
    Block(Block),
    While(Expr, Block),
    For(Ident, Option<Ident>, Expr, Block),
    Assert(Expr, Option<Pat>),
    Unsafe(Block),
    Scope(Block),
    Arena(Ident, Block),
    Defer(Block),
    Try(Expr, Ident, Block),
}
#[derive(Clone, Debug)]
pub struct Param {
    pub mode: Mode,
    pub name: Ident,
    pub ty: Option<TyExpr>,
}
#[derive(Clone, Debug)]
pub enum Fails {
    No,
    Any(Span),
    Set(Vec<TyExpr>),
}
#[derive(Clone, Debug)]
pub struct Generic {
    pub name: Ident,
    pub bounds: Vec<Ident>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttrKind {
    Packed,
    Bitfield,
    Align(u64),
    Section(String),
    Interrupt,
    NoMangle,
}
#[derive(Clone, Debug)]
pub struct Attr {
    pub kind: AttrKind,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Func {
    pub name: Ident,
    pub owner: Option<Ident>,
    pub owner_args: Vec<Ident>,
    pub generics: Vec<Generic>,
    pub params: Vec<Param>,
    pub ret: Option<TyExpr>,
    pub fails: Fails,
    pub needs: Option<Vec<Ident>>,
    pub body: Block,
    pub c: bool,
    pub is_const: bool,
    pub attrs: Vec<Attr>,
}
#[derive(Clone, Debug)]
pub enum Item {
    Import(String, Option<Ident>, Span),
    Const(Ident, TyExpr, Expr, Vec<Attr>),
    Alias(Ident, TyExpr),
    Struct(Ident, Vec<Generic>, Vec<(Ident, TyExpr)>, Vec<Attr>),
    Enum(Ident, Vec<Generic>, Vec<(Ident, Vec<TyExpr>)>),
    Interface(Ident, Vec<Ident>, Vec<Func>),
    Impl(Ident, Ident, Vec<Ident>, Vec<(Ident, TyExpr)>),
    Fn(Func),
    Test(String, Block),
    Extern(Vec<(&'static str, String, Span)>),
}

#[derive(Clone, Debug)]
pub enum Link {
    Builtin(String),
    Module(usize),
    Type(usize, String),
}
#[derive(Default)]
pub struct Unit {
    pub items: Vec<Item>,
    pub base: usize,
    pub std: bool,
    pub links: std::collections::HashMap<String, Link>,
}
