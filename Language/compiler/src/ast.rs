use crate::diagnostic::Token;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Struct,
    Enum,
    Choice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Standard,
    VarUint,
    VarUlong,
    Flag,
}

#[derive(Clone, Debug)]
pub struct Ty {
    pub name: Token,
    pub encoding: Encoding,
    pub optional: bool,
    pub list: bool,
    pub boxed: bool,
}

impl Ty {
    pub fn simple(name: Token) -> Self {
        Self {
            name,
            encoding: Encoding::Standard,
            optional: false,
            list: false,
            boxed: false,
        }
    }

    pub fn flagged(&self) -> bool {
        self.optional || self.encoding == Encoding::Flag
    }
}

#[derive(Clone, Debug)]
pub struct Member {
    pub name: Token,
    pub ty: Ty,
    pub tag: u32,
    pub boxed: bool,
}

#[derive(Debug)]
pub struct Definition {
    pub name: Token,
    pub kind: Kind,
    pub members: Vec<Member>,
    pub layouts: Vec<Layout>,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub name: Token,
    pub id: u32,
    pub signature: String,
    pub since: u32,
    pub recode: bool,
    pub fields: Vec<Member>,
}

// Keep source spelling until every module (including the layer declaration) is loaded.
#[derive(Debug)]
pub struct SourceField {
    pub member: Member,
    pub signature: String,
    pub since: Option<(Token, u32)>,
}

#[derive(Debug)]
pub struct SourceDeclaration {
    pub name: Token,
    pub since: u32,
    pub recode: bool,
    pub explicit: Option<u32>,
    pub fields: Vec<SourceField>,
    pub output: Token,
    pub function: bool,
}

#[derive(Debug)]
pub struct Declaration {
    pub layout: Layout,
    pub output: Token,
    pub function: bool,
}

#[derive(Debug)]
pub struct Rpc {
    pub id: u32,
    pub name: Token,
    pub input: Token,
    pub output: Token,
    pub variant: String,
}

#[derive(Default, Debug)]
pub struct Schema {
    pub definitions: Vec<Definition>,
    pub calls: Vec<Rpc>,
    pub sources: Vec<SourceDeclaration>,
    pub ids: Vec<Layout>,
    pub fault: Option<Token>,
    pub layer: Option<(Token, u32)>,
    pub modules: Vec<Module>,
}

#[derive(Debug)]
pub struct Module {
    pub name: Token,
    pub imports: Vec<Token>,
}

pub const PRIMITIVES: &[&str] = &["bool", "i32", "i64", "u32", "u64", "string", "bytes"];
