use crate::{ast::*, diagnostic::Token, Result};
use heck::{ToSnakeCase, ToUpperCamelCase};
use std::collections::{HashMap, HashSet};

fn unique<K: std::hash::Hash + Eq>(
    table: &mut HashMap<K, Token>,
    key: K,
    token: &Token,
    label: &str,
) -> Result<()> {
    if let Some(previous) = table.insert(key, token.clone()) {
        return Err(token.error(
            21,
            format!(
                "duplicate {label} '{}'\n  = first declared at {previous}",
                token.text
            ),
        ));
    }
    Ok(())
}

fn identifier(name: &Token, is_type: bool) -> Result<()> {
    let text = name.text.as_str();
    let canonical = if is_type {
        text.to_upper_camel_case()
    } else {
        text.to_snake_case()
    };
    if text != canonical
        || matches!(
            text,
            "Self"
                | "self"
                | "crate"
                | "super"
                | "Vec"
                | "Box"
                | "Option"
                | "String"
                | "Result"
                | "Some"
                | "None"
                | "Ok"
                | "Err"
                | "Default"
                | "Wire"
                | "Constructor"
                | "Method"
                | "Rpc"
                | "TryFrom"
                | "std"
                | "rl_runtime"
        )
        || text.to_upper_camel_case() == "Self"
    {
        return Err(name.error(10, format!("invalid or reserved identifier '{text}'")));
    }
    Ok(())
}

fn same_value(a: &Member, b: &Member) -> bool {
    a.name.text == b.name.text
        && a.ty.name.text == b.ty.name.text
        && a.ty.optional == b.ty.optional
        && a.ty.list == b.ty.list
        && a.ty.boxed == b.ty.boxed
        && (!a.ty.flagged() || !b.ty.flagged() || a.tag == b.tag)
}

fn same_field(a: &Member, b: &Member) -> bool {
    same_value(a, b) && a.ty.encoding == b.ty.encoding
}

fn layouts(group: &mut [Declaration]) -> Result<Vec<Layout>> {
    group.sort_by_key(|d| d.layout.since);
    if group[0].layout.recode {
        return Err(group[0]
            .layout
            .name
            .error(16, "recode requires an earlier layout"));
    }
    for d in group.iter() {
        let mut bits = HashMap::new();
        for field in d.layout.fields.iter().filter(|m| m.ty.flagged()) {
            unique(&mut bits, field.tag, &field.name, "flag bit").map_err(|reason| {
                format!(
                    "{reason}\n  = bit {} of '{}' at layer {} ({})",
                    field.tag, d.layout.name.text, d.layout.since, d.layout.name
                )
            })?;
        }
    }
    for pair in group.windows(2) {
        let (old, next) = (&pair[0].layout, &pair[1].layout);
        if old.since == next.since {
            return Err(next.name.error(16, "duplicate layout layer"));
        }
        let mut pairs = old.fields.iter().zip(&next.fields);
        if next.recode {
            // Re-encoding must leave the entire application-facing value unchanged.
            if old.fields.len() != next.fields.len()
                || !pairs.clone().all(|(a, b)| same_value(a, b))
                || !pairs.any(|(a, b)| a.ty.encoding != b.ty.encoding)
            {
                return Err(next
                    .name
                    .error(16, "recode must only change field encodings"));
            }
        } else if old.fields.len() >= next.fields.len() || !pairs.all(|(a, b)| same_field(a, b)) {
            return Err(next.name.error(
                16,
                "since may only append fields; use recode for encoding changes",
            ));
        }
    }
    Ok(group.iter().map(|d| d.layout.clone()).collect())
}

