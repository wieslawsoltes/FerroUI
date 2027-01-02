//! Goes through statements and expressions.

use ferroui_visualbasic_syntax::{
    Argument, CaseTest, Expression, ExpressionKind, OnError, PrintTarget, Printed, Statement, StatementKind as S,
};

/// Calls a function for each statement, also for those inside of others.
pub(crate) fn statements<'a>(list: &'a [Statement], visit: &mut dyn FnMut(&'a Statement)) {
    for statement in list {
        visit(statement);
        match &statement.kind {
            S::If(own) => {
                for branch in &own.branches {
                    statements(&branch.body, visit);
                }
                if let Some((_, body)) = &own.otherwise {
                    statements(body, visit);
                }
            }
            S::Select(own) => {
                for case in &own.cases {
                    statements(&case.body, visit);
                }
                if let Some((_, body)) = &own.otherwise {
                    statements(body, visit);
                }
            }
            S::For(own) => statements(&own.body, visit),
            S::ForEach(own) => statements(&own.body, visit),
            S::Do(own) => statements(&own.body, visit),
            S::With { body, .. } => statements(body, visit),
            _ => {}
        }
    }
}

/// Calls a function for each expression of a statement, without the statements inside of it.
pub(crate) fn expressions_of<'a>(statement: &'a Statement, visit: &mut dyn FnMut(&'a Expression)) {
    let mut all = |list: &mut dyn Iterator<Item = &'a Expression>| {
        for expression in list {
            expressions(expression, visit);
        }
    };
    match &statement.kind {
        S::Let { target, value } | S::Set { target, value } | S::Align { target, value, .. } => {
            all(&mut [target, value].into_iter())
        }
        S::Mid { target, start, length, value, .. } => all(&mut [target, start, value].into_iter().chain(length)),
        S::Call(one) | S::Error(one) | S::With { object: one, .. } => all(&mut std::iter::once(one)),
        S::ReDim { list, .. } => {
            for one in list {
                all(&mut std::iter::once(&one.target));
                for bound in &one.bounds {
                    all(&mut bound.lowest.iter().chain([&bound.highest]));
                }
            }
        }
        S::Erase(list) | S::Close(list) => all(&mut list.iter()),
        S::If(own) => all(&mut own.branches.iter().map(|branch| &branch.condition)),
        S::Select(own) => {
            all(&mut std::iter::once(&own.value));
            for test in own.cases.iter().flat_map(|case| &case.tests) {
                match test {
                    CaseTest::Value(one) | CaseTest::Is(_, one) => all(&mut std::iter::once(one)),
                    CaseTest::Range(one, two) => all(&mut [one, two].into_iter()),
                }
            }
        }
        S::For(own) => all(&mut [&own.variable, &own.from, &own.to].into_iter().chain(&own.step)),
        S::ForEach(own) => all(&mut [&own.variable, &own.group].into_iter()),
        S::Do(own) => all(&mut own.condition.iter()),
        S::OnNumber { number, .. } => all(&mut std::iter::once(number)),
        S::RaiseEvent { arguments, .. } => all(&mut arguments.iter().filter_map(|argument| argument.value.as_ref())),
        S::Print { to, list } => {
            if let PrintTarget::File(one) | PrintTarget::Object(Some(one)) = to {
                all(&mut std::iter::once(one));
            }
            for piece in list {
                if let Printed::Value(one) | Printed::Spaces(one) | Printed::Tab(Some(one)) = piece {
                    all(&mut std::iter::once(one));
                }
            }
        }
        S::Write { file, list } | S::Input { file, targets: list } => all(&mut std::iter::once(file).chain(list)),
        S::Open(own) => all(&mut [&own.path, &own.file].into_iter().chain(&own.length)),
        S::LineInput { file, target } => all(&mut [file, target].into_iter()),
        S::Get { file, record, target } => all(&mut [file, target].into_iter().chain(record)),
        S::Put { file, record, value } => all(&mut [file, value].into_iter().chain(record)),
        S::Seek { file, place } => all(&mut [file, place].into_iter()),
        S::Lock { file, .. } => all(&mut std::iter::once(file)),
        S::Width { file, width } => all(&mut [file, width].into_iter()),
        S::Rename { from, to } => all(&mut [from, to].into_iter()),
        S::OnError(OnError::GoTo(_) | OnError::ResumeNext | OnError::Off | OnError::Forget)
        | S::Label(_)
        | S::Variables(_)
        | S::Constants(_)
        | S::GoTo(_)
        | S::GoSub(_)
        | S::Return
        | S::Resume(_)
        | S::Exit(_)
        | S::End
        | S::Stop
        | S::Reset
        | S::Mistake => {}
    }
}

/// Calls a function for an expression and for those inside of it.
pub(crate) fn expressions<'a>(expression: &'a Expression, visit: &mut dyn FnMut(&'a Expression)) {
    visit(expression);
    match &expression.kind {
        ExpressionKind::Member(Some(inner), _)
        | ExpressionKind::Item(Some(inner), _)
        | ExpressionKind::Group(inner)
        | ExpressionKind::Unary(_, inner)
        | ExpressionKind::IsType(inner, _)
        | ExpressionKind::AddressOf(inner) => expressions(inner, visit),
        ExpressionKind::Binary(_, one, two) => {
            expressions(one, visit);
            expressions(two, visit);
        }
        ExpressionKind::Call(of, arguments) => {
            expressions(of, visit);
            arguments_of(arguments, visit);
        }
        _ => {}
    }
}

fn arguments_of<'a>(arguments: &'a [Argument], visit: &mut dyn FnMut(&'a Expression)) {
    for value in arguments.iter().filter_map(|argument| argument.value.as_ref()) {
        expressions(value, visit);
    }
}
