//! What happens when a step fails.

use super::calls::Handler;
use super::{Machine, Progress};
use crate::fault::FaultKind;
use crate::{ErrorInfo, Fault, Text};

impl Machine {
    /// Goes on where the program handles an error. Without a handler, the procedures stay as they
    /// are, and the error is the progress.
    pub(super) fn handle(&mut self, fault: Fault) -> Option<Progress> {
        let info = match fault.into_kind() {
            FaultKind::Error(info) => info,
            FaultKind::End => {
                self.stop();
                return Some(Progress::Ended);
            }
            // These are handled where they come from.
            FaultKind::Ask(_) | FaultKind::Run(_) => ErrorInfo::default(),
        };
        let lowest = self.activations.last().map_or(0, |activation| activation.frames);
        let handling = |frame: &super::Frame| frame.failed.is_none() && frame.handler != Handler::Off;
        let found = (lowest..self.frames.len()).rev().find(|at| handling(&self.frames[*at]));
        let frame = self.frames.last()?;
        let step = frame.step.saturating_sub(1);
        self.error = info.clone();
        if self.error.source.is_empty() {
            self.error.source = self.source_of(frame.code.procedure.module);
        }
        self.error_line = frame.code.procedure.line_at(step);
        let Some(found) = found else { return Some(Progress::Failed(self.error.clone())) };
        self.unwind_to(found + 1);
        let frame = self.frames.last_mut()?;
        let step = frame.step.saturating_sub(1);
        match frame.handler {
            Handler::GoTo(target) => {
                frame.failed = Some(step);
                frame.step = target;
            }
            _ => frame.step = next_statement(frame, step),
        }
        None
    }

    fn source_of(&self, module: u16) -> Text {
        let own = self.program.modules.get(usize::from(module));
        own.map_or_else(Text::default, |_| Text::from(&*self.program.name))
    }

    /// `Err.Clear`, which every `On Error` and every end of a procedure does as well.
    pub(crate) fn forget_error(&mut self) {
        if self.error.number != 0 {
            self.error = ErrorInfo::default();
        }
    }

    /// `Resume` and `Resume Next`.
    pub(super) fn resume(&mut self, is_next: bool) -> Result<(), Fault> {
        self.forget_error();
        let Some(frame) = self.frames.last_mut() else { return Ok(()) };
        let failed = frame.failed.take().ok_or_else(|| Fault::error(20))?;
        frame.step = if is_next {
            next_statement(frame, failed)
        } else {
            let statements = &frame.code.procedure.statements;
            frame.code.procedure.statement_at(failed).map_or(0, |at| statements[at].step)
        };
        Ok(())
    }
}

/// The first step of the statement behind the one with a step.
fn next_statement(frame: &super::Frame, step: u16) -> u16 {
    let procedure = &frame.code.procedure;
    let next = procedure.statement_at(step).and_then(|at| procedure.statements.get(at + 1));
    next.map_or(procedure.code.len() as u16 - 1, |statement| statement.step)
}
