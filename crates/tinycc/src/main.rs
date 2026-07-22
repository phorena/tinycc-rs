use std::{
    env, fs,
    path::PathBuf,
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("tinycc-rs: {message}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<u8, String> {
    let mut args = env::args_os().skip(1);
    let mut output: Option<PathBuf> = None;
    let mut object = false;
    let mut preprocess = false;
    let mut run_source: Option<PathBuf> = None;
    let mut run_arguments = Vec::new();
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut definitions = Vec::new();
    let mut undefinitions = Vec::new();
    let mut include_paths = Vec::new();
    let mut library_paths = Vec::new();
    let mut libraries = Vec::new();
    let mut standard_version: Option<String> = None;
    let mut pthread = false;
    while let Some(arg) = args.next() {
        if arg == "-c" {
            object = true;
        } else if arg == "-E" {
            preprocess = true;
        } else if arg == "-run" {
            run_source = Some(args.next().ok_or("missing source after -run")?.into());
            run_arguments.extend(args);
            break;
        } else if arg == "-o" {
            output = Some(args.next().ok_or("missing argument after -o")?.into());
        } else if arg == "-D" {
            let definition = args.next().ok_or("missing macro after -D")?;
            set_definition(
                &mut definitions,
                &mut undefinitions,
                parse_definition(&definition.to_string_lossy())?,
            );
        } else if let Some(definition) = arg.to_string_lossy().strip_prefix("-D") {
            set_definition(
                &mut definitions,
                &mut undefinitions,
                parse_definition(definition)?,
            );
        } else if arg == "-U" {
            let name = args.next().ok_or("missing macro after -U")?;
            set_undefinition(
                &mut definitions,
                &mut undefinitions,
                parse_macro_name(&name.to_string_lossy())?,
            );
        } else if let Some(name) = arg.to_string_lossy().strip_prefix("-U") {
            set_undefinition(
                &mut definitions,
                &mut undefinitions,
                parse_macro_name(name)?,
            );
        } else if arg == "-I" {
            include_paths.push(PathBuf::from(args.next().ok_or("missing path after -I")?));
        } else if let Some(path) = arg.to_string_lossy().strip_prefix("-I") {
            if path.is_empty() {
                return Err("missing path after -I".into());
            }
            include_paths.push(PathBuf::from(path));
        } else if arg == "-L" {
            library_paths.push(PathBuf::from(args.next().ok_or("missing path after -L")?));
        } else if let Some(path) = arg.to_string_lossy().strip_prefix("-L") {
            if path.is_empty() {
                return Err("missing path after -L".into());
            }
            library_paths.push(PathBuf::from(path));
        } else if arg == "-l" {
            libraries.push(
                args.next()
                    .ok_or("missing library name after -l")?
                    .to_string_lossy()
                    .into_owned(),
            );
        } else if let Some(name) = arg.to_string_lossy().strip_prefix("-l") {
            if name.is_empty() {
                return Err("missing library name after -l".into());
            }
            libraries.push(name.into());
        } else if let Some(standard) = arg.to_string_lossy().strip_prefix("-std=") {
            standard_version = Some(
                match standard {
                    "c11" | "gnu11" => "201112L",
                    _ => "199901L",
                }
                .into(),
            );
        } else if arg == "-pthread" {
            pthread = true;
        } else if arg == "--version" || arg == "-v" {
            println!("tinycc-rs 0.1.0 (all-Rust x86_64 Linux)");
            return Ok(0);
        } else if arg == "-h" || arg == "--help" {
            println!(
                "usage: tinycc-rs [-E|-c] [-D name[=value]] [-U name] [-I path] [-L path] [-l name] [-o output] input...\n  -E  preprocess only\n  -c  emit ELF relocatable object"
            );
            return Ok(0);
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!("unsupported option {}", arg.to_string_lossy()));
        } else {
            inputs.push(PathBuf::from(arg));
        }
    }
    if let Some(version) = standard_version
        && !undefinitions.iter().any(|name| name == "__STDC_VERSION__")
        && !definitions
            .iter()
            .any(|(name, _)| name == "__STDC_VERSION__")
    {
        definitions.push(("__STDC_VERSION__".into(), version));
    }
    if pthread
        && !undefinitions.iter().any(|name| name == "_REENTRANT")
        && !definitions.iter().any(|(name, _)| name == "_REENTRANT")
    {
        definitions.push(("_REENTRANT".into(), "1".into()));
    }
    let resolved_libraries = resolve_libraries(&library_paths, &libraries)?;
    if let Some(source) = run_source {
        let executable = env::temp_dir().join(format!("tinycc-rs-run-{}", std::process::id()));
        if resolved_libraries.is_empty() {
            tinycc::compile_files_with_macro_options(
                &[source],
                &executable,
                &definitions,
                &undefinitions,
                &include_paths,
            )
            .map_err(|error| error.to_string())?;
        } else {
            let mut run_inputs = vec![source];
            run_inputs.extend(resolved_libraries);
            tinycc::compile_and_link_files_with_macro_options(
                &run_inputs,
                &executable,
                &definitions,
                &undefinitions,
                &include_paths,
            )
            .map_err(|error| error.to_string())?;
        }
        let status = Command::new(&executable)
            .args(run_arguments)
            .status()
            .map_err(|error| format!("cannot run generated program: {error}"));
        let _ = fs::remove_file(&executable);
        let status = status?;
        return Ok(status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1));
    }
    inputs.extend(resolved_libraries);
    if inputs.is_empty() {
        return Err("no input files".into());
    }

    if preprocess {
        let mut text = String::new();
        for input in &inputs {
            text.push_str(
                &tinycc::preprocess_file_with_macro_options(
                    input,
                    &definitions,
                    &undefinitions,
                    &include_paths,
                )
                .map_err(|error| error.to_string())?,
            );
        }
        if let Some(output) = output {
            fs::write(output, text).map_err(|error| error.to_string())?;
        } else {
            print!("{text}");
        }
        return Ok(0);
    }

    if object {
        if inputs.len() > 1 && output.is_some() {
            return Err("cannot use -o with -c and multiple input files".into());
        }
        for input in &inputs {
            let output = output.clone().unwrap_or_else(|| input.with_extension("o"));
            tinycc::compile_object_file_with_macro_options(
                input,
                &output,
                &definitions,
                &undefinitions,
                &include_paths,
            )
            .map_err(|error| error.to_string())?;
        }
    } else {
        let output = output.unwrap_or_else(|| PathBuf::from("a.out"));
        if inputs.iter().all(|input| {
            !input
                .extension()
                .is_some_and(|extension| matches!(extension.to_str(), Some("o" | "a")))
        }) {
            tinycc::compile_files_with_macro_options(
                &inputs,
                &output,
                &definitions,
                &undefinitions,
                &include_paths,
            )
            .map_err(|error| error.to_string())?;
        } else {
            tinycc::compile_and_link_files_with_macro_options(
                &inputs,
                &output,
                &definitions,
                &undefinitions,
                &include_paths,
            )
            .map_err(|error| error.to_string())?;
        }
    }
    Ok(0)
}

