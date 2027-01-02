//! Programs that run without their sources: what the compiler made, with the forms and what the
//! project says of itself. They stand behind the runtime in one file, which then is an executable.

use crate::{ModuleKind, ProjectError, VisualBasicProject};
use ferroui_visualbasic_runtime::Program;

/// The head of a program in a file of its own.
const HEAD: &[u8; 8] = b"FVBEXE\x01\n";
/// The last bytes of an executable with a program before them.
const TAIL: &[u8; 8] = b"\nFVBEXE\x01";

/// A program that is ready to run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Executable {
    /// What [`Program::to_bytes`] gives.
    pub program: Vec<u8>,
    /// What the project says of itself, such as its `Title`.
    pub settings: Vec<(String, String)>,
    /// The form that the program begins with. Without one it begins with `Main`.
    pub form: Option<String>,
    /// The forms: their names, and their files without the code.
    pub forms: Vec<ExecutableForm>,
}

/// A form of an executable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExecutableForm {
    pub name: String,
    /// The form with its controls, as `.frm` files have it.
    pub designer: String,
    /// The pictures and lists of a form of Visual Basic 6.
    pub resources: Vec<u8>,
    /// The streams with the controls of a form of Office.
    pub streams: Vec<(String, Vec<u8>)>,
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn count(&mut self) -> Option<usize> {
        let (number, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*number) as usize)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let count = self.count()?;
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes)
    }

    fn text(&mut self) -> Option<String> {
        Some(String::from_utf8_lossy(self.bytes()?).into_owned())
    }

    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.count()?;
        (0..count).map(|_| item(self)).collect()
    }
}

impl Executable {
    /// The executable of a project, with the program that the compiler made of it.
    pub fn new(project: &VisualBasicProject, program: &Program) -> Self {
        let mut settings = vec![
            ("Name".to_owned(), project.name.clone()),
            ("Description".to_owned(), project.description.clone()),
            ("HelpFile".to_owned(), project.help_file.clone()),
            ("MajorVer".to_owned(), project.version.0.to_string()),
            ("MinorVer".to_owned(), project.version.1.to_string()),
        ];
        // What the editor needs is left out.
        let own = project.settings.iter().take_while(|(name, _)| !name.starts_with('['));
        settings.extend(own.map(|(name, value)| (name.clone(), value.trim().trim_matches('"').to_owned())));
        let forms = project.modules.iter().filter_map(|module| {
            let designer = module.designer.as_ref()?;
            Some(ExecutableForm {
                name: module.name.clone(),
                designer: designer.root.to_text(),
                resources: designer.resources.clone(),
                streams: designer.streams.clone(),
            })
        });
        let form = project.module(&project.startup).filter(|module| module.kind == ModuleKind::Form);
        Self { program: program.to_bytes(), settings, form: form.map(|form| form.name.clone()), forms: forms.collect() }
    }