// One result type may have several distinct constructors. Successive layouts
// of the same constructor share one Rust representation.
fn lower(schema: &mut Schema, declarations: Vec<Declaration>) -> Result<()> {
    let mut ids = HashMap::new();
    let mut names = HashMap::new();
    let mut functions = std::collections::BTreeMap::<String, Vec<Declaration>>::new();
    let mut families = std::collections::BTreeMap::<String, Vec<Declaration>>::new();
    for decl in declarations {
        let at = &decl.layout.name;
        let id = decl.layout.id;
        if matches!(id, 0 | 0x997275b5 | 0xbc799737 | 0x1cb5c415) {
            return Err(at.error(21, "reserved constructor ID"));
        }
        unique(&mut ids, id, at, "constructor ID").map_err(|reason| {
            format!("{reason}\n  = ID {id:08x} at layer {}", decl.layout.since)
        })?;
        schema.ids.push(decl.layout.clone());
        if !at
            .text
            .split('.')
            .all(|s| s.starts_with(|c: char| c.is_ascii_lowercase()))
        {
            return Err(at.error(10, "constructor names must start in lowercase"));
        }
        if let Some(prev) = names.insert(at.text.clone(), (decl.output.text.clone(), decl.function))
        {
            if prev.0 != decl.output.text || prev.1 != decl.function {
                return Err(at.error(21, "duplicate constructor or function name"));
            }
        }
        if decl.function {
            functions.entry(at.text.clone()).or_default().push(decl);
        } else {
            families
                .entry(decl.output.text.clone())
                .or_default()
                .push(decl);
        }
    }
    for mut group in functions.into_values() {
        let layouts = layouts(&mut group)?;
        let decl = group.pop().unwrap();
        let at = &decl.layout.name;
        let name = at.renamed(at.text.to_snake_case());
        identifier(&name, false)?;
        let input = at.renamed(format!("{}Request", name.text.to_upper_camel_case()));
        let variant = decl
            .output
            .text
            .strip_suffix("Response")
            .unwrap_or(&decl.output.text)
            .to_snake_case();
        schema.calls.push(Rpc {
            name,
            input: input.clone(),
            id: decl.layout.id,
            output: decl.output,
            variant,
        });
        schema.definitions.push(Definition {
            name: input,
            kind: Kind::Struct,
            members: decl.layout.fields,
            layouts,
        });
    }
    for (_, decls) in families {
        let name = decls[0].output.clone();
        let mut variants = std::collections::BTreeMap::<String, Vec<Declaration>>::new();
        for d in decls {
            variants
                .entry(d.layout.name.text.clone())
                .or_default()
                .push(d);
        }
        let multi = variants.len() > 1;
        let mut members = Vec::new();
        for (key, mut group) in variants {
            let layouts = layouts(&mut group)?;
            let mut d = group.pop().unwrap();
            let at = &d.layout.name;
            let variant = at.renamed(key.rsplit('.').next().unwrap().to_snake_case());
            if multi
                && layouts.len() == 1
                && d.layout.fields.len() == 1
                && d.layout.fields[0].name.text == "arg0"
                && d.layout.since == 1
            {
                let param = d.layout.fields.pop().unwrap();
                if param.ty.flagged() {
                    return Err(at.error(17, "optional variant fields require a name"));
                }
                members.push(Member {
                    name: variant,
                    ty: param.ty,
                    tag: d.layout.id,
                    boxed: false,
                });
            } else {
                let record = if multi {
                    at.renamed(format!("Rl{}", key.to_upper_camel_case()))
                } else {
                    name.clone()
                };
                if multi {
                    members.push(Member {
                        name: variant,
                        ty: Ty::simple(record.clone()),
                        tag: d.layout.id,
                        boxed: true,
                    });
                }
                schema.definitions.push(Definition {
                    name: record,
                    kind: Kind::Struct,
                    members: d.layout.fields,
                    layouts,
                });
            }
        }
        if multi {
            schema.definitions.push(Definition {
                name,
                kind: Kind::Choice,
                members,
                layouts: vec![],
            });
        }
    }
    Ok(())
}

fn expand(schema: &mut Schema) -> Result<()> {
    let Some(first) = schema.calls.first() else {
        if let Some(fault) = &schema.fault {
            return Err(fault.error(14, "fault requires RPC declarations"));
        }
        return Ok(());
    };
    let first = first.name.clone();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut returned = HashSet::new();
    let result = |name: Token, ty: &Token| -> Result<Member> {
        let def = schema
            .definitions
            .iter()
            .find(|d| d.name.text == ty.text && d.kind != Kind::Enum)
            .ok_or_else(|| ty.error(11, format!("RPC result '{}' needs a constructor", ty.text)))?;
        let tag = def
            .layouts
            .last()
            .map_or_else(|| def.members[0].tag, |l| l.id);
        Ok(Member {
            name,
            ty: Ty::simple(ty.clone()),
            tag,
            boxed: true,
        })
    };
    if let Some(fault) = &schema.fault {
        outputs.push(result(fault.renamed("error"), fault)?);
    }
    for call in &schema.calls {
        inputs.push(Member {
            name: call.name.clone(),
            ty: Ty::simple(call.input.clone()),
            tag: call.id,
            boxed: true,
        });
        if returned.insert(&call.output.text) {
            outputs.push(result(call.name.renamed(&call.variant), &call.output)?);
        }
    }
    for (kind, members) in [("Request", inputs), ("Response", outputs)] {
        schema.definitions.push(Definition {
            name: first.renamed(kind),
            kind: Kind::Choice,
            members,
            layouts: vec![],
        });
    }
    Ok(())
}

