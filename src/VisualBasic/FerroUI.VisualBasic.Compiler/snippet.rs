//! Code that runs while a program is paused: lines of the immediate window, and expressions that
//! are watched.

use crate::body::Body;
use crate::world::ProcedureInfo;
use crate::{Compilation, Problem};
use ferroui_visualbasic_runtime::{Parameter, Procedure, Type};
use ferroui_visualbasic_syntax::{parse_expression, parse_statements, Access, ParseOptions, ProcedureKind};
use std::rc::Rc;

/// Where the names of a piece of code are looked up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The public names of the project.
    #[default]
    Project,
    /// A module, by its place in the project.
    Module(usize),
    /// A procedure that runs, by its place in the program. The code has its variables as
    /// parameters, in the order that the machine gives them in: the result of a function, and then
    /// those of [`Procedure::locals`].
    Procedure(u16),
}

impl Compilation {
    /// Compiles statements, as the immediate window runs them. `?` shows a value there. Its
    /// arguments are what [`Machine::places`](ferroui_visualbasic_runtime::Machine::places) gives.
    pub fn statements(&self, scope: Scope, text: &str) -> Result<Rc<Procedure>, Problem> {
        let (body, errors) = parse_statements(text, &ParseOptions::default());
        if let Some(error) = errors.into_iter().next() {
            return Err(Problem { module: self.module_of(scope), span: error.span, message: error.message, is_warning: false });
        }
        self.compile_code(scope, None, |own| own.statements(&body))
    }

    /// Compiles an expression, whose value is the result of the procedure.
    pub fn expression(&self, scope: Scope, text: &str) -> Result<Rc<Procedure>, Problem> {
        let expression = parse_expression(text).map_err(|error| Problem {
            module: self.module_of(scope),
            span: error.span,
            message: error.message,
            is_warning: false,
        })?;
        self.compile_code(scope, Some(Type::Variant), |own| own.result_of(&expression))
    }

    fn module_of(&self, scope: Scope) -> usize {
        match scope {
            // The last module is an empty one.
            Scope::Project => self.world.sources.len() - 1,
            Scope::Module(at) => at.min(self.world.sources.len() - 1),
            Scope::Procedure(at) => self.world.procedures.get(usize::from(at)).map_or(0, |own| own.module),
        }
    }

    fn compile_code<'a>(
        &'a self,
        scope: Scope,
        result: Option<Type>,
        mut run: impl FnMut(&mut Body<'a>),
    ) -> Result<Rc<Procedure>, Problem> {
        let module = self.module_of(scope);
        let locals = match scope {
            Scope::Procedure(at) => {
                self.program.procedures.get(usize::from(at)).map(|own| own.locals.as_slice()).unwrap_or_default()
            }
            _ => &[],
        };
        let parameter = |name: &Rc<str>, kind: &Type| Parameter {
            name: name.clone(),
            kind: kind.clone(),
            is_by_ref: true,
            usual: None,
            is_list: false,
        };
        // A function has its result first. No name of the program is the one of this parameter.
        let inside = match scope {
            Scope::Procedure(at) => self.program.procedures.get(usize::from(at)).and_then(|own| Some((at, own.result.clone()?))),
            _ => None,
        };
        let first = inside.iter().map(|(_, kind)| parameter(&"=".into(), kind));
        let info = ProcedureInfo {
            name: "".into(),
            module,
            kind: if result.is_some() { ProcedureKind::Function } else { ProcedureKind::Sub },
            item: 0,
            parameters: first.chain(locals.iter().map(|local| parameter(&local.name, &local.kind))).collect(),
            result,
            access: Access::Private,
            has_object: self.world.sources[module].is_class(),
        };
        let mut known = Default::default();
        for round in 0..4 {
            let mut body = Body::new(&self.world, module, None, info.clone(), known);
            body.inside.clone_from(&inside);
            run(&mut body);
            if round > 0 {
                let (procedure, problems) = body.finish();
                return match problems.into_iter().find(|problem| !problem.is_warning) {
                    Some(problem) => Err(problem),
                    None => Ok(Rc::new(procedure)),
                };
            }
            known = body.into_known();
        }
        Ok(Rc::default())
    }
}
