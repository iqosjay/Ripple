use crate::{ast::*, diagnostic::Token, Result};
use std::collections::{BTreeSet, HashMap, HashSet};

type Definitions<'a> = HashMap<&'a str, &'a Definition>;

fn check_defaults(records: &[Definition], defs: &Definitions<'_>) -> Result<()> {
    for record in records {
        for pair in record.layouts.windows(2) {
            let layout = &pair[1];
            for member in &layout.fields[pair[0].fields.len()..] {
                let ty = &member.ty;
                // A choice's Rust default may be a branch introduced in a later layer.
                if !ty.optional
                    && !ty.list
                    && defs
                        .get(ty.name.text.as_str())
                        .is_some_and(|d| d.kind != Kind::Enum)
                {
                    return Err(member.name.error(
                        16,
                        format!(
                            "appended object '{}.{}' must be optional at layer {} ({})",
                            layout.name.text, member.name.text, layout.since, layout.name
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

struct Availability<'a> {
    defs: &'a Definitions<'a>,
    layer: u32,
    has_rpcs: bool,
    active_rpc: bool,
    checked: HashSet<&'a str>,
    path: Vec<&'a str>,
}

impl<'a> Availability<'a> {
    fn layout(&self, record: &'a Definition) -> Option<&'a Layout> {
        record.layouts.iter().rev().find(|l| l.since <= self.layer)
    }

    fn available(&self, def: &'a Definition) -> bool {
        match def.kind {
            Kind::Enum => true,
            Kind::Struct => self.layout(def).is_some(),
            Kind::Choice
                if self.has_rpcs && matches!(def.name.text.as_str(), "Request" | "Response") =>
            {
                self.active_rpc
            }
            Kind::Choice => def.members.iter().any(|m| self.branch_active(m)),
        }
    }

    fn branch_active(&self, branch: &Member) -> bool {
        // An unwrapped variant has its own layer-one ID. Its payload must be checked
        // even if the payload type has no active constructor at this layer.
        !branch.boxed
            || self
                .layout(self.defs[branch.ty.name.text.as_str()])
                .is_some()
    }

    fn visit(&mut self, ty: &'a Token) -> Result<()> {
        let Some(&def) = self.defs.get(ty.text.as_str()) else {
            return Ok(());
        };
        let name = def.name.text.as_str();
        if !self.checked.insert(name) {
            return Ok(());
        }
        self.path.push(name);
        if !self.available(def) {
            return Err(ty.error(
                16,
                format!(
                    "no constructor available at layer {} for {}",
                    self.layer,
                    self.path.join(" -> ")
                ),
            ));
        }
        match def.kind {
            Kind::Enum => {}
            Kind::Struct => {
                let layout = self.layout(def).expect("active record");
                for field in &layout.fields {
                    self.visit(&field.ty.name).map_err(|reason| {
                        format!(
                            "{reason}\n  = field '{}.{}' in layer {} layout at {}",
                            layout.name.text, field.name.text, layout.since, layout.name
                        )
                    })?;
                }
            }
            // Each active RPC is checked separately, including shared results and fault.
            Kind::Choice if self.has_rpcs && matches!(name, "Request" | "Response") => {}
            Kind::Choice => {
                for branch in &def.members {
                    if self.branch_active(branch) {
                        self.visit(&branch.ty.name)?;
                    }
                }
            }
        }
        self.path.pop();
        Ok(())
    }
}

pub fn check(schema: &Schema, defs: &Definitions<'_>, declared: usize) -> Result<()> {
    let records = &schema.definitions[..declared];
    check_defaults(records, defs)?;
    let mut layers = BTreeSet::from([1]);
    layers.extend(schema.ids.iter().map(|l| l.since));
    // Start with external roots so a transitive failure identifies the full use site.
    let referenced: HashSet<_> = records
        .iter()
        .flat_map(|d| d.members.iter().map(|m| &m.ty.name.text))
        .collect();
    let roots = records
        .iter()
        .filter(|d| !referenced.contains(&d.name.text));
    for layer in layers {
        let mut availability = Availability {
            defs,
            layer,
            has_rpcs: !schema.calls.is_empty(),
            active_rpc: false,
            checked: HashSet::new(),
            path: Vec::new(),
        };
        for call in &schema.calls {
            let input = defs[call.input.text.as_str()];
            let Some(layout) = availability.layout(input) else {
                continue;
            };
            availability.active_rpc = true;
            availability.path.push(&layout.name.text);
            availability.visit(&call.input)?;
            availability.visit(&call.output)?;
            if let Some(fault) = &schema.fault {
                availability.path.push("fault");
                availability.visit(fault)?;
                availability.path.pop();
            }
            availability.path.pop();
        }
        // An otherwise unused record can first be referenced by an inactive layout.
        for def in roots.clone().chain(records) {
            if availability.available(def) {
                availability.visit(&def.name)?;
            }
        }
    }
    Ok(())
}
