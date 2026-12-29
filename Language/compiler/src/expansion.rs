use crate::{ast::*, diagnostic::Token, Result};
use std::collections::BTreeMap;
use std::fmt::Write;

impl SourceDeclaration {
    fn validate(&self, max: u32) -> Result<()> {
        let name = &self.name.text;
        if !(1..=max).contains(&self.since) {
            return Err(self.name.error(
                16,
                format!("'{name}' starts at layer {}, outside 1..={max}", self.since),
            ));
        }
        let mut previous = self.since;
        for field in &self.fields {
            let (at, start) = field
                .since
                .as_ref()
                .map_or((&field.member.name, self.since), |(at, n)| (at, *n));
            if !(previous..=max).contains(&start) {
                return Err(at.error(
                    16,
                    format!(
                        "field '{name}.{}' starts at layer {start}, expected {previous}..={max}",
                        field.member.name.text
                    ),
                ));
            }
            previous = start;
        }
        Ok(())
    }

    fn end(&self) -> u32 {
        self.fields
            .last()
            .and_then(|f| f.since.as_ref())
            .map_or(self.since, |(_, n)| *n)
    }

    fn layout(&self, since: u32, at: &Token, fields: &[SourceField]) -> Declaration {
        let mut signature = self.name.text.clone();
        // The first flagged field introduces the header, even when no value is set.
        if fields.iter().any(|f| f.member.ty.flagged()) {
            signature.push_str(" flags:#");
        }
        for field in fields {
            signature.push(' ');
            signature.push_str(&field.signature);
        }
        write!(signature, " = {}", self.output.text).unwrap();
        let id = self
            .explicit
            .unwrap_or_else(|| crc32fast::hash(signature.as_bytes()));
        Declaration {
            layout: Layout {
                name: at.renamed(&self.name.text),
                since,
                recode: self.recode,
                signature,
                id,
                fields: fields.iter().map(|f| f.member.clone()).collect(),
            },
            output: self.output.clone(),
            function: self.function,
        }
    }
}

// An intervening complete declaration could silently promote fields to an earlier
// layer if the checker only compared consecutive layouts after expansion.
fn check_intervals(sources: &[SourceDeclaration], max: u32) -> Result<()> {
    let mut groups = BTreeMap::new();
    for decl in sources {
        decl.validate(max)?;
        let key = (&decl.name.text, decl.function, &decl.output.text);
        groups.entry(key).or_insert_with(Vec::new).push(decl);
    }
    for mut group in groups.into_values() {
        if !group
            .iter()
            .any(|d| d.fields.iter().any(|f| f.since.is_some()))
        {
            continue;
        }
        group.sort_by_key(|d| d.since);
        for pair in group.windows(2) {
            let (previous, next) = (pair[0], pair[1]);
            if previous.end() >= next.since {
                let mut reason = format!(
                    "'{}' at layer {} overlaps layers {}..={} declared at {}",
                    next.name.text,
                    next.since,
                    previous.since,
                    previous.end(),
                    previous.name
                );
                if let Some((field, at, start)) = previous.fields.iter().find_map(|f| {
                    let (at, n) = f.since.as_ref()?;
                    (*n >= next.since).then_some((&f.member.name.text, at, n))
                }) {
                    write!(
                        reason,
                        "\n  = field '{field}' starts at layer {start} at {at}"
                    )
                    .unwrap();
                }
                return Err(next.name.error(16, reason));
            }
        }
    }
    Ok(())
}

pub fn expand(sources: Vec<SourceDeclaration>, max: u32) -> Result<Vec<Declaration>> {
    check_intervals(&sources, max)?;
    let mut result = Vec::with_capacity(sources.len());
    for decl in sources {
        let mut layer = decl.since;
        let mut origin = &decl.name;
        for (index, field) in decl.fields.iter().enumerate() {
            if let Some((at, next)) = &field.since {
                if *next > layer {
                    result.push(decl.layout(layer, origin, &decl.fields[..index]));
                    layer = *next;
                    origin = at;
                }
            }
        }
        result.push(decl.layout(layer, origin, &decl.fields));
    }
    Ok(result)
}
