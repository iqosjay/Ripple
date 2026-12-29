//! The same compiler powers rlc and Cargo builds. No generated files live in the source tree.
mod ast;
mod checker;
mod diagnostic;
mod expansion;
mod generator;
mod layers;
mod lexer;
mod parser;
use std::{collections::BTreeSet, fs, path::Path};

type Result<T> = std::result::Result<T, String>;

pub struct Program(ast::Schema);

impl Program {
    pub fn compile(sources: &[(&str, &str)]) -> Result<Self> {
        let mut schema = ast::Schema::default();
        for &(name, source) in sources {
            parser::parse(&mut schema, &lexer::lex(name, source)?)?;
        }
        Self::finish(schema)
    }

    pub fn load(path: &Path) -> Result<Self> {
        let mut pending = BTreeSet::new();
        let mut loaded = BTreeSet::new();
        if path.is_dir() {
            for item in fs::read_dir(path).map_err(|e| e.to_string())? {
                let p = item.map_err(|e| e.to_string())?.path();
                if p.extension().is_some_and(|s| s == "rl") && p.is_file() {
                    pending.insert(p);
                }
            }
        } else {
            pending.insert(path.to_owned());
        }
        let mut schema = ast::Schema::default();
        while let Some(file) = pending.pop_first() {
            let name = file.display().to_string();
            let source = fs::read_to_string(&file).map_err(|e| format!("{name}: {e}"))?;
            parser::parse(&mut schema, &lexer::lex(&name, &source)?)?;
            let module = schema.modules.last().expect("parsed module");
            loaded.insert(file.clone());
            for import in &module.imports {
                // Import syntax accepts identifiers only. Each resolves to a sibling file.
                let other = file.with_file_name(format!("{}.rl", import.text));
                if !other.is_file() {
                    return Err(
                        import.error(15, format!("missing module file '{}.rl'", import.text))
                    );
                }
                if !loaded.contains(&other) {
                    pending.insert(other);
                }
            }
        }
        Self::finish(schema)
    }

    fn finish(mut schema: ast::Schema) -> Result<Self> {
        if schema.modules.is_empty() {
            return Err("error[RL0001] no RL input files".into());
        }
        // Keep declaration order within a file. Input and import order never change the output.
        schema.modules.sort_by(|a, b| a.name.text.cmp(&b.name.text));
        schema
            .definitions
            .sort_by(|a, b| a.name.path.cmp(&b.name.path));
        schema.sources.sort_by(|a, b| a.name.path.cmp(&b.name.path));
        let max = schema.layer.as_ref().map_or(1, |(_, n)| *n);
        let declarations = expansion::expand(std::mem::take(&mut schema.sources), max)?;
        checker::check(&mut schema, declarations)?;
        Ok(Self(schema))
    }

    pub fn rust(&self) -> String {
        generator::rust(&self.0)
    }
    pub fn ids(&self) -> String {
        let mut result = String::new();
        for l in &self.0.ids {
            result.push_str(&format!(
                "{}#{:08x}  layer {}\n",
                l.name.text, l.id, l.since
            ));
        }
        result
    }
    pub fn schema(&self) -> String {
        generator::schema(&self.0)
    }
}