fn resolve_libraries(paths: &[PathBuf], names: &[String]) -> Result<Vec<PathBuf>, String> {
    names
        .iter()
        .map(|name| {
            let filename = format!("lib{name}.a");
            paths
                .iter()
                .map(|path| path.join(&filename))
                .find(|path| path.is_file())
                .ok_or_else(|| format!("cannot find static library {filename}"))
        })
        .collect()
}

fn parse_definition(definition: &str) -> Result<(String, String), String> {
    let (name, value) = definition.split_once('=').unwrap_or((definition, "1"));
    let valid = if let Some((macro_name, parameters)) = name.split_once('(') {
        name.ends_with(')')
            && valid_macro_identifier(macro_name)
            && valid_macro_parameters(&parameters[..parameters.len().saturating_sub(1)])
    } else {
        valid_macro_identifier(name)
    };
    if !valid {
        return Err(format!("invalid macro definition {definition}"));
    }
    Ok((name.into(), value.into()))
}

fn valid_macro_identifier(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().enumerate().all(|(index, byte)| {
            byte == b'_'
                || if index == 0 {
                    byte.is_ascii_alphabetic()
                } else {
                    byte.is_ascii_alphanumeric()
                }
        })
}

fn valid_macro_parameters(parameters: &str) -> bool {
    if parameters.trim().is_empty() {
        return true;
    }
    let mut variadic = false;
    let mut names = std::collections::BTreeSet::new();
    for parameter in parameters.split(',').map(str::trim) {
        if variadic {
            return false;
        }
        let name = if parameter == "..." {
            variadic = true;
            "__VA_ARGS__"
        } else if let Some(name) = parameter.strip_suffix("...") {
            variadic = true;
            name.trim()
        } else {
            parameter
        };
        if !valid_macro_identifier(name) || !names.insert(name) {
            return false;
        }
    }
    true
}

fn parse_macro_name(name: &str) -> Result<String, String> {
    if !valid_macro_identifier(name) {
        return Err(format!("invalid macro name {name}"));
    }
    Ok(name.into())
}

fn macro_definition_name(definition: &str) -> &str {
    definition
        .split_once('(')
        .map_or(definition, |(name, _)| name)
}

fn set_definition(
    definitions: &mut Vec<(String, String)>,
    undefinitions: &mut Vec<String>,
    definition: (String, String),
) {
    let name = macro_definition_name(&definition.0);
    definitions.retain(|(defined, _)| macro_definition_name(defined) != name);
    undefinitions.retain(|undefined| undefined != name);
    definitions.push(definition);
}

fn set_undefinition(
    definitions: &mut Vec<(String, String)>,
    undefinitions: &mut Vec<String>,
    name: String,
) {
    definitions.retain(|(defined, _)| macro_definition_name(defined) != name);
    undefinitions.retain(|undefined| undefined != &name);
    undefinitions.push(name);
}

#[cfg(test)]
mod tests {
    use super::{parse_definition, resolve_libraries};
    use std::{fs, path::PathBuf};

    #[test]
    fn parses_command_line_macro_definitions() {
        assert_eq!(
            parse_definition("FEATURE").unwrap(),
            ("FEATURE".into(), "1".into())
        );
        assert_eq!(
            parse_definition("LIMIT=42").unwrap(),
            ("LIMIT".into(), "42".into())
        );
        assert_eq!(
            parse_definition("APPLY(value)=((value) * 2)").unwrap(),
            ("APPLY(value)".into(), "((value) * 2)".into())
        );
        assert!(parse_definition("FIRST(head,...)=head").is_ok());
        assert!(parse_definition("GNU(head,tail...)=head").is_ok());
        assert!(parse_definition("BAD(...,tail)=tail").is_err());
        assert!(parse_definition("BAD(value,value)=value").is_err());
        assert!(parse_definition("9INVALID").is_err());
    }

    #[test]
    fn resolves_static_libraries_from_search_paths() {
        let directory =
            std::env::temp_dir().join(format!("tinycc-rs-library-path-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let library = directory.join("libanswer.a");
        fs::write(&library, b"!<arch>\n").unwrap();
        assert_eq!(
            resolve_libraries(std::slice::from_ref(&directory), &["answer".into()]).unwrap(),
            vec![library]
        );
        assert!(resolve_libraries(&[PathBuf::from("missing")], &["answer".into()]).is_err());
        let _ = fs::remove_dir_all(directory);
    }
}