    /// What the project says of itself by a name.
    pub fn setting(&self, name: &str) -> Option<&str> {
        self.settings.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = HEAD.to_vec();
        put(&mut out, &self.program);
        let count = |out: &mut Vec<u8>, count: usize| out.extend_from_slice(&(count as u32).to_le_bytes());
        count(&mut out, self.settings.len());
        for (name, value) in &self.settings {
            put(&mut out, name.as_bytes());
            put(&mut out, value.as_bytes());
        }
        put(&mut out, self.form.as_deref().unwrap_or_default().as_bytes());
        count(&mut out, self.forms.len());
        for form in &self.forms {
            put(&mut out, form.name.as_bytes());
            put(&mut out, form.designer.as_bytes());
            put(&mut out, &form.resources);
            count(&mut out, form.streams.len());
            for (path, content) in &form.streams {
                put(&mut out, path.as_bytes());
                put(&mut out, content);
            }
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProjectError> {
        let bytes = bytes.strip_prefix(HEAD).ok_or(ProjectError::NotAProject)?;
        Self::read(Reader(bytes)).ok_or(ProjectError::Damaged("the program"))
    }

    fn read(mut from: Reader<'_>) -> Option<Self> {
        let program = from.bytes()?.to_vec();
        let settings = from.list(|from| Some((from.text()?, from.text()?)))?;
        let form = Some(from.text()?).filter(|form| !form.is_empty());
        let forms = from.list(|from| {
            Some(ExecutableForm {
                name: from.text()?,
                designer: from.text()?,
                resources: from.bytes()?.to_vec(),
                streams: from.list(|from| Some((from.text()?, from.bytes()?.to_vec())))?,
            })
        })?;
        Some(Self { program, settings, form, forms })
    }

    /// Puts the program behind the bytes of a runtime. One that has a program already gets this one.
    pub fn join_to(&self, runtime: &[u8]) -> Vec<u8> {
        let runtime = Self::place_in(runtime).map_or(runtime, |place| &runtime[..place.start]);
        let program = self.to_bytes();
        let mut out = Vec::with_capacity(runtime.len() + program.len() + 16);
        out.extend_from_slice(runtime);
        out.extend_from_slice(&program);
        out.extend_from_slice(&(program.len() as u64).to_le_bytes());
        out.extend_from_slice(TAIL);
        out
    }

    /// The program at the end of an executable, if there is one.
    pub fn in_file(bytes: &[u8]) -> Option<Self> {
        Self::from_bytes(&bytes[Self::place_in(bytes)?]).ok()
    }

    /// How many of the last bytes of an executable tell where its program is.
    pub const TAIL: usize = 16;

    /// How many bytes the program of an executable has, by the last [`Executable::TAIL`] bytes of it.
    /// They are before those.
    pub fn length_by_tail(tail: &[u8]) -> Option<u64> {
        let (length, mark) = tail.split_first_chunk::<8>()?;
        (mark == TAIL).then(|| u64::from_le_bytes(*length))
    }

    fn place_in(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
        let end = bytes.len().checked_sub(Self::TAIL)?;
        let length = usize::try_from(Self::length_by_tail(&bytes[end..])?).ok()?;
        Some(end.checked_sub(length)?..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DesignerNode, ProjectModule};
    use ferroui_visualbasic_compiler::compile;

    #[test]
    fn a_program_stands_behind_the_runtime() -> Result<(), ProjectError> {
        let mut project = VisualBasicProject::new("Example");
        project.settings = vec![("Title".to_owned(), "\"A title\"".to_owned()), ("[Editor]".to_owned(), String::new())];
        project.startup = "form1".to_owned();
        let mut form = ProjectModule::new("Form1", ModuleKind::Form, "Sub A()\nEnd Sub\n");
        form.designer = Some(crate::Designer {
            root: DesignerNode { class: "VB.Form".to_owned(), name: "Form1".to_owned(), ..DesignerNode::default() },
            streams: vec![("f".to_owned(), vec![1, 2])],
            resources: vec![3],
            ..crate::Designer::default()
        });
        project.modules.push(form);
        let program = compile(&project.to_compiler(&[])).program;
        let executable = Executable::new(&project, &program);
        assert_eq!((executable.setting("title"), executable.form.as_deref()), (Some("A title"), Some("Form1")));
        assert_eq!(executable.setting("[Editor]"), None);
        let file = executable.join_to(b"the runtime");
        assert!(file.starts_with(b"the runtime"));
        assert_eq!(Executable::in_file(&file).as_ref(), Some(&executable));
        // Another program takes the place of the first one.
        assert_eq!(executable.join_to(&file), file);
        assert_eq!(Executable::in_file(b"the runtime"), None);
        let bytes = executable.to_bytes();
        for end in 0..bytes.len() {
            assert!(Executable::from_bytes(&bytes[..end]).is_err());
        }
        assert!(Program::from_bytes(&Executable::from_bytes(&bytes)?.program).is_some());
        Ok(())
    }
}
