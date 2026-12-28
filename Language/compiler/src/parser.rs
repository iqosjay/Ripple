use crate::{ast::*, diagnostic::Token, Result};

pub fn parse(schema: &mut Schema, tokens: &[Token]) -> Result<()> {
    let mut p = Parser { tokens, pos: 0 };
    let name = if p.eat("module") {
        let name = p.ident()?;
        p.expect(";")?;
        name
    } else {
        p.current().renamed("main")
    };
    let mut imports = Vec::new();
    while p.eat("import") {
        imports.push(p.ident()?);
        p.expect(";")?;
    }
    schema.modules.push(Module { name, imports });
    let mut functions = false;
    while !p.next().is_empty() {
        if p.eat("---") {
            functions = if p.eat("functions") {
                true
            } else {
                p.expect("types")?;
                false
            };
            p.expect("---")?;
        } else if p.eat("layer") {
            let at = p.current().clone();
            let value = p.number()?;
            if value == 0 || schema.layer.is_some() {
                return Err(at.error(16, "expected one positive layer declaration"));
            }
            schema.layer = Some((at, value));
            p.expect(";")?;
        } else if p.eat("enum") {
            schema.definitions.push(p.enumeration()?);
        } else if p.eat("fault") {
            let ty = p.ident()?;
            if schema.fault.is_some() {
                return Err(ty.error(21, "duplicate fault declaration"));
            }
            schema.fault = Some(ty);
            p.expect(";")?;
        } else {
            schema.declarations.push(p.declaration(functions)?);
        }
    }
    Ok(())
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}
impl Parser<'_> {
    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }
    fn next(&self) -> &str {
        &self.current().text
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.next() != s {
            return false;
        }
        self.pos += 1;
        true
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self
                .current()
                .error(2, format!("expected '{s}', found '{}'", self.next())))
        }
    }
    fn ident(&mut self) -> Result<Token> {
        let name = self.current().clone();
        if !name.text.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Err(name.error(3, "expected an identifier"));
        }
        self.pos += 1;
        Ok(name)
    }
    fn number(&mut self) -> Result<u32> {
        let value = self.current();
        let n = value
            .text
            .parse::<i32>()
            .map_err(|_| value.error(4, "expected an unsigned 31-bit integer"))?;
        self.pos += 1;
        Ok(n as u32)
    }
    fn enumeration(&mut self) -> Result<Definition> {
        let name = self.ident()?;
        self.expect("{")?;
        let mut members = vec![];
        while !self.eat("}") {
            let key = self.ident()?;
            self.expect("=")?;
            let tag = self.number()?;
            members.push(Member {
                name: key.clone(),
                ty: Ty::simple(key.renamed("i32")),
                tag,
                boxed: false,
            });
            self.eat(",");
        }
        self.expect(";")?;
        Ok(Definition {
            name,
            kind: Kind::Enum,
            members,
            layouts: vec![],
        })
    }
    fn declaration(&mut self, function: bool) -> Result<Declaration> {
        let mut recode = false;
        let since = if self.eat("@") {
            recode = self.eat("recode");
            if !recode {
                self.expect("since")?;
            }
            self.expect("(")?;
            let n = self.number()?;
            self.expect(")")?;
            n
        } else {
            1
        };
        let mut name = self.ident()?;
        if self.eat(".") {
            name.text.push('.');
            name.text.push_str(&self.ident()?.text);
        }
        let explicit = if self.eat("#") {
            let id = self.current();
            if id.text.len() != 8 {
                return Err(id.error(4, "expected eight hexadecimal digits"));
            }
            let value = u32::from_str_radix(&id.text, 16)
                .map_err(|_| id.error(4, "invalid constructor ID"))?;
            self.pos += 1;
            Some(value)
        } else {
            None
        };
        let mut parts = vec![name.text.clone()];
        let mut params = vec![];
        let mut flags = false;
        while !self.eat("=") {
            let named = self.tokens.get(self.pos + 1).is_some_and(|t| t.text == ":");
            let key = if named {
                let key = self.ident()?;
                self.expect(":")?;
                if self.eat("#") {
                    if key.text != "flags" || flags || !params.is_empty() {
                        return Err(key.error(17, "flags:# must appear once before all fields"));
                    }
                    flags = true;
                    parts.push("flags:#".into());
                    continue;
                }
                key
            } else {
                self.current().renamed(format!("arg{}", params.len()))
            };
            let mut part = if named {
                format!("{}:", key.text)
            } else {
                String::new()
            };
            let optional = self.eat("flags");
            let tag = if optional {
                self.expect(".")?;
                let n = self.number()?;
                if !flags || n >= 32 {
                    return Err(key.error(17, "expected flags:# and a bit from 0 to 31"));
                }
                self.expect("?")?;
                part.push_str(&format!("flags.{n}?"));
                n
            } else {
                0
            };
            let list = self.eat("Vector");
            if list {
                self.expect("<")?;
                part.push_str("Vector ");
            }
            let boxed = self.eat("box");
            if boxed {
                self.expect("<")?;
            }
            let raw = self.ident()?;
            if boxed {
                self.expect(">")?;
            }
            if list {
                self.expect(">")?;
            }
            let encoding = match raw.text.as_str() {
                "varuint" => Encoding::VarUint,
                "varulong" => Encoding::VarUlong,
                "true" if optional && named => Encoding::Flag,
                "true" => return Err(raw.error(17, "true requires a named flags.n?true field")),
                _ => Encoding::Standard,
            };
            if encoding != Encoding::Standard && (list || boxed) {
                return Err(raw.error(11, "compact encodings require scalar fields"));
            }
            let ty = match raw.text.as_str() {
                "int" => "i32",
                "long" => "i64",
                "uint" | "varuint" => "u32",
                "ulong" | "varulong" => "u64",
                "Bool" | "true" => "bool",
                "i32" | "i64" | "u32" | "u64" | "bool" => {
                    return Err(raw.error(11, "use int, long, uint, ulong or Bool"))
                }
                _ => raw.text.as_str(),
            };
            // Storage decisions such as Rust Box<T> do not change the wire signature.
            part.push_str(if raw.text == "bytes" {
                "string"
            } else {
                &raw.text
            });
            parts.push(part);
            params.push(Member {
                name: key,
                ty: Ty {
                    name: raw.renamed(ty),
                    encoding,
                    list,
                    boxed,
                    optional: optional && encoding != Encoding::Flag,
                },
                tag,
                boxed: false,
            });
        }
        if flags && !params.iter().any(|p| p.ty.flagged()) {
            return Err(name.error(17, "unused flags:#"));
        }
        let output = self.ident()?;
        self.expect(";")?;
        let signature = format!("{} = {}", parts.join(" "), output.text);
        let id = explicit.unwrap_or_else(|| crc32fast::hash(signature.as_bytes()));
        let layout = Layout {
            name,
            id,
            signature,
            since,
            recode,
            fields: params,
        };
        Ok(Declaration {
            layout,
            output,
            function,
        })
    }
}