fn check_modules(schema: &Schema) -> Result<()> {
    let mut modules = HashMap::new();
    for module in &schema.modules {
        identifier(&module.name, false)?;
        unique(&mut modules, &module.name.text, &module.name, "module")?;
    }
    for module in &schema.modules {
        let mut imported = HashMap::new();
        for name in &module.imports {
            identifier(name, false)?;
            unique(&mut imported, &name.text, name, "import")?;
            if name.text == module.name.text || !modules.contains_key(&name.text) {
                return Err(name.error(15, format!("invalid import '{}'", name.text)));
            }
        }
    }
    Ok(())
}

pub fn check(schema: &mut Schema, declarations: Vec<Declaration>) -> Result<()> {
    check_modules(schema)?;
    lower(schema, declarations)?;
    let declared = schema.definitions.len();
    expand(schema)?;
    let mut owners = HashMap::new();
    for module in &schema.modules {
        owners.insert(module.name.path.as_str(), module);
    }
    let mut origins = HashMap::new();
    for def in &schema.definitions[..declared] {
        origins.insert(
            def.name.text.as_str(),
            &owners[def.name.path.as_str()].name.text,
        );
    }
    let mut symbols = HashMap::new();
    for def in &schema.definitions {
        identifier(&def.name, true)?;
        unique(&mut symbols, def.name.text.as_str(), &def.name, "type")?;
    }
    for def in &schema.definitions {
        let mut names = HashMap::new();
        let mut ids = HashMap::new();
        if def.kind != Kind::Struct && def.members.is_empty() {
            return Err(def.name.error(12, "empty choice or enum"));
        }
        if def.kind == Kind::Enum && def.members[0].tag != 0 {
            return Err(def.name.error(12, "first enum value must be zero"));
        }
        for member in &def.members {
            identifier(&member.name, false)?;
            let n = &member.name.text;
            let key = if def.kind == Kind::Struct {
                n.clone()
            } else {
                n.to_upper_camel_case()
            };
            unique(&mut names, key, &member.name, "member")?;
            if def.kind != Kind::Struct {
                unique(&mut ids, member.tag, &member.name, "discriminant")?;
            }
            let ty = &member.ty.name;
            if !symbols.contains_key(ty.text.as_str()) && !PRIMITIVES.contains(&ty.text.as_str()) {
                return Err(ty.error(11, format!("unknown type '{}'", ty.text)));
            }
            // Lowered RPC and event branches retain the source location of their declared type.
            if let Some(&origin) = origins.get(ty.text.as_str()) {
                let from = owners[ty.path.as_str()];
                if origin != &from.name.text && !from.imports.iter().any(|i| &i.text == origin) {
                    return Err(ty.error(15, format!("add 'import {origin}' to use '{}'", ty.text)));
                }
            }
        }
    }
    let defs: HashMap<_, _> = schema
        .definitions
        .iter()
        .map(|d| (d.name.text.as_str(), d))
        .collect();
    let mut done = HashMap::new();
    for def in &schema.definitions {
        visit(def, &defs, &mut HashSet::new(), &mut done)?;
    }
    crate::layers::check(schema, &defs, declared)
}

// RL 1 only permits finite, acyclic types. Bound the stack before generating decoders.
fn visit<'a>(
    def: &'a Definition,
    defs: &HashMap<&str, &'a Definition>,
    visiting: &mut HashSet<&'a str>,
    done: &mut HashMap<&'a str, usize>,
) -> Result<usize> {
    let name = def.name.text.as_str();
    if let Some(depth) = done.get(name) {
        return Ok(*depth);
    }
    if !visiting.insert(name) {
        return Err(def.name.error(13, format!("cyclic reference to {name}")));
    }
    if visiting.len() > 32 {
        return Err(def.name.error(13, "type nesting exceeds 32"));
    }
    let mut depth = 1;
    for member in &def.members {
        if let Some(child) = defs.get(member.ty.name.text.as_str()) {
            depth = depth.max(1 + visit(child, defs, visiting, done)?);
        }
    }
    if depth > 32 {
        return Err(def.name.error(13, "type nesting exceeds 32"));
    }
    visiting.remove(name);
    done.insert(name, depth);
    Ok(depth)
}
