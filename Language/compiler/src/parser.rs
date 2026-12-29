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
            let value = p.layer_number()?;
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
            schema.sources.push(p.declaration(functions)?);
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
    fn layer_number(&mut self) -> Result<u32> {
        self.number().map_err(|_| {
            self.current()
                .error(16, "expected an unsigned 31-bit layer")
        })
    }
    fn enumeration(&mut self) -> Result<Definition> {
        let name = self.ident()?;
        self.expect("{")?;
        let mut members = vec![];
        while !self.eat("}") {
            if self.next() == "@" {
                return Err(self
                    .current()
                    .error(16, "enum values cannot have layer annotations"));
            }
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
    fn declaration(&mut self, function: bool) -> Result<SourceDeclaration> {
        let mut recode = false;
        let since = if self.eat("@") {
            recode = self.eat("recode");
            if !recode {
                self.expect("since")?;
            }
            self.expect("(")?;
            let n = self.layer_number()?;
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
        let mut params = vec![];
        let mut flags = None;
        let mut unnamed = false;
        let mut annotated = false;
        while !self.eat("=") {
            let field_since = if self.eat("@") {
                let at = self.tokens[self.pos - 1].clone();
                if !self.eat("since") || recode || explicit.is_some() || unnamed {
                    return Err(at.error(16, format!(
                        "field @since requires named fields and an automatic ID without @recode in '{}'",
                        name.text
                    )));
                }
                self.expect("(")?;
                let layer = self.layer_number()?;
                self.expect(")")?;
                if self.next() == "@" {
                    return Err(self.current().error(
                        16,
                        format!(
                            "multiple annotations on a field of '{}' at layer {layer}",
                            name.text
                        ),
                    ));
                }
                annotated = true;
                Some((at, layer))
            } else {
                None
            };
            let named = self.tokens.get(self.pos + 1).is_some_and(|t| t.text == ":");
            let key = if named {
                let key = self.ident()?;
                self.expect(":")?;
                if self.eat("#") {
                    if field_since.is_some()
                        || key.text != "flags"
                        || flags.is_some()
                        || !params.is_empty()
                    {
                        return Err(key.error(17, "flags:# must appear once before all fields"));
                    }
                    flags = Some(key);
                    continue;
                }
                key
            } else {
                if annotated {
                    return Err(self.current().error(
                        16,
                        format!(
                            "field @since in '{}' requires every parameter to be named",
                            name.text
                        ),
                    ));
                }
                unnamed = true;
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
                if flags.is_none() || n >= 32 {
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
            let member = Member {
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
            };
            params.push(SourceField {
                member,
                signature: part,
                since: field_since,
            });
        }
        if let Some(flags) = flags {
            if !params.iter().any(|p| p.member.ty.flagged()) {
                return Err(flags.error(17, "unused flags:#"));
            }
        }
        if self.next() == "@" {
            return Err(self
                .current()
                .error(16, "result types cannot have layer annotations"));
        }
        let output = self.ident()?;
        self.expect(";")?;
        Ok(SourceDeclaration {
            name,
            explicit,
            since,
            recode,
            fields: params,
            output,
            function,
        })
    }
}
