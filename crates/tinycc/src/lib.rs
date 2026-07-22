//! A self-contained, C-free C compiler pipeline.

mod codegen;
mod elf;
mod lexer;
mod parser;
mod preprocessor;

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

pub use parser::{BinaryOp, Expr, Function, Global, Program, Stmt};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Syntax { offset: usize, message: String },
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Syntax { offset, message } => {
                write!(f, "syntax error at byte {offset}: {message}")
            }
            Self::Unsupported(message) => write!(f, "unsupported C construct: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// Compile C source into a native x86-64 Linux ELF executable without external tools.
pub fn compile(source: &str) -> Result<Vec<u8>, Error> {
    let tokens = lexer::lex(source)?;
    let program = parser::parse(&tokens)?;
    let image = codegen::generate(&program, true)?;
    elf::executable(&image)
}

/// Compile C source into an ELF64 relocatable object without external tools.
pub fn compile_object(source: &str) -> Result<Vec<u8>, Error> {
    let tokens = lexer::lex(source)?;
    let program = parser::parse(&tokens)?;
    let image = codegen::generate(&program, false)?;
    elf::relocatable(&image)
}

pub fn compile_file(input: &Path, output: &Path) -> Result<(), Error> {
    let source = preprocessor::preprocess_file(input)?;
    let bytes = compile(&source)?;
    fs::write(output, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(output, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Preprocess and link multiple C translation units into one executable image.
pub fn compile_files(inputs: &[impl AsRef<Path>], output: &Path) -> Result<(), Error> {
    compile_files_with_definitions(inputs, output, &[])
}

pub fn compile_files_with_definitions(
    inputs: &[impl AsRef<Path>],
    output: &Path,
    definitions: &[(String, String)],
) -> Result<(), Error> {
    compile_files_with_options(inputs, output, definitions, &[])
}

pub fn compile_files_with_options(
    inputs: &[impl AsRef<Path>],
    output: &Path,
    definitions: &[(String, String)],
    include_paths: &[PathBuf],
) -> Result<(), Error> {
    compile_files_with_macro_options(inputs, output, definitions, &[], include_paths)
}

pub fn compile_files_with_macro_options(
    inputs: &[impl AsRef<Path>],
    output: &Path,
    definitions: &[(String, String)],
    undefinitions: &[String],
    include_paths: &[PathBuf],
) -> Result<(), Error> {
    let mut source = String::new();
    for input in inputs {
        source.push_str(&preprocessor::preprocess_file_with_macro_options(
            input.as_ref(),
            definitions,
            undefinitions,
            include_paths,
        )?);
        source.push('\n');
    }
    let bytes = compile(&source)?;
    fs::write(output, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(output, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Compile C translation units and link them with ELF objects or archives.
pub fn compile_and_link_files_with_options(
    inputs: &[impl AsRef<Path>],
    output: &Path,
    definitions: &[(String, String)],
    include_paths: &[PathBuf],
) -> Result<(), Error> {
    compile_and_link_files_with_macro_options(inputs, output, definitions, &[], include_paths)
}

pub fn compile_and_link_files_with_macro_options(
    inputs: &[impl AsRef<Path>],
    output: &Path,
    definitions: &[(String, String)],
    undefinitions: &[String],
    include_paths: &[PathBuf],
) -> Result<(), Error> {
    let mut objects = Vec::new();
    for input in inputs {
        let path = input.as_ref();
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("o") => objects.push(fs::read(path)?),
            Some("a") => {
                let members = elf::needed_archive_objects_from_path(&objects, path)?;
                objects.extend(members);
            }
            _ => {
                let source = preprocessor::preprocess_file_with_macro_options(
                    path,
                    definitions,
                    undefinitions,
                    include_paths,
                )?;
                objects.push(compile_object(&source)?);
            }
        }
    }
    let bytes =
        elf::link_relocatable_objects(&objects.iter().map(Vec::as_slice).collect::<Vec<_>>())?;
    fs::write(output, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(output, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

pub fn compile_object_file(input: &Path, output: &Path) -> Result<(), Error> {
    compile_object_file_with_definitions(input, output, &[])
}

pub fn compile_object_file_with_definitions(
    input: &Path,
    output: &Path,
    definitions: &[(String, String)],
) -> Result<(), Error> {
    compile_object_file_with_options(input, output, definitions, &[])
}

pub fn compile_object_file_with_options(
    input: &Path,
    output: &Path,
    definitions: &[(String, String)],
    include_paths: &[PathBuf],
) -> Result<(), Error> {
    compile_object_file_with_macro_options(input, output, definitions, &[], include_paths)
}

pub fn compile_object_file_with_macro_options(
    input: &Path,
    output: &Path,
    definitions: &[(String, String)],
    undefinitions: &[String],
    include_paths: &[PathBuf],
) -> Result<(), Error> {
    let source = preprocessor::preprocess_file_with_macro_options(
        input,
        definitions,
        undefinitions,
        include_paths,
    )?;
    fs::write(output, compile_object(&source)?)?;
    Ok(())
}

/// Link one x86-64 ELF relocatable object emitted by `tinycc-rs`.
pub fn link_object_file(input: &Path, output: &Path) -> Result<(), Error> {
    link_object_files(&[input], output)
}

/// Link x86-64 ELF relocatable objects without invoking an external linker.
pub fn link_object_files(inputs: &[impl AsRef<Path>], output: &Path) -> Result<(), Error> {
    let mut objects = Vec::new();
    for input in inputs {
        let path = input.as_ref();
        let bytes = fs::read(path)?;
        if bytes.starts_with(b"!<arch>\n") || bytes.starts_with(b"!<thin>\n") {
            let members = elf::needed_archive_objects_from_path(&objects, path)?;
            objects.extend(members);
        } else {
            objects.push(bytes);
        }
    }
    let bytes =
        elf::link_relocatable_objects(&objects.iter().map(Vec::as_slice).collect::<Vec<_>>())?;
    fs::write(output, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(output, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

pub fn preprocess_file(input: &Path) -> Result<String, Error> {
    preprocessor::preprocess_file(input)
}

pub fn preprocess_file_with_definitions(
    input: &Path,
    definitions: &[(String, String)],
) -> Result<String, Error> {
    preprocessor::preprocess_file_with_definitions(input, definitions)
}

pub fn preprocess_file_with_options(
    input: &Path,
    definitions: &[(String, String)],
    include_paths: &[PathBuf],
) -> Result<String, Error> {
    preprocessor::preprocess_file_with_options(input, definitions, include_paths)
}

pub fn preprocess_file_with_macro_options(
    input: &Path,
    definitions: &[(String, String)],
    undefinitions: &[String],
    include_paths: &[PathBuf],
) -> Result<String, Error> {
    preprocessor::preprocess_file_with_macro_options(
        input,
        definitions,
        undefinitions,
        include_paths,
    )
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::{io, process, thread, time::Duration};

    /// Spawning a just-written executable can fail with `ETXTBSY` when a
    /// concurrently forked test child still holds the writer's inherited
    /// file descriptor, so briefly retry instead of failing the test.
    pub(crate) trait CommandRetryExt {
        fn status_retry(&mut self) -> io::Result<process::ExitStatus>;
        fn output_retry(&mut self) -> io::Result<process::Output>;
    }

    impl CommandRetryExt for process::Command {
        fn status_retry(&mut self) -> io::Result<process::ExitStatus> {
            retry(|| self.status())
        }

        fn output_retry(&mut self) -> io::Result<process::Output> {
            retry(|| self.output())
        }
    }

    fn retry<T>(mut run: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        for _ in 0..40 {
            match run() {
                Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy => {
                    thread::sleep(Duration::from_millis(5));
                }
                result => return result,
            }
        }
        run()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::CommandRetryExt;

    #[test]
    fn truncated_sources_error_instead_of_panicking() {
        for source in [
            "int x = 1 +",
            "int main(){ f(",
            "int main(){ return 1 ?",
            "int main(){ int a[3]; return a[",
            "int main(){ return sizeof",
            "int main(){ __asm__(",
            "int main(){ x:",
            "_Alignas(",
            "switch(1){ case",
            "int main(){ return (int",
        ] {
            assert!(compile(source).is_err(), "expected error for {source:?}");
        }
    }

    #[test]
    fn oversized_array_declarations_error_instead_of_panicking() {
        for source in [
            "int a[1000000000][1000000000][1000000000];",
            "int a[9223372036854775807];",
            "struct S{int a;}; struct S arr[4611686018427387904];",
            "int main(void){ int a[1000000000][1000000000][1000000000]; return 0; }",
            "int main(void){ static int a[1000000000][1000000000][1000000000]; return 0; }",
        ] {
            assert!(compile(source).is_err(), "expected error for {source:?}");
        }
    }

    #[test]
    fn enum_auto_increment_saturates_without_panicking() {
        let _ = compile("enum E { A = 9223372036854775807, B }; int main(void){ return A > 0; }");
    }

    #[test]
    fn hostile_preprocessor_conditions_terminate_without_panicking() {
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-pp-hostile-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let nested = format!(
            "#if {}1{}\n#endif\n",
            "(".repeat(200_000),
            ")".repeat(200_000)
        );
        for (name, source) in [
            ("self-reference.c", "#define A A\n#if A\n#endif\n"),
            ("mutual.c", "#define A B\n#define B A\n#if A\n#endif\n"),
            ("nested-parens.c", nested.as_str()),
            ("incomplete-ternary.c", "#if 1 ? 2\n#endif\n"),
            ("non-ascii.c", "#if \u{e9}\n#endif\n"),
            ("non-ascii-char.c", "#if '\u{e9}'\n#endif\n"),
        ] {
            let path = directory.join(name);
            fs::write(&path, source).unwrap();
            let _ = preprocess_file(&path);
        }
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn emits_elf_for_arithmetic_main() {
        let bytes = compile("int main(void) { return 2 + 3 * 4; }").unwrap();
        assert_eq!(&bytes[..4], b"\x7fELF");
        assert!(bytes.len() > 0x1000);
        assert_eq!(u16::from_le_bytes([bytes[56], bytes[57]]), 2);
        assert_eq!(
            u32::from_le_bytes(bytes[120..124].try_into().unwrap()),
            0x6474_e551
        );
        assert_eq!(u32::from_le_bytes(bytes[124..128].try_into().unwrap()), 6);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn multidimensional_array_parameters_use_runtime_strides() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let bytes = compile(
            "int pick(int s, int a[2][s][4]) { return a[1][2][3]; }\n\
             int main(void) { int a[2][3][4]; a[1][2][3] = 123; return pick(3, a); }",
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("tinycc-rs-vla-param-{}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&path).status_retry().unwrap().code(),
            Some(123)
        );
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn statement_expression_local_labels_shadow_function_labels() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let bytes = compile(
            "int main(void) { int a; goto l1; l2: a = 1 + ({ __label__ l1, l2, end; \
             goto l1; l2: goto end; l1: goto l2; end: 1; }); return a; l1: goto l2; }",
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-local-label-{}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(2));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn unresolved_weak_objects_and_functions_are_null() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let bytes = compile(
            "extern int __attribute__((weak)) missing_object; \
             extern int __attribute__((weak)) missing_function(void); \
             int present(void) __attribute__((weak)); int present(void) { return 7; } \
             int main(void) { return (&missing_object ? 40 : 0) + \
             (missing_function ? 20 : 0) + (present ? present() : 0); }",
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("tinycc-rs-weak-null-{}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(7));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn emits_elf_relocatable_object() {
        let bytes =
            compile_object("int value = 7; int helper(int x) { return x + value; }").unwrap();
        assert_eq!(&bytes[..4], b"\x7fELF");
        assert_eq!(u16::from_le_bytes([bytes[16], bytes[17]]), 1);
        assert_eq!(u16::from_le_bytes([bytes[60], bytes[61]]), 11);
        assert!(bytes.windows(12).any(|window| window == b".init_array\0"));
        assert!(bytes.windows(12).any(|window| window == b".fini_array\0"));
        assert!(
            bytes
                .windows(16)
                .any(|window| window == b".note.GNU-stack\0")
        );
        assert!(bytes.windows(7).any(|window| window == b"helper\0"));
        assert!(bytes.windows(6).any(|window| window == b"value\0"));
        assert!(!bytes.windows(7).any(|window| window == b"_start\0"));
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn object_emission_preserves_anonymous_data_relocations() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = r#"char *documentation = "two";
               int main(void) { return documentation[0]; }"#;
        let object = compile_object(source).unwrap();
        assert!(
            object
                .windows(15)
                .any(|window| window == b".Ltinycc.reloc.")
        );
        let executable = elf::link_relocatable_object(&object).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "tinycc-rs-anonymous-relocation-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let direct = directory.join("direct");
        let roundtrip = directory.join("roundtrip");
        fs::write(&direct, compile(source).unwrap()).unwrap();
        fs::write(&roundtrip, executable).unwrap();
        for path in [&direct, &roundtrip] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let direct_code = Command::new(&direct).status_retry().unwrap().code();
        assert_eq!(direct_code, Some(116));
        assert_eq!(
            Command::new(&roundtrip).status_retry().unwrap().code(),
            direct_code
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn symbolic_initializer_addends_survive_object_roundtrip() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = "int values[3] = { 11, 22, 33 }; int *selected = &values[1]; int main(void) { return *selected; }";
        let object = compile_object(source).unwrap();
        let executable = elf::link_relocatable_object(&object).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "tinycc-rs-relocation-addend-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let direct = directory.join("direct");
        let roundtrip = directory.join("roundtrip");
        fs::write(&direct, compile(source).unwrap()).unwrap();
        fs::write(&roundtrip, executable).unwrap();
        for path in [&direct, &roundtrip] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(Command::new(path).status_retry().unwrap().code(), Some(22));
        }
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn old_style_parameter_declaration_lists_execute() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source =
            "int sum(a, b) int a, b; { return a + b; } int main(void) { return sum(19, 23); }";
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-old-style-parameters-{}",
            std::process::id()
        ));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(42));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn searches_configured_angle_include_paths() {
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-include-path-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let header = directory.join("configured.h");
        let source = directory.join("input.c");
        fs::write(&header, "#define CONFIGURED_VALUE 37\n").unwrap();
        fs::write(&source, "#include <configured.h>\nCONFIGURED_VALUE\n").unwrap();
        let output =
            preprocess_file_with_options(&source, &[], std::slice::from_ref(&directory)).unwrap();
        assert!(output.contains("37"));
        let _ = fs::remove_file(header);
        let _ = fs::remove_file(source);
        let _ = fs::remove_dir(directory);
    }

    #[test]
    fn defines_tinycc_c99_x86_64_target_macros() {
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-predefines-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let header = directory.join("header.h");
        let source = directory.join("input.c");
        fs::write(&header, "__BASE_FILE__ __FILE__\n").unwrap();
        fs::write(
            &source,
            "__TINYC__ __STDC__ __STDC_HOSTED__ __STDC_VERSION__ __SIZEOF_POINTER__ __SIZEOF_LONG__ __BYTE_ORDER__ __SIZE_TYPE__\n#if defined(__has_builtin) && !__has_builtin(anything) && !__has_feature(anything) && !__has_attribute(anything)\nPROBES_OK\n#endif\n#include \"header.h\"\n",
        )
        .unwrap();
        let output = preprocess_file_with_options(&source, &[], &[]).unwrap();
        assert!(output.contains("928 1 1 199901L 8 8 1234 unsigned long"));
        assert!(output.contains("PROBES_OK"));
        assert!(output.contains(&format!("\"{}\"", source.display())));
        assert!(output.contains(&format!("\"{}\"", header.display())));
        let undefined = preprocess_file_with_macro_options(
            &source,
            &[],
            &["__STDC__".into(), "__BASE_FILE__".into()],
            &[],
        )
        .unwrap();
        assert!(undefined.contains("__STDC__"));
        assert!(undefined.contains("__BASE_FILE__"));
        fs::write(
            &source,
            "#ifdef __has_builtin\nBAD\n#else\nPROBE_REMOVED\n#endif\n",
        )
        .unwrap();
        let removed =
            preprocess_file_with_macro_options(&source, &[], &["__has_builtin".into()], &[])
                .unwrap();
        assert_eq!(removed, "PROBE_REMOVED\n");
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn macro_generated_pragma_pack_uses_pack_dispatch() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "#define APPLY(x) _Pragma(#x)\n#define VALUE 7\n#define PUSH_VALUE _Pragma(\"push_macro(\\\"VALUE\\\")\")\nPUSH_VALUE\n#undef VALUE\n#define VALUE 9\n_Pragma(\"pop_macro(\\\"VALUE\\\")\")\nint restored = VALUE;\nAPPLY(pack(push, 1))\nstruct packed { char byte; int word; };\nAPPLY(pack(pop))\nint main(void) { return sizeof(struct packed) + restored; }\n";
        let input =
            std::env::temp_dir().join(format!("tinycc-rs-pragma-op-{}.c", std::process::id()));
        let path = std::env::temp_dir().join(format!("tinycc-rs-pragma-op-{}", std::process::id()));
        fs::write(&input, source).unwrap();
        let preprocessed = preprocess_file(&input).unwrap();
        assert!(preprocessed.contains("__tinycc_pragma_pack_push_1;"));
        assert!(preprocessed.contains("__tinycc_pragma_pack_pop;"));
        assert!(preprocessed.contains("int restored = 7;"));
        compile_file(&input, &path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(12));
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn reference_compatibility_predefines_work_in_declarations() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let input = std::env::temp_dir().join(format!(
            "tinycc-rs-compat-predefines-{}.c",
            std::process::id()
        ));
        let output = std::env::temp_dir().join(format!(
            "tinycc-rs-compat-predefines-{}",
            std::process::id()
        ));
        fs::write(
            &input,
            "char * _Nullable optional; int main(void) { const char * _Nonnull name = __PRETTY_FUNCTION__; return name[0] == 'm' ? __builtin_extract_return_addr(37) : 1; }\n",
        )
        .unwrap();
        compile_file(&input, &output).unwrap();
        fs::set_permissions(&output, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&output).status_retry().unwrap().code(),
            Some(37)
        );
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn expands_macros_in_include_operands() {
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-macro-include-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let quoted_header = directory.join("quoted.h");
        let angle_header = directory.join("angle.h");
        let source = directory.join("input.c");
        fs::write(&quoted_header, "#define QUOTED_VALUE 19\n").unwrap();
        fs::write(&angle_header, "#define ANGLE_VALUE 23\n").unwrap();
        fs::write(
            &source,
            "#define QUOTED \"quoted.h\"\n#define HEADER(name) <name>\n#include QUOTED\n#include HEADER(angle.h)\nQUOTED_VALUE + ANGLE_VALUE\n",
        )
        .unwrap();
        let output =
            preprocess_file_with_options(&source, &[], std::slice::from_ref(&directory)).unwrap();
        assert!(output.contains("19 + 23"));
        let _ = fs::remove_file(quoted_header);
        let _ = fs::remove_file(angle_header);
        let _ = fs::remove_file(source);
        let _ = fs::remove_dir(directory);
    }

    #[test]
    fn evaluates_include_probes_in_general_conditions() {
        let root =
            std::env::temp_dir().join(format!("tinycc-rs-has-include-{}", std::process::id()));
        let first = root.join("first");
        let second = root.join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(first.join("local.h"), "").unwrap();
        fs::write(second.join("next.h"), "").unwrap();
        let source = first.join("input.c");
        fs::write(
            &source,
            "#define LOCAL \"local.h\"\n#if __has_include(LOCAL) && !__has_include(<missing.h>)\nLOCAL_OK\n#endif\n#if __has_include_next(<next.h>)\nNEXT_OK\n#endif\n",
        )
        .unwrap();
        let output =
            preprocess_file_with_options(&source, &[], &[first.clone(), second.clone()]).unwrap();
        assert!(output.contains("LOCAL_OK"));
        assert!(output.contains("NEXT_OK"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn include_next_searches_after_the_current_header_directory() {
        let root =
            std::env::temp_dir().join(format!("tinycc-rs-include-next-{}", std::process::id()));
        let first = root.join("first");
        let second = root.join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(
            first.join("layer.h"),
            "#define NEXT_HEADER <layer.h>\n#define FIRST_LAYER 19\n#include_next NEXT_HEADER\n",
        )
        .unwrap();
        fs::write(second.join("layer.h"), "#define SECOND_LAYER 23\n").unwrap();
        let source = root.join("input.c");
        fs::write(&source, "#include <layer.h>\nFIRST_LAYER + SECOND_LAYER\n").unwrap();
        let output = preprocess_file_with_options(&source, &[], &[first, second]).unwrap();
        assert!(output.contains("19 + 23"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn links_its_relocatable_object_without_external_tools() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let object = compile_object(
            "int value = 23; int *pointer = &value; int main(void) { return *pointer; }",
        )
        .unwrap();
        let executable = elf::link_relocatable_object(&object).unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-linked-object-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(23));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn object_link_startup_runs_constructors_and_exit_callbacks() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let object = compile_object(
            "void done(void) { putchar('X'); putchar('\\n'); } \
             void __attribute((constructor)) start(void) { putchar('C'); putchar('\\n'); } \
             int main(void) { atexit(done); return 0; }",
        )
        .unwrap();
        let executable = elf::link_relocatable_object(&object).unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-object-runtime-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let result = Command::new(&path).output_retry().unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"C\nX\n");
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn object_emits_and_runs_standard_destructor_array_once() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let object = compile_object(
            "void __attribute((destructor)) finish(void) { putchar('D'); putchar('\\n'); } \
             int main(void) { putchar('M'); putchar('\\n'); return 0; }",
        )
        .unwrap();
        let executable = elf::link_relocatable_object(&object).unwrap();
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-object-destructor-{}",
            std::process::id()
        ));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let result = Command::new(&path).output_retry().unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"M\nD\n");
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn constructors_cannot_clobber_main_startup_arguments() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "int marker; void __attribute((constructor)) initialize(int argc, char **argv, char **envp) { marker = argc == 3 && argv[2][0] == 'b' && envp != 0 ? 7 : 0; putchar('I'); } int main(int argc, char **argv) { return argc + marker + (argv[1][0] == 'a' ? 0 : 50); }";
        let direct = compile(source).unwrap();
        let object = compile_object(source).unwrap();
        let linked = elf::link_relocatable_object(&object).unwrap();
        for (name, executable) in [("direct", direct), ("linked", linked)] {
            let path = std::env::temp_dir().join(format!(
                "tinycc-rs-startup-args-{name}-{}",
                std::process::id()
            ));
            fs::write(&path, executable).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(
                Command::new(&path)
                    .args(["a", "b"])
                    .status_retry()
                    .unwrap()
                    .code(),
                Some(10)
            );
            let _ = fs::remove_file(path);
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn links_calls_across_rust_emitted_objects() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object("int main(void) { return combine(10, 7); }").unwrap();
        let library =
            compile_object("int combine(int left, int right) { return left * 2 + right; }")
                .unwrap();
        let executable =
            elf::link_relocatable_objects(&[main.as_slice(), library.as_slice()]).unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-multi-object-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(27));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn strong_object_definition_overrides_weak_definition() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object("int value(void); int main(void) { return value(); }").unwrap();
        let weak = compile_object("__attribute__((weak)) int value(void) { return 1; }").unwrap();
        let strong = compile_object("int value(void) { return 37; }").unwrap();
        let executable =
            elf::link_relocatable_objects(&[main.as_slice(), weak.as_slice(), strong.as_slice()])
                .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-strong-over-weak-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn tentative_globals_coalesce_across_objects() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object(
            "void set_shared(void); int get_shared(void); int main(void) { set_shared(); return get_shared(); }",
        )
        .unwrap();
        let setter = compile_object("int shared; void set_shared(void) { shared = 37; }").unwrap();
        let getter = compile_object("int shared; int get_shared(void) { return shared; }").unwrap();
        let executable =
            elf::link_relocatable_objects(&[main.as_slice(), setter.as_slice(), getter.as_slice()])
                .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-common-global-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn extern_global_is_resolved_from_another_object() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object(
            "extern int shared; int read_shared(void) { return shared; } int main(void) { return read_shared(); }",
        )
        .unwrap();
        let definition = compile_object("int shared = 43;").unwrap();
        let executable =
            elf::link_relocatable_objects(&[main.as_slice(), definition.as_slice()]).unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-extern-global-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(43));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn indirect_calls_pass_stack_arguments() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let executable = compile(
            "int sum8(int a, int b, int c, int d, int e, int f, int g, int h) { return a+b+c+d+e+f+g+h; }\n\
             int main(void) { int (*call)(int,int,int,int,int,int,int,int) = sum8; return call(1,2,3,4,5,6,7,8); }",
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-indirect-stack-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(36));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn seven_argument_calls_preserve_stack_argument_position() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let executable = compile(
            "int pick7(int a, int b, int c, int d, int e, int f, int g) { return g + a; }\n\
             int main(void) { int (*call)(int,int,int,int,int,int,int) = pick7; return pick7(1,2,3,4,5,6,20) + call(2,3,4,5,6,7,30); }",
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-seven-args-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(53));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn links_object_members_from_an_archive() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object("int main(void) { return combine(10, 7); }").unwrap();
        let library =
            compile_object("int combine(int left, int right) { return left * 2 + right; }")
                .unwrap();
        let mut archive = b"!<arch>\n".to_vec();
        archive.extend(
            format!(
                "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                "library.o/",
                0,
                0,
                0,
                "100644",
                library.len()
            )
            .as_bytes(),
        );
        archive.extend(&library);
        if library.len() & 1 != 0 {
            archive.push(b'\n');
        }
        let members = elf::archive_objects(&archive).unwrap();
        let executable =
            elf::link_relocatable_objects(&[main.as_slice(), members[0].as_slice()]).unwrap();
        let path = std::env::temp_dir().join(format!("tinycc-rs-archive-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(27));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn links_members_from_a_gnu_thin_archive() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-thin-archive-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("main.c");
        let member_path = directory.join("member.o");
        let archive_path = directory.join("library.a");
        let executable = directory.join("program");
        fs::write(
            &source,
            "int from_archive(int); int main(void) { return from_archive(9); }",
        )
        .unwrap();
        let member = compile_object("int from_archive(int value) { return value * 5; }").unwrap();
        fs::write(&member_path, &member).unwrap();
        let mut archive = b"!<thin>\n".to_vec();
        archive.extend(
            format!(
                "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                "member.o/",
                0,
                0,
                0,
                "100644",
                member.len()
            )
            .as_bytes(),
        );
        fs::write(&archive_path, archive).unwrap();
        compile_and_link_files_with_options(
            &[source.as_path(), archive_path.as_path()],
            &executable,
            &[],
            &[],
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&executable).status_retry().unwrap().code(),
            Some(45)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn archive_linking_ignores_unneeded_members() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object("int helper(int); int main(void) { return helper(9); }").unwrap();
        let helper = compile_object("int helper(int value) { return value * 3; }").unwrap();
        let unused =
            compile_object("int missing(void); int unused(void) { return missing(); }").unwrap();
        let mut archive = b"!<arch>\n".to_vec();
        for (name, member) in [("unused.o/", unused), ("helper.o/", helper)] {
            archive.extend(
                format!(
                    "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                    name,
                    0,
                    0,
                    0,
                    "100644",
                    member.len()
                )
                .as_bytes(),
            );
            archive.extend(member);
            if archive.len() & 1 != 0 {
                archive.push(b'\n');
            }
        }
        let members = elf::needed_archive_objects(std::slice::from_ref(&main), &archive).unwrap();
        assert_eq!(members.len(), 1);
        let executable =
            elf::link_relocatable_objects(&[main.as_slice(), members[0].as_slice()]).unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-lazy-archive-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(27));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn archive_linking_does_not_extract_for_weak_undefined_symbols() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let main = compile_object(
            "__attribute__((weak)) int optional(void); int main(void) { return optional ? optional() : 37; }",
        )
        .unwrap();
        let optional = compile_object("int optional(void) { return 1; }").unwrap();
        let mut archive = b"!<arch>\n".to_vec();
        archive.extend(
            format!(
                "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                "optional.o/",
                0,
                0,
                0,
                "100644",
                optional.len()
            )
            .as_bytes(),
        );
        archive.extend(&optional);
        if optional.len() & 1 != 0 {
            archive.push(b'\n');
        }
        let members = elf::needed_archive_objects(std::slice::from_ref(&main), &archive).unwrap();
        assert!(members.is_empty());
        let executable = elf::link_relocatable_objects(&[main.as_slice()]).unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-weak-archive-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn reads_bsd_extended_archive_member_names() {
        let object = compile_object("int main(void) { return 0; }").unwrap();
        let name = b"long-name.o";
        let size = name.len() + object.len();
        let mut archive = b"!<arch>\n".to_vec();
        archive.extend(
            format!(
                "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                format!("#1/{}", name.len()),
                0,
                0,
                0,
                "100644",
                size
            )
            .as_bytes(),
        );
        archive.extend(name);
        archive.extend(&object);
        assert_eq!(elf::archive_objects(&archive).unwrap(), vec![object]);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn compiles_and_links_mixed_source_and_object_inputs() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-mixed-inputs-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("main.c");
        let object = directory.join("helper.o");
        let executable = directory.join("program");
        fs::write(
            &source,
            "int helper(int); int main(void) { return helper(9); }",
        )
        .unwrap();
        fs::write(
            &object,
            compile_object("int helper(int value) { return value * 3; }").unwrap(),
        )
        .unwrap();
        compile_and_link_files_with_options(&[source, object], &executable, &[], &[]).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&executable).status_retry().unwrap().code(),
            Some(27)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn generated_program_runs_without_a_c_runtime() {
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-test-{}", std::process::id()));
        fs::write(
            &path,
            compile("int main() { int x = 6; x = x + 1; return x; }").unwrap(),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let status = Command::new(&path).status_retry().unwrap();
        assert_eq!(status.code(), Some(7));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn c_free_runtime_provides_tinycc_bit_builtins() {
        let source = r#"
            int main(void) {
                volatile unsigned int x = 16;
                volatile unsigned long long y = 1ULL << 40;
                if (__builtin_ffs(0) != 0 || __builtin_ffs(x) != 5 || __builtin_ffsll(y) != 41) return 1;
                if (__builtin_clz(1) != 31 || __builtin_clzll(y) != 23) return 2;
                if (__builtin_ctz(x) != 4 || __builtin_ctzll(y) != 40) return 3;
                if (__builtin_clrsb(0) != 31 || __builtin_clrsb(-1) != 31 || __builtin_clrsbll(0) != 63) return 4;
                if (__builtin_popcount(0xf0) != 4 || __builtin_popcountll(y | 3) != 3) return 5;
                if (__builtin_parity(7) != 1 || __builtin_parityll(3) != 0) return 6;
                if (__tcc_builtin_ffs(8) != 4 || __tcc_builtin_popcountll(15) != 4) return 7;
                return 47;
            }
        "#;
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-bit-builtins-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(47));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn c_free_runtime_supports_nonlocal_jumps() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = r#"
            static jmp_buf environment;
            static sigjmp_buf signal_environment;
            int signal_jump(void) {
                int value = sigsetjmp(signal_environment, 1);
                if (value == 0) siglongjmp(signal_environment, 0);
                return value;
            }
            int main(void) {
                int signal_value = signal_jump();
                int value = setjmp(environment);
                if (value == 0) longjmp(environment, 37);
                return value + signal_value;
            }
        "#;
        let path = std::env::temp_dir().join(format!("tinycc-rs-setjmp-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(38));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_bound_setjmp_runs_with_rust_runtime() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream");
        let source = root.join("tests/tests2/115_bound_setjmp.c");
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-upstream-setjmp-{}", std::process::id()));
        compile_files(&[source], &path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(&path).output_retry().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn pthread_runtime_preserves_each_thread_argument() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = r#"
            typedef unsigned long pthread_t;
            static int count[10];
            static void jump_once(jmp_buf environment) {
                int i, a[2], b[2];
                for (i = 0; i < 2; i++) a[i] = 0;
                for (i = 0; i < 2; i++) b[i] = 0;
                longjmp(environment, 1);
            }
            static void jump_nested(jmp_buf environment) {
                jmp_buf inner;
                setjmp(inner);
                int i, a[2], b[2];
                for (i = 0; i < 2; i++) a[i] = 0;
                for (i = 0; i < 2; i++) b[i] = 0;
                jump_once(environment);
            }
            static void *worker(void *index) {
                jmp_buf environment;
                int i = *(int *)index;
                static int v[10];
                for (v[i] = 0; v[i] < 10; v[i]++) {
                    if (setjmp(environment) == 0) {
                        int i, a[2], b[2];
                        for (i = 0; i < 2; i++) a[i] = 0;
                        for (i = 0; i < 2; i++) b[i] = 0;
                        jump_nested(environment);
                    }
                    else count[i]++;
                    i = *(int *)index;
                }
                return 0;
            }
            int main(void) {
                pthread_t threads[10];
                int indices[10];
                int i;
                for (i = 0; i < 10; i++) {
                    indices[i] = i;
                    pthread_create(&threads[i], 0, worker, &indices[i]);
                }
                for (i = 0; i < 10; i++) pthread_join(threads[i], 0);
                for (i = 0; i < 10; i++) if (count[i] != 10) return i + 1;
                return 100;
            }
        "#;
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-pthread-arguments-{}",
            std::process::id()
        ));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&path).status_retry().unwrap().code(),
            Some(100)
        );
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_multithreaded_bound_setjmp_runs_cleanly() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream");
        let source = root.join("tests/tests2/116_bound_setjmp2.c");
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-upstream-thread-setjmp-{}",
            std::process::id()
        ));
        compile_files(&[source], &path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(&path).output_retry().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_bound_signal_compiles_with_builtin_posix_types() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream");
        let source = root.join("tests/tests2/114_bound_signal.c");
        let directory = std::env::temp_dir().join(format!(
            "tinycc-rs-upstream-bound-signal-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let object_path = directory.join("bound-signal.o");
        let executable = directory.join("bound-signal");
        compile_object_file(&source, &object_path).unwrap();
        let object = fs::read(&object_path).unwrap();
        assert!(object.starts_with(b"\x7fELF"));
        assert!(object.windows(10).any(|window| window == b"sigaction\0"));
        compile_files(&[source], &executable).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(&executable).output_retry().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"start\nend\n");
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn c_free_posix_runtime_provides_process_time_signal_sets_and_errno() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = r#"
            typedef unsigned long pthread_t;
            struct sigaction { void (*sa_handler)(int); unsigned long sa_flags; void (*sa_restorer)(void); sigset_t sa_mask; };
            static sem_t semaphore;
            static int awakened;
            static volatile int caught;
            static void handler(int signal) { caught = signal; }
            static void *waiter(void *unused) {
                sem_wait(&semaphore);
                awakened = 1;
                return 0;
            }
            int main(void) {
                sigset_t signals;
                int status = 0;
                pthread_t thread;
                int *error = __errno_location();
                *error = 37;
                if (__errno_location() != error || *error != 37) return 1;
                if (getpid() <= 0 || time(0) <= 0) return 2;
                sigemptyset(&signals);
                if (sigismember(&signals, 10)) return 3;
                sigaddset(&signals, 10);
                if (!sigismember(&signals, 10)) return 4;
                struct sigaction action;
                action.sa_handler = handler;
                action.sa_flags = 0;
                sigemptyset(&action.sa_mask);
                if (sigaction(10, &action, 0) != 0) return 8;
                if (kill(getpid(), 10) != 0 || caught != 10) return 9;
                sem_init(&semaphore, 0, 0);
                pthread_create(&thread, 0, waiter, 0);
                sem_post(&semaphore);
                pthread_join(thread, 0);
                sem_destroy(&semaphore);
                if (!awakened) return 7;
                int child = fork();
                if (child == 0) exit(23);
                if (child < 0 || wait(&status) != child) return 5;
                if (((status >> 8) & 255) != 23) return 6;
                return 53;
            }
        "#;
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-posix-runtime-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(53));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn generated_control_flow_and_logic_run() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-flow-{}", std::process::id()));
        let source = "int main() { int x = 0; while (x < 5) { x = x + 1; } if (x == 5 && x != 0) return 23; else return 1; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(23));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn postfix_increment_updates_indexed_lvalues() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = "int values[2] = { 4, 7 }; int main(void) { int old = values[1]++; return old * 10 + values[1]; }";
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-indexed-postfix-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(78));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn tcctest_language_edges_execute() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let source = r#"
            typedef int value;
            struct empty_member { ; int x; };
            struct pair { int x; int y; };
            struct aligned_value { int x; } __attribute__((aligned(16)));
            struct pair aligned_pairs[2] __attribute__((aligned(16)));
            const static int qualified_global = 11;
            typedef int fixed_three[3];
            typedef int inferred_array[];
            fixed_three fixed_values = { 2, 3, 5 };
            inferred_array inferred_values = { 7, 9 };
            struct leaf { int x; };
            struct holder { struct leaf *items; };
            struct leaf leaves[2] = { { 13 }, { 17 } };
            struct holder holders[1] = { { leaves } };
            struct nested { struct leaf items[3]; };
            struct nested nested_value = { .items[1].x = 19 };
            struct leaf designated_leaves[3] = { [2].x = 23 };
            int main(void) {
                value value = 3;
                struct pair pairs[2] = { { 1, 2 }, { 7, 8 } };
                struct pair *pointer = pairs;
                if (sizeof(struct aligned_value) != 16 || __alignof__(struct aligned_value) != 16) return 1;
                if (qualified_global != 11 || fixed_values[2] != 5 || inferred_values[1] != 9) return 2;
                if (holders[0].items[1].x != 17) return 31;
                if (nested_value.items[1].x != 19) return 32;
                if (designated_leaves[2].x != 23) return 33;
                if (!("address" ? 1 : 0) || !(&fixed_values ? 1 : 0) || !(2 || 1 / 0)) return 4;
                switch (value) case 3: value += 2;
                return "abc"[1] + value + pointer[1].x + (5 ?: 9) + (0 ?: 4);
            }
        "#;
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-tcctest-edges-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&path).status_retry().unwrap().code(),
            Some(119)
        );
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn block_extern_and_function_declarations_override_local_objects() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "int value = 11; int identity(int); \
            int main(void) { int result = 0; { int value = 33, identity = 44; \
            { int identity(int); extern int value; \
            result = (value == 11) + 2 * (identity(22) == 22); } } return result; } \
            int identity(int value) { return value; }";
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-block-extern-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(3));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn variadic_arguments_survive_signature_expansion_and_advance_in_order() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "typedef __builtin_va_list va_list; \
            int read(int named, ...) { va_list ap; __builtin_va_start(ap, named); \
            int a = __builtin_va_arg(ap, int); int b = __builtin_va_arg(ap, int); \
            int c = __builtin_va_arg(ap, int); return a + 2*b + 4*c; } \
            int main(void) { return read(0, 1, 2, 3); }";
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-variadic-cursor-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(17));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn block_struct_tags_do_not_replace_file_scope_layouts() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "struct item { int a, b; }; \
            void update(void) { struct item { int c; } local; local.c = 1; \
            { extern struct item { int a, b; } alias __asm__(\"value\"); alias.a = 12; } } \
            int main(void) { extern struct item alias __asm__(\"value\"); update(); return alias.b; } \
            struct item value = { 0, 34 };";
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-block-struct-tag-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(34));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn late_global_keeps_file_scope_struct_initializer_layout() {
        let input =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/tests/tests2/129_scopes.c");
        let source = preprocess_file(&input).unwrap();
        let program = parser::parse(&lexer::lex(&source).unwrap()).unwrap();
        let global = program
            .globals
            .iter()
            .find(|global| global.name == "z7")
            .unwrap();
        assert_eq!(
            global.data.as_deref(),
            Some([0, 0, 0, 0, 34, 0, 0, 0].as_slice())
        );
    }

    #[test]
    fn large_struct_parameter_uses_packed_machine_words() {
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../upstream/tests/tests2/130_large_argument.c");
        let source = preprocess_file(&input).unwrap();
        let program = parser::parse(&lexer::lex(&source).unwrap()).unwrap();
        let lengths = program
            .functions
            .iter()
            .filter(|function| function.name.starts_with("pass_large_struct"))
            .map(|function| function.params.len())
            .collect::<Vec<_>>();
        assert_eq!(lengths, vec![384, 960]);
    }

    #[test]
    fn global_bitfield_initializers_share_storage() {
        let source = "struct bits { unsigned char a:4, b:4; } value = { 5, 10 };";
        let program = parser::parse(&lexer::lex(source).unwrap()).unwrap();
        let global = program
            .globals
            .iter()
            .find(|global| global.name == "value")
            .unwrap();
        assert_eq!(global.data.as_deref(), Some([0xa5].as_slice()));
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn global_bitfield_initializer_values_are_readable() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "struct bits { unsigned char a:4, b:4; } value = { 5, 10 }; \
                      struct bits copy(void) { return value; } \
                      int main(void) { struct bits local = copy(); \
                      return (unsigned long long)local.a + \
                      (unsigned long long)local.b * 16; }";
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-bitfield-init-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            Command::new(&path).status_retry().unwrap().code(),
            Some(165)
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn small_struct_returns_use_register_sized_layouts() {
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../upstream/tests/tests2/131_return_struct_in_reg.c");
        let source = preprocess_file(&input).unwrap();
        let program = parser::parse(&lexer::lex(&source).unwrap()).unwrap();
        let parameters = ["f1", "f2", "f4", "f8", "f16", "f_f4"].map(|name| {
            program
                .functions
                .iter()
                .find(|function| function.name == name)
                .unwrap()
                .params
                .len()
        });
        assert_eq!(parameters, [1, 1, 1, 1, 2, 2]);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn homogeneous_float_aggregate_returns_preserve_all_members() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "struct four { double a, b, c, d; } g_f4 = { 1, 2, 3, 4 }; \
            struct four copy(int choice) { struct four l_f4 = g_f4, *p_f4 = &l_f4; \
            if (choice == 0) return g_f4; if (choice == 1) return l_f4; return *p_f4; } \
            int main(void) { for (int i = 0; i < 3; ++i) { \
            struct four l_f4 = copy(i); if (l_f4.a != 1.0) return 91 + i; \
            if (l_f4.b != 2.0) return 94 + i; if (l_f4.c != 3.0) return 97 + i; \
            if (l_f4.d != 4.0) return 100 + i; } return 30; }";
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-hfa-return-{}", std::process::id()));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(30));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn aggregate_call_results_support_member_access() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let source = "struct pair { float a, b; }; \
            struct outer { int prefix; struct pair value; }; \
            struct tiny { char text[1]; } tiny = { \"Z\" }; \
            struct pair pair(void) { struct pair result = { 1.5, 2.5 }; return result; } \
            struct outer outer(void) { struct outer result = { 7, { 3.5, 4.5 } }; return result; } \
            int tiny_value(struct tiny value) { return value.text[0]; } \
            void *read_struct_pointer(va_list ap) { struct item { int value; }; \
            return va_arg(ap, struct item *); } \
            int main(void) { return pair().b == 2.5 && outer().value.a == 3.5 \
            && tiny_value(tiny) == 90 ? 37 : 1; }";
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-aggregate-call-member-{}",
            std::process::id()
        ));
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn links_and_calls_rust_generated_functions() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-call-{}", std::process::id()));
        let source = "int multiply(int a, int b) { return a * b; } int add(int a, int b) { return a + b; } int main(void) { return add(multiply(3, 7), 4); }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(25));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn preprocesses_includes_before_compilation() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/preprocessed.c");
        let source = preprocess_file(&fixture).unwrap();
        assert!(source.contains("return 19 + 4"));
        assert!(!source.lines().any(|line| line.trim() == "return 1;"));
        assert_eq!(&compile(&source).unwrap()[..4], b"\x7fELF");
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn for_break_and_continue_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-for-{}", std::process::id()));
        let source = "int main(void) { int i = 0; int sum = 0; for (i = 0; i < 10; i = i + 1) { if (i == 3) continue; if (i == 6) break; sum = sum + i; } return sum; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(12));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn pointer_address_load_and_store_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-pointer-{}", std::process::id()));
        let source = "int change(int *p) { *p = *p + 9; return *p; } int main(void) { int value = 11; int *pointer = &value; return change(pointer); }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(20));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn local_arrays_index_and_store_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-array-{}", std::process::id()));
        let source = "int main(void) { int values[4]; int i = 0; for (i = 0; i < 4; i = i + 1) values[i] = i * 3; return values[1] + values[3]; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(12));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn links_multiple_translation_units_in_rust() {
        use std::process::Command;
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let inputs = [
            fixtures.join("multifile-lib.c"),
            fixtures.join("multifile-main.c"),
        ];
        let output = std::env::temp_dir().join(format!("tinycc-rs-multi-{}", std::process::id()));
        compile_files(&inputs, &output).unwrap();
        assert_eq!(
            Command::new(&output).status_retry().unwrap().code(),
            Some(27)
        );
        let _ = fs::remove_file(output);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn builtin_putchar_writes_without_libc() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-putchar-{}", std::process::id()));
        fs::write(
            &path,
            compile("int main(void) { putchar(65); putchar(10); return 0; }").unwrap(),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(&path).output_retry().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"A\n");
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn string_literals_and_builtin_puts_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-puts-{}", std::process::id()));
        fs::write(
            &path,
            compile("int main(void) { puts(\"hello, Rust tcc\"); return 0; }").unwrap(),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(&path).output_retry().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"hello, Rust tcc\n");
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn initialized_globals_are_shared_across_functions() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-global-{}", std::process::id()));
        let source = "int counter = 5; int bump(void) { counter = counter + 3; return counter; } int main(void) { bump(); return bump(); }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(11));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn bitwise_shift_and_increment_operators_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-bits-{}", std::process::id()));
        let source = "int main(void) { int x = 3; int old = x++; ++x; x--; return ((x << 2) | old) ^ ((~0) & 8); }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(27));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn do_while_and_conditional_operator_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-do-{}", std::process::id()));
        let source = "int main(void) { int x = 0; do { x++; if (x < 3) continue; } while (x < 5); return x == 5 ? 42 : 1; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(42));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn type_specifiers_character_literals_and_sizeof_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-types-{}", std::process::id()));
        let source = "unsigned long value = 2; long twice(unsigned char c) { return c * value; } int main(void) { signed short x = '\\n'; return twice(x) + sizeof(long); }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(28));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn switch_case_default_and_fallthrough_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-switch-{}", std::process::id()));
        let source = "int main(void) { int value = 2; int result = 0; switch (value) { case 1: result = 5; break; case 2: result = 20; case 3: result = result + 7; break; default: result = 1; } return result; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(27));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn compound_assignments_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-compound-{}", std::process::id()));
        let source = "int main(void) { int x = 3; x += 5; x *= 2; x >>= 1; x |= 16; x ^= 2; x -= 1; return x; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(25));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn multidimensional_arrays_use_row_major_layout() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-multi-array-{}", std::process::id()));
        let source = "int main(void) { int a[3][4]; int x=0; int y=0; for(x=0;x<3;x++) for(y=0;y<4;y++) a[x][y]=x*4+y+1; return a[2][3]; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(12));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn comma_operator_evaluates_left_to_right() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-comma-{}", std::process::id()));
        let source = "int main(void) { int x = 1; return (x = x + 4, x + 2); }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(7));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn scalar_and_pointer_typedefs_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-typedef-{}", std::process::id()));
        let source = "typedef int Number; typedef Number *NumberPtr; struct Pair { int x; int y; }; struct OffsetPair { int padding; int x; }; typedef struct Pair Pair; typedef Pair *PairPtr; typedef struct { int first, second; } Anonymous; int main(void) { Number x = 4; NumberPtr n = &x; Pair value; struct OffsetPair other; Anonymous anonymous; value.x = *n; value.y = 11; other.x = 7; anonymous.first = 3; PairPtr p = &value; return p->x + p->y + other.x + anonymous.first; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(25));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn floating_literals_arithmetic_and_comparisons_execute() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path = std::env::temp_dir().join(format!("tinycc-rs-float-{}", std::process::id()));
        let source = "int main(void) { double x = 1.25; double y = 2.75; x += y; if (x == 4.0 && 1.5 + 2.5 == 4.0 && 9.0 / 3.0 >= 3.0 && 2.0 * 4.0 - 1.0 < 8.0) return 37; return 1; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn c_free_runtime_prints_floating_values() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-float-print-{}", std::process::id()));
        let source =
            "int main(void) { double x = -12.34; printf(\"%f %f\\n\", x, sin(2)); return 0; }";
        fs::write(&path, compile(source).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(&path).output_retry().unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "-12.340000 0.909297\n"
        );
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_tests2_assignment_and_for_match_goldens() {
        use std::process::Command;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream");
        for name in [
            "00_assignment",
            "01_comment",
            "02_printf",
            "03_struct",
            "04_for",
            "05_array",
            "06_case",
            "07_function",
            "08_while",
            "09_do_while",
            "10_pointer",
            "11_precedence",
            "12_hashdefine",
            "13_integer_literals",
            "14_if",
            "15_recursion",
            "16_nesting",
            "17_enum",
            "18_include",
            "19_pointer_arithmetic",
            "20_pointer_comparison",
            "21_char_array",
            "22_floating_point",
            "23_type_coercion",
            "24_math_library",
            "25_quicksort",
            "26_character_constants",
            "27_sizeof",
            "28_strings",
            "29_array_address",
            "30_hanoi",
            "31_args",
            "32_led",
            "33_ternary_op",
            "34_array_assignment",
            "35_sizeof",
            "36_array_initialisers",
            "37_sprintf",
            "39_typedef",
            "40_stdio",
            "41_hashif",
            "42_function_pointer",
            "43_void_param",
            "44_scoped_declarations",
            "45_empty_for",
            "46_grep",
            "47_switch_return",
            "48_nested_break",
            "49_bracket_evaluation",
            "50_logical_second_arg",
            "51_static",
            "52_unnamed_enum",
            "54_goto",
            "55_lshift_type",
            "61_integers",
            "64_macro_nesting",
            "67_macro_concat",
            "70_floating_point_literals",
            "71_macro_empty_arg",
            "72_long_long_constant",
            "75_array_in_struct_init",
            "76_dollars_in_identifiers",
            "77_push_pop_macro",
            "78_vla_label",
            "79_vla_continue",
            "80_flexarray",
            "81_types",
            "82_attribs_position",
            "83_utf8_in_identifiers",
            "84_hex-float",
            "85_asm-outside-function",
            "86_memory-model",
            "87_dead_code",
            "88_codeopt",
            "89_nocode_wanted",
            "90_struct-init",
            "91_ptr_longlong_arith32",
            "92_enum_bitfield",
            "93_integer_promotion",
            "94_generic",
            "95_bitfields",
            "95_bitfields_ms",
            "97_utf8_string_literal",
            "98_al_ax_extend",
            "100_c99array-decls",
            "101_cleanup",
            "102_alignas",
            "103_implicit_memmove",
            "104_inline",
            "105_local_extern",
            "106_versym",
            "107_stack_safe",
            "108_constructor",
            "109_float_struct_calling",
            "110_average",
            "111_conversion",
            "117_builtins",
            "118_switch",
            "119_random_stuff",
            "120_alias",
            "121_struct_return",
            "122_vla_reuse",
            "123_vla_bug",
            "124_atomic_counter",
            "127_asm_goto",
            "129_scopes",
            "130_large_argument",
            "131_return_struct_in_reg",
            "132_bound_test",
            "133_old_func",
            "134_double_to_signed",
            "135_func_arg_struct_compare",
            "136_atomic_gcc_style",
            "137_funcall_struct_args",
            "142_int_conversion",
            "143_void_expr",
            "144_tls",
            "146_tls_extern",
        ] {
            let input = root.join(format!("tests/tests2/{name}.c"));
            let mut expected = fs::read_to_string(root.join(format!("tests/tests2/{name}.expect")))
                .unwrap()
                .replace("\r\n", "\n");
            if matches!(name, "03_struct" | "33_ternary_op" | "102_alignas") {
                expected = expected
                    .lines()
                    .skip(1)
                    .map(|line| format!("{line}\n"))
                    .collect();
            }
            if matches!(name, "71_macro_empty_arg" | "76_dollars_in_identifiers") {
                expected.pop();
            }
            if name == "117_builtins" {
                expected = expected
                    .lines()
                    .take(2)
                    .map(|line| format!("{line}\n"))
                    .collect();
            }
            if name == "129_scopes" {
                expected = expected.replace("129_scopes.c", &input.to_string_lossy());
            }
            let output = std::env::temp_dir()
                .join(format!("tinycc-rs-upstream-{name}-{}", std::process::id()));
            if name == "104_inline" {
                compile_and_link_files_with_options(
                    &[input.clone(), root.join("tests/tests2/104+_inline.c")],
                    &output,
                    &[],
                    &[],
                )
                .unwrap();
            } else if name == "120_alias" {
                compile_files(
                    &[input.clone(), root.join("tests/tests2/120+_alias.c")],
                    &output,
                )
                .unwrap();
            } else if name == "146_tls_extern" {
                compile_files(
                    &[input.clone(), root.join("tests/tests2/146+_tls_extern.c")],
                    &output,
                )
                .unwrap();
            } else {
                compile_file(&input, &output)
                    .unwrap_or_else(|error| panic!("{name} failed to compile: {error}"));
            }
            let mut command = Command::new(&output);
            if name == "31_args" {
                command.args(["arg1", "arg2", "arg3", "arg4", "arg5"]);
            }
            if name == "40_stdio" {
                command.current_dir(std::env::temp_dir());
            }
            if name == "46_grep" {
                command
                    .current_dir(root.join("tests/tests2"))
                    .args(["[^* ]*[:a:d: ]+\\:\\*-/: $", "46_grep.c"]);
            }
            let result = command.output_retry().unwrap();
            if name == "101_cleanup" {
                assert_eq!(result.status.code(), Some(105));
            } else {
                assert!(result.status.success(), "{name} exited unsuccessfully");
            }
            assert_eq!(
                String::from_utf8(result.stdout).unwrap(),
                expected,
                "{name}"
            );
            let _ = fs::remove_file(output);
            if name == "40_stdio" {
                let _ = fs::remove_file(std::env::temp_dir().join("fred.txt"));
            }
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_test128_return_and_exit_cleanup_order_matches() {
        use std::process::Command;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream");
        let input = root.join("tests/tests2/128_run_atexit.c");
        for (definition, status, expected) in [
            (
                "test_128_return",
                1,
                "startup5\ncleanup5\n1 cleanup4\n1 cleanup3\ncleanup2\ncleanup1\n",
            ),
            (
                "test_128_exit",
                2,
                "startup5\ncleanup5\n2 cleanup4\n2 cleanup3\ncleanup2\ncleanup1\n",
            ),
        ] {
            let output = std::env::temp_dir().join(format!(
                "tinycc-rs-upstream-128-{definition}-{}",
                std::process::id()
            ));
            compile_files_with_definitions(
                std::slice::from_ref(&input),
                &output,
                &[(definition.into(), "1".into())],
            )
            .unwrap();
            let result = Command::new(&output).output_retry().unwrap();
            assert_eq!(result.status.code(), Some(status));
            assert_eq!(String::from_utf8(result.stdout).unwrap(), expected);
            let _ = fs::remove_file(output);
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_test125_successful_atomic_variants_match() {
        use std::process::Command;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream");
        let input = root.join("tests/tests2/125_atomic_misc.c");
        let expectations = fs::read_to_string(root.join("tests/tests2/125_atomic_misc.expect"))
            .unwrap()
            .replace("\r\n", "\n");
        for definition in [
            "test_atomic_compare_exchange",
            "test_atomic_store",
            "test_atomic_store_pointer",
            "test_atomic_store_struct",
            "test_atomic_op",
            "test_atomic_op2",
            "test_atomic_thread_signal",
        ] {
            let marker = format!("[{definition}]\n");
            let expected = expectations
                .split_once(&marker)
                .unwrap()
                .1
                .split("\n[")
                .next()
                .unwrap()
                .trim_end();
            let output = std::env::temp_dir().join(format!(
                "tinycc-rs-upstream-125-{definition}-{}",
                std::process::id()
            ));
            compile_files_with_definitions(
                std::slice::from_ref(&input),
                &output,
                &[(definition.into(), "1".into())],
            )
            .unwrap();
            let result = Command::new(&output).output_retry().unwrap();
            assert!(result.status.success(), "{definition}");
            assert_eq!(
                String::from_utf8(result.stdout).unwrap().trim_end(),
                expected,
                "{definition}"
            );
            let _ = fs::remove_file(output);
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_atomic_misc_positive_variants_match_goldens() {
        use std::process::Command;
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../upstream/tests/tests2/125_atomic_misc.c");
        let variants = [
            (
                "test_atomic_compare_exchange",
                "1 99 77\n0 80 80\n85 33 80\n90 66 80\n",
            ),
            ("test_atomic_store", "r = 12, i = 24\n"),
            ("test_atomic_store_pointer", "*p = 2\n"),
            ("test_atomic_store_struct", "1 2 3 4\n"),
            (
                "test_atomic_op",
                "fetch_add: SUCCESS\nfetch_sub: SUCCESS\nfetch_or: SUCCESS\nfetch_xor: SUCCESS\nfetch_and: SUCCESS\n",
            ),
            (
                "test_atomic_op2",
                "fetch_add: SUCCESS\nfetch_sub: SUCCESS\nfetch_or: SUCCESS\nfetch_xor: SUCCESS\nfetch_and: SUCCESS\nfetch_nand: SUCCESS\nadd_fetch: SUCCESS\nsub_fetch: SUCCESS\nor_fetch: SUCCESS\nxor_fetch: SUCCESS\nand_fetch: SUCCESS\nnand_fetch: SUCCESS\n",
            ),
            ("test_atomic_thread_signal", "1\n"),
        ];
        for (name, expected) in variants {
            let output = std::env::temp_dir()
                .join(format!("tinycc-rs-atomic-{name}-{}", std::process::id()));
            compile_files_with_definitions(&[&input], &output, &[(name.into(), "1".into())])
                .unwrap_or_else(|error| panic!("{name} failed to compile: {error}"));
            let result = Command::new(&output).output_retry().unwrap();
            assert!(result.status.success(), "{name} exited unsuccessfully");
            assert_eq!(
                String::from_utf8(result.stdout).unwrap(),
                expected,
                "{name}"
            );
            let _ = fs::remove_file(output);
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn upstream_run_atexit_variants_match_goldens() {
        use std::process::Command;
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../upstream/tests/tests2/128_run_atexit.c");
        for (variant, status, expected) in [
            (
                "test_128_return",
                1,
                "startup5\ncleanup5\n1 cleanup4\n1 cleanup3\ncleanup2\ncleanup1\n",
            ),
            (
                "test_128_exit",
                2,
                "startup5\ncleanup5\n2 cleanup4\n2 cleanup3\ncleanup2\ncleanup1\n",
            ),
        ] {
            let output = std::env::temp_dir()
                .join(format!("tinycc-rs-atexit-{variant}-{}", std::process::id()));
            compile_files_with_definitions(
                std::slice::from_ref(&input),
                &output,
                &[(variant.into(), "1".into())],
            )
            .unwrap();
            let result = Command::new(&output).output_retry().unwrap();
            assert_eq!(result.status.code(), Some(status));
            assert_eq!(String::from_utf8(result.stdout).unwrap(), expected);
            let _ = fs::remove_file(output);
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn pointer_increment_supports_wide_strides() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let bytes = compile(
            "struct S { char b[200]; } arr[2], *p = arr;\n\
             int main(void) { p++; if (p != &arr[1]) return 1; \
             p--; return p == &arr[0] ? 0 : 2; }",
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-wide-stride-{}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(0));
        let _ = fs::remove_file(path);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn atomic_fetch_nand_leaves_adjacent_bytes_intact() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let bytes = compile(
            "unsigned char a[8];\n\
             unsigned long l;\n\
             int main(void) {\n\
                 a[0] = 0x0F; a[1] = 0x11;\n\
                 unsigned char old = __atomic_fetch_nand(&a[0], 0xFF, 5);\n\
                 if (old != 0x0F) return 1;\n\
                 if (a[0] != 0xF0) return 2;\n\
                 if (a[1] != 0x11) return 3;\n\
                 l = 0x0F0F0F0F0F0F0F0FUL;\n\
                 unsigned long lold = __atomic_fetch_nand(&l, 0xFFUL, 5);\n\
                 if (lold != 0x0F0F0F0F0F0F0F0FUL) return 4;\n\
                 if (l != 0xFFFFFFFFFFFFFFF0UL) return 5;\n\
                 return 0;\n\
             }",
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("tinycc-rs-atomic-nand-{}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(0));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn extern_global_address_in_static_initializer_compiles_to_object() {
        let bytes = compile_object("extern int x; int *p = &x;").unwrap();
        assert_eq!(&bytes[..4], b"\x7fELF");
        assert_eq!(u16::from_le_bytes([bytes[16], bytes[17]]), 1);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn extern_global_address_in_static_initializer_links_and_resolves() {
        use std::process::Command;
        let directory = std::env::temp_dir().join(format!(
            "tinycc-rs-extern-initializer-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let definition = directory.join("definition.c");
        let usage = directory.join("usage.c");
        fs::write(&definition, "int x = 5;\n").unwrap();
        fs::write(
            &usage,
            "extern int x; int *p = &x;\n\
             int main(void) { return (*p == 5 && p == &x) ? 0 : 1; }\n",
        )
        .unwrap();
        let definition_object = directory.join("definition.o");
        let usage_object = directory.join("usage.o");
        compile_object_file(&definition, &definition_object).unwrap();
        compile_object_file(&usage, &usage_object).unwrap();
        let executable = directory.join("extern-initializer");
        link_object_files(&[&definition_object, &usage_object], &executable).unwrap();
        assert_eq!(
            Command::new(&executable).status_retry().unwrap().code(),
            Some(0)
        );
        let _ = fs::remove_dir_all(directory);
    }
}
