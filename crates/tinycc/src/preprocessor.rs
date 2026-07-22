use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use crate::Error;

const DISABLED_MACRO_START: char = '\u{1c}';
const DISABLED_MACRO_END: char = '\u{1d}';
const VARIADIC_PARAMETER_PREFIX: char = '\u{1b}';
const TOKEN_PASTE_MARKER: char = '\u{1a}';
const MACRO_BOUNDARY: char = '\u{19}';
const MISSING_VARIADIC_ARGUMENT: &str = "\u{18}";

pub fn preprocess_file(path: &Path) -> Result<String, Error> {
    preprocess_file_with_definitions(path, &[])
}

pub fn preprocess_file_with_definitions(
    path: &Path,
    definitions: &[(String, String)],
) -> Result<String, Error> {
    preprocess_file_with_options(path, definitions, &[])
}

pub fn preprocess_file_with_options(
    path: &Path,
    definitions: &[(String, String)],
    include_paths: &[PathBuf],
) -> Result<String, Error> {
    preprocess_file_with_macro_options(path, definitions, &[], include_paths)
}

pub fn preprocess_file_with_macro_options(
    path: &Path,
    definitions: &[(String, String)],
    undefinitions: &[String],
    include_paths: &[PathBuf],
) -> Result<String, Error> {
    let mut processor = Processor {
        definitions: BTreeMap::new(),
        functions: BTreeMap::new(),
        include_stack: Vec::new(),
        pragma_once: BTreeSet::new(),
        macro_stacks: BTreeMap::new(),
        counter: 0,
        include_paths: include_paths.to_vec(),
    };
    processor.definitions.insert("NULL".into(), "0".into());
    processor.definitions.insert("EOF".into(), "-1".into());
    processor
        .definitions
        .insert("__TINYC__".into(), "928".into());
    processor.definitions.insert("__LP64__".into(), "1".into());
    processor.definitions.insert("_LP64".into(), "1".into());
    processor.definitions.insert("__linux__".into(), "1".into());
    processor
        .definitions
        .insert("__x86_64__".into(), "1".into());
    for (name, value) in [
        ("__STDC__", "1"),
        ("__STDC_HOSTED__", "1"),
        ("__STDC_VERSION__", "199901L"),
        ("__SIZEOF_POINTER__", "8"),
        ("__SIZEOF_LONG__", "8"),
        ("__SIZEOF_INT__", "4"),
        ("__SIZEOF_LONG_LONG__", "8"),
        ("__SIZE_TYPE__", "unsigned long"),
        ("__PTRDIFF_TYPE__", "long"),
        ("__UINTPTR_TYPE__", "unsigned long"),
        ("__INTPTR_TYPE__", "long"),
        ("__INT32_TYPE__", "int"),
        ("__INT64_TYPE__", "long"),
        ("__WCHAR_TYPE__", "int"),
        ("__WINT_TYPE__", "unsigned int"),
        ("__INT_MAX__", "0x7fffffff"),
        ("__LONG_MAX__", "0x7fffffffffffffffL"),
        ("__LONG_LONG_MAX__", "0x7fffffffffffffffLL"),
        ("__CHAR_BIT__", "8"),
        ("__ORDER_LITTLE_ENDIAN__", "1234"),
        ("__ORDER_BIG_ENDIAN__", "4321"),
        ("__BYTE_ORDER__", "__ORDER_LITTLE_ENDIAN__"),
        ("__PRETTY_FUNCTION__", "__FUNCTION__"),
        ("_Nonnull", ""),
        ("_Nullable", ""),
        ("_Nullable_result", ""),
        ("_Null_unspecified", ""),
    ] {
        processor.definitions.insert(name.into(), value.into());
    }
    for name in ["__has_builtin", "__has_feature", "__has_attribute"] {
        processor
            .functions
            .insert(name.into(), (vec!["x".into()], "0".into()));
    }
    processor.functions.insert(
        "__builtin_extract_return_addr".into(),
        (vec!["x".into()], "x".into()),
    );
    for (name, value) in [
        ("_Atomic", ""),
        ("__thread", "__tinycc_thread_local"),
        ("_Thread_local", "__tinycc_thread_local"),
        ("thread_local", "__tinycc_thread_local"),
        ("atomic_flag", "unsigned char"),
        ("atomic_char", "signed char"),
        ("atomic_uchar", "unsigned char"),
        ("atomic_short", "short"),
        ("atomic_ushort", "unsigned short"),
        ("atomic_int", "int"),
        ("atomic_uint", "unsigned int"),
        ("atomic_size_t", "__SIZE_TYPE__"),
        ("pthread_t", "unsigned long"),
        ("pthread_condattr_t", "unsigned long"),
        ("pthread_cond_t", "unsigned long"),
    ] {
        processor.definitions.insert(name.into(), value.into());
    }
    processor
        .definitions
        .insert("UINT16_MAX".into(), "65535".into());
    processor
        .definitions
        .insert("PTHREAD_PROCESS_SHARED".into(), "1".into());
    for (name, value) in [
        ("__ATOMIC_RELAXED", "0"),
        ("__ATOMIC_CONSUME", "1"),
        ("__ATOMIC_ACQUIRE", "2"),
        ("__ATOMIC_RELEASE", "3"),
        ("__ATOMIC_ACQ_REL", "4"),
        ("__ATOMIC_SEQ_CST", "5"),
    ] {
        processor.definitions.insert(name.into(), value.into());
    }
    let base_file = path.to_string_lossy().replace('\\', "\\\\");
    processor
        .definitions
        .insert("__BASE_FILE__".into(), format!("\"{base_file}\""));
    for (name, value) in definitions {
        if let Some((name, parameters)) = command_macro_signature(name) {
            processor.definitions.remove(name);
            processor
                .functions
                .insert(name.into(), (parameters, value.clone()));
        } else {
            processor.functions.remove(name);
            processor.definitions.insert(name.clone(), value.clone());
        }
    }
    if processor
        .definitions
        .get("__STDC_VERSION__")
        .is_some_and(|version| version.trim_end_matches('L').parse::<u64>().unwrap_or(0) >= 201_112)
    {
        for name in [
            "__STDC_NO_ATOMICS__",
            "__STDC_NO_COMPLEX__",
            "__STDC_NO_THREADS__",
            "__STDC_UTF_16__",
            "__STDC_UTF_32__",
        ] {
            processor
                .definitions
                .entry(name.into())
                .or_insert_with(|| "1".into());
        }
    }
    for name in undefinitions {
        processor.definitions.remove(name);
        processor.functions.remove(name);
    }
    processor.file(path)
}

fn command_macro_signature(value: &str) -> Option<(&str, Vec<String>)> {
    let open = value.find('(')?;
    let parameters = value.get(open + 1..value.len().checked_sub(1)?)?;
    value.ends_with(')').then(|| {
        let parameters = if parameters.trim().is_empty() {
            Vec::new()
        } else {
            parameters
                .split(',')
                .map(|parameter| {
                    let parameter = parameter.trim();
                    if parameter == "..." {
                        format!("{VARIADIC_PARAMETER_PREFIX}__VA_ARGS__")
                    } else if let Some(name) = parameter.strip_suffix("...") {
                        format!("{VARIADIC_PARAMETER_PREFIX}{}", name.trim())
                    } else {
                        parameter.into()
                    }
                })
                .collect()
        };
        (&value[..open], parameters)
    })
}

struct Processor {
    definitions: BTreeMap<String, String>,
    functions: BTreeMap<String, (Vec<String>, String)>,
    include_stack: Vec<PathBuf>,
    pragma_once: BTreeSet<PathBuf>,
    macro_stacks: BTreeMap<String, Vec<Option<String>>>,
    counter: usize,
    include_paths: Vec<PathBuf>,
}

#[derive(Clone, Copy)]
struct Conditional {
    parent_active: bool,
    branch_active: bool,
    branch_taken: bool,
    else_seen: bool,
}

impl Processor {
    fn file(&mut self, path: &Path) -> Result<String, Error> {
        let canonical = path.canonicalize().map_err(Error::Io)?;
        if self.pragma_once.contains(&canonical) {
            return Ok(String::new());
        }
        if self.include_stack.len() >= 128 {
            return Err(Error::Unsupported(
                "include nesting exceeds 128 levels".into(),
            ));
        }
        self.include_stack.push(canonical.clone());
        let source = fs::read_to_string(path)?;
        if source.lines().any(|line| line.trim() == "#pragma once") {
            self.pragma_once.insert(canonical.clone());
        }
        let directory = path.parent().unwrap_or_else(|| Path::new("."));
        let file_name = path.to_string_lossy().replace('\\', "\\\\");
        let previous_file = self
            .definitions
            .insert("__FILE__".into(), format!("\"{file_name}\""));
        let result = self.text(&source, directory);
        if let Some(previous) = previous_file {
            self.definitions.insert("__FILE__".into(), previous);
        } else {
            self.definitions.remove("__FILE__");
        }
        self.include_stack.pop();
        result
    }

    fn text(&mut self, source: &str, directory: &Path) -> Result<String, Error> {
        // Translation phase 2 removes escaped physical newlines before
        // directives are recognized, allowing multiline macro definitions.
        const SPLICED_LINE: char = '\u{1e}';
        let source = source.replace("\\\r\n", "\u{1e}").replace("\\\n", "\u{1e}");
        let source = strip_comments(&source);
        let mut output = String::new();
        let mut pending = String::new();
        let mut conditions: Vec<Conditional> = Vec::new();
        let mut physical_line = 1_usize;
        let mut logical_line = 1_usize;
        for line in source.lines() {
            let spliced_lines = line.matches(SPLICED_LINE).count();
            let line = line.replace(SPLICED_LINE, "");
            let line_is_explicitly_redefined = self
                .definitions
                .get("__LINE__")
                .is_some_and(|value| value.parse::<usize>().is_err());
            if !line_is_explicitly_redefined {
                self.definitions
                    .insert("__LINE__".into(), logical_line.to_string());
            }
            let trimmed = line.trim_start();
            let mut line_override = None;
            if let Some(directive) = trimmed.strip_prefix('#') {
                if !pending_macro_invocation(&pending, &self.functions) {
                    self.flush_pending(&mut pending, &mut output)?;
                }
                self.directive(
                    directive.trim_start(),
                    directory,
                    physical_line,
                    &mut conditions,
                    &mut output,
                    &mut line_override,
                )
                .map_err(|error| match error {
                    Error::Syntax { message, .. } => Error::Syntax {
                        offset: physical_line,
                        message,
                    },
                    other => other,
                })?;
            } else if active(&conditions) {
                let line_number = BTreeMap::from([(
                    "__LINE__".into(),
                    self.definitions
                        .get("__LINE__")
                        .cloned()
                        .unwrap_or_else(|| logical_line.to_string()),
                )]);
                pending.push_str(&expand_once(&line, &line_number));
                pending.push('\n');
                if !pending_macro_invocation(&pending, &self.functions) {
                    self.flush_pending(&mut pending, &mut output)?;
                }
            }
            physical_line += spliced_lines + 1;
            logical_line = line_override.unwrap_or(logical_line + spliced_lines + 1);
        }
        if !conditions.is_empty() {
            return Err(Error::Syntax {
                offset: source.len(),
                message: "unterminated conditional directive".into(),
            });
        }
        self.flush_pending(&mut pending, &mut output)?;
        self.definitions.remove("__LINE__");
        Ok(output)
    }

    fn flush_pending(&mut self, pending: &mut String, output: &mut String) -> Result<(), Error> {
        if pending.is_empty() {
            return Ok(());
        }
        let expanded = self.expand(pending);
        let expanded = self.expand_pragma_operators(&expanded)?;
        let source_lines = pending.lines().collect::<Vec<_>>();
        for (index, line) in expanded.lines().enumerate() {
            if !line.trim().is_empty() {
                let preserve_empty_gap = source_lines
                    .get(index)
                    .and_then(|source| top_level_empty_invocation(source, &self.functions))
                    .is_some_and(|name| {
                        render_macro_markers(expand_macro_fragment(
                            &format!("{name}()"),
                            &self.definitions,
                            &self.functions,
                        ))
                        .trim()
                        .is_empty()
                    });
                output.push_str(&collapse_horizontal_whitespace(
                    line.trim_end(),
                    preserve_empty_gap,
                ));
                output.push('\n');
            }
        }
        pending.clear();
        Ok(())
    }

    fn expand_pragma_operators(&mut self, value: &str) -> Result<String, Error> {
        let mut result = value.to_owned();
        for _ in 0..64 {
            let Some(at) = find_identifier_where(&result, "_Pragma", |_| true) else {
                return Ok(result);
            };
            let after = at + "_Pragma".len();
            let open = after
                + result[after..]
                    .bytes()
                    .take_while(u8::is_ascii_whitespace)
                    .count();
            if result.as_bytes().get(open) != Some(&b'(') {
                return Err(Error::Syntax {
                    offset: at,
                    message: "_Pragma requires a parenthesized string".into(),
                });
            }
            let string_start = open
                + 1
                + result[open + 1..]
                    .bytes()
                    .take_while(u8::is_ascii_whitespace)
                    .count();
            let Some(tail) = result
                .get(string_start..)
                .and_then(|tail| tail.strip_prefix('"'))
            else {
                return Err(Error::Syntax {
                    offset: string_start,
                    message: "_Pragma requires a string literal".into(),
                });
            };
            let mut escaped = false;
            let mut close_quote = None;
            for (offset, character) in tail.char_indices() {
                if escaped {
                    escaped = false;
                } else if character == '\\' {
                    escaped = true;
                } else if character == '"' {
                    close_quote = Some(string_start + 1 + offset);
                    break;
                }
            }
            let close_quote = close_quote.ok_or_else(|| Error::Syntax {
                offset: string_start,
                message: "unterminated _Pragma string".into(),
            })?;
            let close = close_quote
                + 1
                + result[close_quote + 1..]
                    .bytes()
                    .take_while(u8::is_ascii_whitespace)
                    .count();
            if result.as_bytes().get(close) != Some(&b')') {
                return Err(Error::Syntax {
                    offset: close,
                    message: "unterminated _Pragma operator".into(),
                });
            }
            let pragma = result[string_start + 1..close_quote]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\");
            let mut replacement = String::new();
            self.directive(
                &format!("pragma {pragma}"),
                Path::new("."),
                0,
                &mut Vec::new(),
                &mut replacement,
                &mut None,
            )?;
            result.replace_range(at..=close, &replacement);
        }
        Err(Error::Unsupported("too many _Pragma operators".into()))
    }

    fn directive(
        &mut self,
        directive: &str,
        directory: &Path,
        physical_line: usize,
        conditions: &mut Vec<Conditional>,
        output: &mut String,
        line_override: &mut Option<usize>,
    ) -> Result<(), Error> {
        let name_end = directive
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .unwrap_or(directive.len());
        let (name, rest) = directive.split_at(name_end);
        match name {
            "define" if active(conditions) => {
                let definition = rest.trim_start();
                let name_end = definition
                    .find(|character: char| {
                        !(character.is_ascii_alphanumeric() || matches!(character, '_' | '$'))
                    })
                    .unwrap_or(definition.len());
                let (symbol, value) = if definition[name_end..].starts_with('(') {
                    let close = definition[name_end + 1..]
                        .find(')')
                        .map(|offset| name_end + 1 + offset)
                        .ok_or_else(|| Error::Syntax {
                            offset: 0,
                            message: "invalid macro parameter list".into(),
                        })?;
                    (&definition[..=close], &definition[close + 1..])
                } else {
                    split_word(definition)
                };
                let value = strip_line_comment(value.trim_start()).trim_end();
                if symbol.is_empty() {
                    return syntax("missing macro name");
                }
                if let Some((name, parameters)) = symbol.split_once('(') {
                    let Some(parameters) = parameters.strip_suffix(')') else {
                        return syntax("invalid macro parameter list");
                    };
                    let parameters = if parameters.trim().is_empty() {
                        Vec::new()
                    } else {
                        parameters
                            .split(',')
                            .map(|item| {
                                let item = item.trim();
                                if item == "..." {
                                    format!("{VARIADIC_PARAMETER_PREFIX}__VA_ARGS__")
                                } else if let Some(name) = item.strip_suffix("...") {
                                    format!("{VARIADIC_PARAMETER_PREFIX}{}", name.trim())
                                } else {
                                    item.to_owned()
                                }
                            })
                            .collect()
                    };
                    let replacement = (parameters.clone(), value.to_owned());
                    if self
                        .functions
                        .get(name)
                        .is_some_and(|existing| existing != &replacement)
                    {
                        self.warn_macro_redefinition(name, physical_line);
                    }
                    self.functions.insert(name.to_owned(), replacement);
                } else {
                    if self
                        .definitions
                        .get(symbol)
                        .is_some_and(|existing| existing != value)
                    {
                        self.warn_macro_redefinition(symbol, physical_line);
                    }
                    self.definitions.insert(symbol.into(), value.into());
                }
            }
            "undef" if active(conditions) => {
                self.definitions.remove(rest.trim());
                self.functions.remove(rest.trim());
            }
            "include" | "include_next" if active(conditions) => {
                let expanded = self.expand(rest.trim());
                let include = expanded.trim();
                let include_next = name == "include_next";
                let search_paths = || {
                    let start = if include_next {
                        self.include_paths
                            .iter()
                            .position(|path| path == directory)
                            .map_or(0, |index| index + 1)
                    } else {
                        0
                    };
                    self.include_paths[start..].iter()
                };
                if let Some((filename, false)) = include_operand(include) {
                    let path = (!include_next)
                        .then(|| directory.join(&filename))
                        .into_iter()
                        .chain(search_paths().map(|path| path.join(&filename)))
                        .find(|path| path.is_file());
                    if let Some(path) = path {
                        output.push_str(&self.file(&path)?);
                    } else if filename == "config.h" {
                        self.definitions
                            .entry("CC_NAME".into())
                            .or_insert_with(|| "CC_tcc".into());
                        self.definitions
                            .entry("GCC_MAJOR".into())
                            .or_insert_with(|| "6".into());
                    } else {
                        return Err(Error::Io(std::io::Error::new(
                            std::io::ErrorKind::NotFound,
                            format!("include file {filename}"),
                        )));
                    }
                } else if let Some((filename, true)) = include_operand(include) {
                    if filename == "stdbool.h" {
                        self.definitions.insert("bool".into(), "_Bool".into());
                        self.definitions.insert("true".into(), "1".into());
                        self.definitions.insert("false".into(), "0".into());
                    }
                    if filename == "signal.h" {
                        for (name, value) in
                            [("SIGUSR1", "10"), ("SIGCHLD", "17"), ("SIG_SETMASK", "2")]
                        {
                            self.definitions
                                .entry(name.into())
                                .or_insert_with(|| value.into());
                        }
                    }
                    if filename == "errno.h" {
                        self.definitions
                            .entry("EINTR".into())
                            .or_insert_with(|| "4".into());
                        self.definitions
                            .entry("errno".into())
                            .or_insert_with(|| "(*__errno_location())".into());
                    }
                    if let Some(path) = self
                        .include_paths
                        .get(
                            if include_next {
                                self.include_paths
                                    .iter()
                                    .position(|path| path == directory)
                                    .map_or(0, |index| index + 1)
                            } else {
                                0
                            }..,
                        )
                        .into_iter()
                        .flatten()
                        .map(|path| path.join(&filename))
                        .find(|path| path.is_file())
                    {
                        output.push_str(&self.file(&path)?);
                    } else if filename == "signal.h" {
                        output.push_str(
                            "struct sigaction { void (*sa_handler)(int); unsigned long sa_flags; void (*sa_restorer)(void); sigset_t sa_mask; };\n",
                        );
                    } else if filename == "stdio.h" {
                        self.definitions.insert("stdin".into(), "0".into());
                        self.definitions.insert("stdout".into(), "1".into());
                        self.definitions.insert("stderr".into(), "2".into());
                    }
                    // Missing standard headers use built-in runtime declarations.
                } else {
                    return syntax("invalid #include operand");
                }
            }
            "line" if active(conditions) => {
                let expanded = self.expand(rest.trim());
                let mut parts = expanded.splitn(2, char::is_whitespace);
                let number = parts
                    .next()
                    .and_then(|value| value.parse::<usize>().ok())
                    .filter(|value| *value != 0)
                    .ok_or_else(|| Error::Syntax {
                        offset: 0,
                        message: "invalid #line number".into(),
                    })?;
                if let Some(file) = parts
                    .next()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    if !(file.starts_with('"') && file.ends_with('"')) {
                        return syntax("invalid #line file name");
                    }
                    self.definitions.insert("__FILE__".into(), file.into());
                }
                *line_override = Some(number);
            }
            "ifdef" | "ifndef" => {
                let parent_active = active(conditions);
                let symbol = rest.trim();
                let defined = self.definitions.contains_key(symbol)
                    || self.functions.contains_key(symbol)
                    || matches!(symbol, "__has_include" | "__has_include_next");
                conditions.push(Conditional {
                    parent_active,
                    branch_active: if name == "ifdef" { defined } else { !defined },
                    branch_taken: if name == "ifdef" { defined } else { !defined },
                    else_seen: false,
                });
            }
            "if" => {
                let parent_active = active(conditions);
                let condition = self.eval_condition(rest.trim(), directory)?;
                conditions.push(Conditional {
                    parent_active,
                    branch_active: condition,
                    branch_taken: condition,
                    else_seen: false,
                });
            }
            "elif" => {
                let condition = self.eval_condition(rest.trim(), directory)?;
                let Some(state) = conditions.last_mut() else {
                    return syntax("#elif without #if");
                };
                if state.else_seen {
                    return syntax("#elif after #else");
                }
                state.branch_active = !state.branch_taken && condition;
                state.branch_taken |= condition;
            }
            "else" => {
                let Some(condition) = conditions.last_mut() else {
                    return syntax("#else without #if");
                };
                if condition.else_seen {
                    return syntax("duplicate #else");
                }
                condition.branch_active = !condition.branch_taken;
                condition.branch_taken = true;
                condition.else_seen = true;
            }
            "endif" => {
                if conditions.pop().is_none() {
                    return syntax("#endif without #if");
                }
            }
            "error" if active(conditions) => {
                let message = self.expand(rest.trim());
                let message = if message.trim().is_empty() {
                    "#error".to_owned()
                } else {
                    format!("#error {}", message.trim())
                };
                return syntax(&message);
            }
            "warning" if active(conditions) => {
                let message = self.expand(rest.trim());
                self.warn(physical_line, message.trim());
            }
            "pragma" if active(conditions) => {
                let pragma = rest.trim();
                if pragma != "once" {
                    if pragma.contains("-mms-bitfields") {
                        output.push_str("__tinycc_pragma_ms_bitfields;\n");
                        return Ok(());
                    }
                    if let Some(argument) = pragma
                        .strip_prefix("pack(")
                        .and_then(|value| value.strip_suffix(')'))
                    {
                        let argument = argument.trim();
                        if argument == "pop" {
                            output.push_str("__tinycc_pragma_pack_pop;\n");
                        } else if let Some(alignment) = argument.strip_prefix("push,") {
                            output.push_str("__tinycc_pragma_pack_push_");
                            output.push_str(alignment.trim());
                            output.push_str(";\n");
                        } else if argument.is_empty() {
                            output.push_str("__tinycc_pragma_pack_reset;\n");
                        } else {
                            output.push_str("__tinycc_pragma_pack_set_");
                            output.push_str(argument);
                            output.push_str(";\n");
                        }
                        return Ok(());
                    }
                    let (push, argument) = if let Some(argument) = pragma.strip_prefix("push_macro")
                    {
                        (true, argument)
                    } else if let Some(argument) = pragma.strip_prefix("pop_macro") {
                        (false, argument)
                    } else {
                        return Ok(());
                    };
                    let name = argument
                        .trim()
                        .strip_prefix('(')
                        .and_then(|value| value.strip_suffix(')'))
                        .map(str::trim)
                        .and_then(|value| value.strip_prefix('"'))
                        .and_then(|value| value.strip_suffix('"'))
                        .ok_or_else(|| Error::Syntax {
                            offset: 0,
                            message: "invalid macro pragma".into(),
                        })?
                        .to_owned();
                    if push {
                        self.macro_stacks
                            .entry(name.clone())
                            .or_default()
                            .push(self.definitions.get(&name).cloned());
                    } else if let Some(value) = self.macro_stacks.get_mut(&name).and_then(Vec::pop)
                    {
                        if let Some(value) = value {
                            self.definitions.insert(name, value);
                        } else {
                            self.definitions.remove(&name);
                        }
                    }
                }
            }
            "" => {}
            _ if !active(conditions) => {}
            _ => {
                return Err(Error::Unsupported(format!(
                    "preprocessor directive #{name}"
                )));
            }
        }
        Ok(())
    }

    fn warn_macro_redefinition(&self, name: &str, line: usize) {
        self.warn(line, &format!("{name} redefined"));
    }

    fn warn(&self, line: usize, message: &str) {
        let file = self
            .include_stack
            .last()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("<source>");
        eprintln!("{file}:{line}: warning: {message}");
    }

    fn eval_condition(&mut self, value: &str, directory: &Path) -> Result<bool, Error> {
        let value = value.trim();
        if value.is_empty() || value.starts_with("//") {
            return Ok(false);
        }
        if self.functions.keys().any(|name| {
            value
                .find(name)
                .is_some_and(|at| value[at + name.len()..].trim_start().starts_with('('))
        }) {
            let expanded = self.expand(value);
            if expanded != value {
                return self.eval_condition(&expanded, directory);
            }
        }
        let value = self.expand_include_probes(value, directory)?;
        Ok(PpExpression::new(self, &value).parse() != PpValue::ZERO)
    }

    fn expand_include_probes(&mut self, value: &str, directory: &Path) -> Result<String, Error> {
        let mut result = value.to_owned();
        for _ in 0..64 {
            let Some((at, name)) = ["__has_include_next", "__has_include"]
                .into_iter()
                .filter_map(|name| {
                    find_identifier_where(&result, name, |at| !is_defined_operand(&result, at))
                        .map(|at| (at, name))
                })
                .min_by_key(|(at, _)| *at)
            else {
                return Ok(result);
            };
            let after_name = at + name.len();
            let open = after_name
                + result[after_name..]
                    .bytes()
                    .take_while(u8::is_ascii_whitespace)
                    .count();
            if result.as_bytes().get(open) != Some(&b'(') {
                return Err(Error::Syntax {
                    offset: at,
                    message: format!("{name} requires a parenthesized header name"),
                });
            }
            let close = result[open + 1..]
                .find(')')
                .map(|offset| open + 1 + offset)
                .ok_or_else(|| Error::Syntax {
                    offset: open,
                    message: format!("unterminated {name}"),
                })?;
            let operand = self
                .expand(result[open + 1..close].trim())
                .trim()
                .to_owned();
            let available = include_operand(&operand).is_some_and(|(filename, system)| {
                let next = name == "__has_include_next";
                if !system
                    && (!next || !self.include_paths.iter().any(|path| path == directory))
                    && directory.join(&filename).is_file()
                {
                    return true;
                }
                let mut paths = self.include_paths.iter();
                if next
                    && let Some(index) =
                        self.include_paths.iter().position(|path| path == directory)
                {
                    paths = self.include_paths[index + 1..].iter();
                }
                paths.any(|path| path.join(&filename).is_file())
            });
            result.replace_range(at..=close, if available { "1" } else { "0" });
        }
        Err(Error::Unsupported(
            "too many nested __has_include operators".into(),
        ))
    }

    fn expand(&mut self, line: &str) -> String {
        let mut current = line.to_owned();
        while let Some(position) = current.find("__COUNTER__") {
            current.replace_range(
                position..position + "__COUNTER__".len(),
                &self.counter.to_string(),
            );
            self.counter += 1;
        }
        for _ in 0..64 {
            let mut next = expand_function_aliases(&current, &self.definitions, &self.functions);
            let mut function_expanded = false;
            for (name, (parameters, body)) in &self.functions {
                let expanded = expand_function(
                    &next,
                    name,
                    parameters,
                    body,
                    &self.definitions,
                    &self.functions,
                    true,
                );
                if expanded != next {
                    current = expanded;
                    function_expanded = true;
                    break;
                }
            }
            if function_expanded {
                continue;
            }
            next = expand_once(&next, &self.definitions);
            if next == current {
                return render_macro_markers(next);
            }
            current = next;
        }
        render_macro_markers(current)
    }
}

fn collapse_horizontal_whitespace(value: &str, preserve_empty_gap: bool) -> String {
    let mut output = String::with_capacity(value.len());
    let mut quoted = None;
    let mut escaped = false;
    let mut whitespace = false;
    for character in value.chars() {
        if let Some(quote) = quoted {
            output.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == quote {
                quoted = None;
            }
        } else if matches!(character, '\'' | '"') {
            if whitespace {
                output.push(' ');
                whitespace = false;
            }
            quoted = Some(character);
            output.push(character);
        } else if character.is_whitespace() {
            whitespace = true;
        } else {
            if whitespace {
                output.push(' ');
                whitespace = false;
            }
            output.push(character);
        }
    }
    if preserve_empty_gap && output.split_whitespace().count() == 2 {
        if let Some(space) = output.find(' ') {
            output.insert(space, ' ');
        }
    }
    output
}

fn top_level_empty_invocation(
    source: &str,
    functions: &BTreeMap<String, (Vec<String>, String)>,
) -> Option<String> {
    let bytes = source.as_bytes();
    let mut at = 0_usize;
    let mut depth = 0_usize;
    let mut quote = None;
    while at < bytes.len() {
        if let Some(active_quote) = quote {
            if bytes[at] == b'\\' {
                at = (at + 2).min(bytes.len());
                continue;
            }
            if bytes[at] == active_quote {
                quote = None;
            }
            at += 1;
            continue;
        }
        if matches!(bytes[at], b'\'' | b'"') {
            quote = Some(bytes[at]);
            at += 1;
            continue;
        }
        if bytes[at].is_ascii_alphabetic() || matches!(bytes[at], b'_' | b'$') {
            let start = at;
            at += 1;
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric() || matches!(bytes[at], b'_' | b'$'))
            {
                at += 1;
            }
            let name = &source[start..at];
            let mut open = at;
            while bytes.get(open).is_some_and(u8::is_ascii_whitespace) {
                open += 1;
            }
            if depth == 0 && functions.contains_key(name) && bytes.get(open) == Some(&b'(') {
                let mut close = open + 1;
                while bytes.get(close).is_some_and(u8::is_ascii_whitespace) {
                    close += 1;
                }
                if bytes.get(close) == Some(&b')') {
                    return Some(name.to_owned());
                }
            }
            continue;
        }
        match bytes[at] {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        at += 1;
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PpValue {
    bits: u64,
    unsigned: bool,
}

impl PpValue {
    const ZERO: Self = Self {
        bits: 0,
        unsigned: false,
    };

    fn boolean(value: bool) -> Self {
        Self {
            bits: u64::from(value),
            unsigned: false,
        }
    }

    fn truthy(self) -> bool {
        self.bits != 0
    }
}

/// Bound on nested parentheses, ternaries, unary operators, and macro
/// expansions in one `#if` expression, so pathological input degrades to a
/// zero value instead of overflowing the stack.
const MAX_PP_EXPRESSION_DEPTH: usize = 512;

struct PpExpression<'a> {
    processor: &'a Processor,
    source: &'a str,
    at: usize,
    depth: usize,
}

impl<'a> PpExpression<'a> {
    fn new(processor: &'a Processor, source: &'a str) -> Self {
        Self {
            processor,
            source,
            at: 0,
            depth: 0,
        }
    }

    fn parse(mut self) -> PpValue {
        self.conditional()
    }

    fn conditional(&mut self) -> PpValue {
        if self.depth >= MAX_PP_EXPRESSION_DEPTH {
            return PpValue::ZERO;
        }
        self.depth += 1;
        let condition = self.logical_or();
        let value = if self.take("?") {
            let yes = self.conditional();
            let _ = self.take(":");
            let no = self.conditional();
            if condition.truthy() { yes } else { no }
        } else {
            condition
        };
        self.depth -= 1;
        value
    }

    fn logical_or(&mut self) -> PpValue {
        let mut value = self.logical_and();
        while self.take("||") {
            value = PpValue::boolean(value.truthy() || self.logical_and().truthy());
        }
        value
    }

    fn logical_and(&mut self) -> PpValue {
        let mut value = self.bit_or();
        while self.take("&&") {
            value = PpValue::boolean(value.truthy() && self.bit_or().truthy());
        }
        value
    }

    fn bit_or(&mut self) -> PpValue {
        let mut value = self.bit_xor();
        while !self.peek("||") && self.take("|") {
            let right = self.bit_xor();
            value = binary_value(value, right, |left, right| left | right);
        }
        value
    }

    fn bit_xor(&mut self) -> PpValue {
        let mut value = self.bit_and();
        while self.take("^") {
            let right = self.bit_and();
            value = binary_value(value, right, |left, right| left ^ right);
        }
        value
    }

    fn bit_and(&mut self) -> PpValue {
        let mut value = self.equality();
        while !self.peek("&&") && self.take("&") {
            let right = self.equality();
            value = binary_value(value, right, |left, right| left & right);
        }
        value
    }

    fn equality(&mut self) -> PpValue {
        let mut value = self.relational();
        loop {
            if self.take("==") {
                value = PpValue::boolean(compare_values(value, self.relational()) == 0);
            } else if self.take("!=") {
                value = PpValue::boolean(compare_values(value, self.relational()) != 0);
            } else {
                return value;
            }
        }
    }

    fn relational(&mut self) -> PpValue {
        let mut value = self.shift();
        loop {
            if self.take("<=") {
                value = PpValue::boolean(compare_values(value, self.shift()) <= 0);
            } else if self.take(">=") {
                value = PpValue::boolean(compare_values(value, self.shift()) >= 0);
            } else if self.take("<") {
                value = PpValue::boolean(compare_values(value, self.shift()) < 0);
            } else if self.take(">") {
                value = PpValue::boolean(compare_values(value, self.shift()) > 0);
            } else {
                return value;
            }
        }
    }

    fn shift(&mut self) -> PpValue {
        let mut value = self.additive();
        loop {
            if self.take("<<") {
                let shift = self.additive().bits as u32 & 63;
                value.bits = value.bits.wrapping_shl(shift);
            } else if self.take(">>") {
                let shift = self.additive().bits as u32 & 63;
                value.bits = if value.unsigned {
                    value.bits.wrapping_shr(shift)
                } else {
                    ((value.bits as i64) >> shift) as u64
                };
            } else {
                return value;
            }
        }
    }

    fn additive(&mut self) -> PpValue {
        let mut value = self.multiplicative();
        loop {
            if self.take("+") {
                let right = self.multiplicative();
                value = binary_value(value, right, u64::wrapping_add);
            } else if self.take("-") {
                let right = self.multiplicative();
                value = binary_value(value, right, u64::wrapping_sub);
            } else {
                return value;
            }
        }
    }

    fn multiplicative(&mut self) -> PpValue {
        let mut value = self.unary();
        loop {
            if self.take("*") {
                let right = self.unary();
                value = binary_value(value, right, u64::wrapping_mul);
            } else if self.take("/") {
                let right = self.unary();
                value = divide_values(value, right, false);
            } else if self.take("%") {
                let right = self.unary();
                value = divide_values(value, right, true);
            } else {
                return value;
            }
        }
    }

    fn unary(&mut self) -> PpValue {
        if self.depth >= MAX_PP_EXPRESSION_DEPTH {
            return PpValue::ZERO;
        }
        self.depth += 1;
        let value = self.unary_operator();
        self.depth -= 1;
        value
    }

    fn unary_operator(&mut self) -> PpValue {
        if self.take("!") {
            PpValue::boolean(!self.unary().truthy())
        } else if self.take("~") {
            let value = self.unary();
            PpValue {
                bits: !value.bits,
                unsigned: value.unsigned,
            }
        } else if self.take("-") {
            let value = self.unary();
            PpValue {
                bits: value.bits.wrapping_neg(),
                unsigned: value.unsigned,
            }
        } else if self.take("+") {
            self.unary()
        } else {
            self.primary()
        }
    }

    fn primary(&mut self) -> PpValue {
        self.space();
        if self.take("(") {
            let value = self.conditional();
            let _ = self.take(")");
            return value;
        }
        if self.source.as_bytes().get(self.at) == Some(&b'\'') {
            self.at += 1;
            let value = self.source.as_bytes().get(self.at).copied().unwrap_or(0);
            self.at += usize::from(self.at < self.source.len());
            let _ = self.take("'");
            return PpValue {
                bits: u64::from(value),
                unsigned: false,
            };
        }
        if self
            .source
            .as_bytes()
            .get(self.at)
            .is_some_and(u8::is_ascii_digit)
        {
            return self.number();
        }
        let identifier = self.identifier();
        if identifier.is_empty() {
            self.at = self.at.saturating_add(1);
            return PpValue::ZERO;
        }
        let defined_operator = identifier == "defined"
            || self
                .processor
                .definitions
                .get(identifier)
                .is_some_and(|value| value.trim() == "defined");
        if defined_operator {
            let parenthesized = self.take("(");
            let symbol = self.identifier();
            if parenthesized {
                let _ = self.take(")");
            }
            return PpValue::boolean(
                self.processor.definitions.contains_key(symbol)
                    || self.processor.functions.contains_key(symbol)
                    || matches!(symbol, "__has_include" | "__has_include_next"),
            );
        }
        if let Some(replacement) = self.processor.definitions.get(identifier) {
            // Carry the depth into the nested evaluation so self-referential
            // macros (`#define A A`) bottom out at zero instead of recursing
            // without bound.
            let mut nested = PpExpression::new(self.processor, replacement);
            nested.depth = self.depth;
            return nested.parse();
        }
        PpValue::ZERO
    }

    fn number(&mut self) -> PpValue {
        self.space();
        let start = self.at;
        while self
            .source
            .as_bytes()
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'.'))
        {
            self.at += 1;
        }
        let token = &self.source[start..self.at];
        let digit_end = token
            .find(|character: char| {
                !character.is_ascii_hexdigit() && !matches!(character, 'x' | 'X')
            })
            .unwrap_or(token.len());
        let (digits, suffix) = token.split_at(digit_end);
        let (radix, digits) = if let Some(value) = digits
            .strip_prefix("0x")
            .or_else(|| digits.strip_prefix("0X"))
        {
            (16, value)
        } else if digits.starts_with('0') && digits.len() > 1 {
            (8, &digits[1..])
        } else {
            (10, digits)
        };
        let bits = u64::from_str_radix(digits, radix).unwrap_or(0);
        PpValue {
            bits,
            unsigned: suffix.bytes().any(|byte| matches!(byte, b'u' | b'U'))
                || bits > i64::MAX as u64,
        }
    }

    fn identifier(&mut self) -> &'a str {
        self.space();
        let start = self.at;
        if !self
            .source
            .as_bytes()
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(*byte, b'_' | b'$'))
        {
            return "";
        }
        self.at += 1;
        while self
            .source
            .as_bytes()
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'$'))
        {
            self.at += 1;
        }
        &self.source[start..self.at]
    }

    fn peek(&mut self, token: &str) -> bool {
        self.space();
        // Compare bytes: `at` may sit past the end or inside a multibyte
        // character after skipping an unrecognized byte in `primary`.
        self.source
            .as_bytes()
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(token.as_bytes()))
    }

    fn take(&mut self, token: &str) -> bool {
        if self.peek(token) {
            self.at += token.len();
            true
        } else {
            false
        }
    }

    fn space(&mut self) {
        while self
            .source
            .as_bytes()
            .get(self.at)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.at += 1;
        }
    }
}

fn binary_value(left: PpValue, right: PpValue, operation: fn(u64, u64) -> u64) -> PpValue {
    PpValue {
        bits: operation(left.bits, right.bits),
        unsigned: left.unsigned || right.unsigned,
    }
}

fn compare_values(left: PpValue, right: PpValue) -> i8 {
    use std::cmp::Ordering;
    let ordering = if left.unsigned || right.unsigned {
        left.bits.cmp(&right.bits)
    } else {
        (left.bits as i64).cmp(&(right.bits as i64))
    };
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

fn divide_values(left: PpValue, right: PpValue, remainder: bool) -> PpValue {
    let unsigned = left.unsigned || right.unsigned;
    if right.bits == 0 {
        return PpValue { bits: 0, unsigned };
    }
    let bits = if unsigned {
        if remainder {
            left.bits % right.bits
        } else {
            left.bits / right.bits
        }
    } else if remainder {
        (left.bits as i64).wrapping_rem(right.bits as i64) as u64
    } else {
        (left.bits as i64).wrapping_div(right.bits as i64) as u64
    };
    PpValue { bits, unsigned }
}

fn pending_macro_invocation(
    source: &str,
    functions: &BTreeMap<String, (Vec<String>, String)>,
) -> bool {
    let bytes = source.as_bytes();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    for &byte in bytes {
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == active_quote {
                quote = None;
            }
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
        } else if byte == b'(' {
            depth += 1;
        } else if byte == b')' {
            depth = depth.saturating_sub(1);
        }
    }
    if depth != 0 {
        return true;
    }
    let trimmed = source.trim_end();
    functions.keys().any(|name| {
        trimmed.ends_with(name)
            && trimmed.as_bytes()[..trimmed.len() - name.len()]
                .last()
                .is_none_or(|byte| !(byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'$')))
    })
}

fn expand_function_aliases(
    line: &str,
    definitions: &BTreeMap<String, String>,
    functions: &BTreeMap<String, (Vec<String>, String)>,
) -> String {
    let aliases = definitions
        .iter()
        .filter_map(|(name, replacement)| {
            let target = replacement.trim();
            functions
                .contains_key(target)
                .then_some((name.as_str(), target))
        })
        .collect::<BTreeMap<_, _>>();
    if aliases.is_empty() {
        return line.into();
    }
    let bytes = line.as_bytes();
    let mut output = String::with_capacity(line.len());
    let mut index = 0_usize;
    while index < bytes.len() {
        if matches!(bytes[index], b'"' | b'\'') {
            let quote = bytes[index];
            let start = index;
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    index += 2;
                } else if bytes[index] == quote {
                    index += 1;
                    break;
                } else if bytes[index] >= 0x80 {
                    index += line[index..]
                        .chars()
                        .next()
                        .expect("valid UTF-8 source")
                        .len_utf8();
                } else {
                    index += 1;
                }
            }
            output.push_str(&line[start..index]);
        } else if bytes[index].is_ascii_alphabetic()
            || matches!(bytes[index], b'_' | b'$')
            || bytes[index] >= 0x80
        {
            let start = index;
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric()
                    || matches!(bytes[index], b'_' | b'$')
                    || bytes[index] >= 0x80)
            {
                index += 1;
            }
            let word = &line[start..index];
            let mut cursor = index;
            while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
                cursor += 1;
            }
            if bytes.get(cursor) == Some(&b'(') {
                output.push_str(aliases.get(word).copied().unwrap_or(word));
            } else {
                output.push_str(word);
            }
        } else {
            output.push(bytes[index] as char);
            index += 1;
        }
    }
    output
}

fn include_operand(value: &str) -> Option<(String, bool)> {
    let (value, close, system) = if let Some(value) = value.strip_prefix('"') {
        (value, '"', false)
    } else {
        (value.strip_prefix('<')?, '>', true)
    };
    let end = value.find(close)?;
    value[end + close.len_utf8()..].trim().is_empty().then(|| {
        let filename = if system {
            value[..end]
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect()
        } else {
            value[..end].to_owned()
        };
        (filename, system)
    })
}

fn find_identifier_where(
    value: &str,
    identifier: &str,
    predicate: impl Fn(usize) -> bool,
) -> Option<usize> {
    value.match_indices(identifier).find_map(|(at, _)| {
        let before = value[..at].chars().next_back();
        let after = value[at + identifier.len()..].chars().next();
        let boundary = |character: Option<char>| {
            character.is_none_or(|character| !(character == '_' || character.is_alphanumeric()))
        };
        (boundary(before) && boundary(after) && predicate(at)).then_some(at)
    })
}

fn is_defined_operand(value: &str, at: usize) -> bool {
    let prefix = value[..at].trim_end();
    let prefix = prefix.strip_suffix('(').map_or(prefix, str::trim_end);
    prefix.strip_suffix("defined").is_some_and(|before| {
        before
            .chars()
            .next_back()
            .is_none_or(|ch| !is_identifier_char(ch))
    })
}

fn is_identifier_char(character: char) -> bool {
    character == '_' || character.is_alphanumeric()
}

fn active(conditions: &[Conditional]) -> bool {
    conditions
        .iter()
        .all(|item| item.parent_active && item.branch_active)
}

fn split_word(value: &str) -> (&str, &str) {
    let end = value.find(char::is_whitespace).unwrap_or(value.len());
    (&value[..end], &value[end..])
}

fn expand_once(line: &str, definitions: &BTreeMap<String, String>) -> String {
    expand_objects(line, definitions, &BTreeSet::new())
}

fn expand_objects(
    line: &str,
    definitions: &BTreeMap<String, String>,
    disabled: &BTreeSet<String>,
) -> String {
    let bytes = line.as_bytes();
    let mut output = String::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == DISABLED_MACRO_START as u8 {
            let end = line[index + 1..]
                .find(DISABLED_MACRO_END)
                .map_or(bytes.len(), |offset| index + 1 + offset);
            output.push_str(&line[index..end.min(bytes.len().saturating_sub(1)) + 1]);
            index = end.saturating_add(1);
        } else if matches!(bytes[index], b'"' | b'\'') {
            let quote = bytes[index];
            output.push(quote as char);
            index += 1;
            while index < bytes.len() {
                if bytes[index] >= 0x80 {
                    let character = line[index..].chars().next().expect("valid UTF-8 source");
                    output.push(character);
                    index += character.len_utf8();
                    continue;
                }
                output.push(bytes[index] as char);
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    index += 1;
                    output.push(bytes[index] as char);
                } else if bytes[index] == quote {
                    index += 1;
                    break;
                }
                index += 1;
            }
        } else if bytes[index].is_ascii_alphabetic()
            || matches!(bytes[index], b'_' | b'$')
            || bytes[index] >= 0x80
        {
            let start = index;
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric()
                    || matches!(bytes[index], b'_' | b'$')
                    || bytes[index] >= 0x80)
            {
                index += 1;
            }
            let word = &line[start..index];
            if disabled.contains(word) {
                output.push(DISABLED_MACRO_START);
                output.push_str(word);
                output.push(DISABLED_MACRO_END);
            } else if let Some(replacement) = definitions.get(word) {
                let mut nested_disabled = disabled.clone();
                nested_disabled.insert(word.into());
                let replacement_name = replacement.trim();
                if word.len() > replacement_name.len()
                    && word.starts_with(replacement_name)
                    && replacement_name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
                {
                    nested_disabled.insert(replacement_name.into());
                }
                let replacement = paste_preprocessing_tokens(replacement);
                output.push(MACRO_BOUNDARY);
                output.push_str(&expand_objects(&replacement, definitions, &nested_disabled));
                output.push(MACRO_BOUNDARY);
                if functions_alias_target(&replacement, definitions).is_some()
                    && line[index..].trim_start().starts_with('(')
                {
                    output.push_str(&line[index..]);
                    return output;
                }
            } else {
                output.push_str(word);
            }
        } else {
            output.push(bytes[index] as char);
            index += 1;
        }
    }
    output
}

fn functions_alias_target<'a>(
    replacement: &'a str,
    definitions: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    let mut target = replacement.trim();
    let mut seen = BTreeSet::new();
    while seen.insert(target) {
        let Some(next) = definitions.get(target) else {
            break;
        };
        target = next.trim();
    }
    (!target.is_empty()
        && target.bytes().enumerate().all(|(index, byte)| {
            matches!(byte, b'_' | b'$')
                || if index == 0 {
                    byte.is_ascii_alphabetic()
                } else {
                    byte.is_ascii_alphanumeric()
                }
        }))
    .then_some(target)
}

fn paste_preprocessing_tokens(value: &str) -> String {
    let mut pasted = String::new();
    let mut rest = value;
    while let Some(position) = rest.find("##") {
        pasted.push_str(rest[..position].trim_end());
        rest = rest[position + 2..].trim_start();
    }
    pasted.push_str(rest);
    pasted
}

fn render_macro_markers(value: String) -> String {
    let value = value
        .chars()
        .filter(|character| !matches!(*character, DISABLED_MACRO_START | DISABLED_MACRO_END))
        .collect::<String>();
    let mut output = String::with_capacity(value.len());
    let mut rest = value.as_str();
    while let Some(position) = rest.find(MACRO_BOUNDARY) {
        output.push_str(&rest[..position]);
        rest = &rest[position + MACRO_BOUNDARY.len_utf8()..];
        let left = previous_preprocessing_token(&output);
        let right = next_preprocessing_token(rest);
        if tokens_need_separator(left, right) {
            output.push(' ');
        }
    }
    output.push_str(rest);
    output
}

fn previous_preprocessing_token(value: &str) -> &str {
    if value.is_empty() || value.chars().next_back().is_some_and(char::is_whitespace) {
        return "";
    }
    let bytes = value.as_bytes();
    let end = bytes.len();
    if matches!(bytes[end - 1], b'\'' | b'"') {
        let quote = bytes[end - 1];
        let mut start = end - 1;
        while start > 0 {
            start -= 1;
            if bytes[start] == quote {
                let escapes = bytes[..start]
                    .iter()
                    .rev()
                    .take_while(|byte| **byte == b'\\')
                    .count();
                if escapes % 2 == 0 {
                    return &value[start..end];
                }
            }
        }
    }
    let start = value
        .char_indices()
        .rev()
        .find_map(|(at, character)| {
            character
                .is_whitespace()
                .then_some(at + character.len_utf8())
        })
        .unwrap_or(0);
    let mut at = start;
    let mut last = "";
    while at < end {
        let length = preprocessing_token_len(&value[at..]);
        last = &value[at..at + length];
        at += length;
    }
    last
}

fn next_preprocessing_token(value: &str) -> &str {
    if value.chars().next().is_some_and(char::is_whitespace) {
        return "";
    }
    let length = preprocessing_token_len(value);
    &value[..length]
}

fn tokens_need_separator(left: &str, right: &str) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && matches!(right.as_bytes().first(), Some(b'+' | b'-'))
    {
        return true;
    }
    let combined = format!("{left}{right}");
    let first = preprocessing_token_len(&combined);
    if first != left.len() {
        return true;
    }
    preprocessing_token_len(&combined[first..]) != right.len()
}

fn preprocessing_token_len(value: &str) -> usize {
    let bytes = value.as_bytes();
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first.is_ascii_alphabetic() || matches!(first, b'_' | b'$') || first >= 0x80 {
        let mut at = 1_usize;
        while at < bytes.len()
            && (bytes[at].is_ascii_alphanumeric()
                || matches!(bytes[at], b'_' | b'$')
                || bytes[at] >= 0x80)
        {
            at += 1;
        }
        return at;
    }
    if first.is_ascii_digit() || (first == b'.' && bytes.get(1).is_some_and(u8::is_ascii_digit)) {
        let mut at = 1_usize;
        while at < bytes.len() {
            let byte = bytes[at];
            if byte.is_ascii_alphanumeric()
                || matches!(byte, b'_' | b'.')
                || (matches!(byte, b'+' | b'-')
                    && bytes
                        .get(at.wrapping_sub(1))
                        .is_some_and(|previous| matches!(*previous, b'e' | b'E' | b'p' | b'P')))
            {
                at += 1;
            } else {
                break;
            }
        }
        return at;
    }
    if matches!(first, b'\'' | b'"') {
        let mut at = 1_usize;
        while at < bytes.len() {
            if bytes[at] == b'\\' && at + 1 < bytes.len() {
                at += 2;
            } else if bytes[at] == first {
                return at + 1;
            } else {
                at += 1;
            }
        }
        return at;
    }
    for punctuation in [
        "<<=", ">>=", "...", "++", "--", "->", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||",
        "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "##",
    ] {
        if value.starts_with(punctuation) {
            return punctuation.len();
        }
    }
    value.chars().next().unwrap().len_utf8()
}

fn expand_function(
    line: &str,
    name: &str,
    parameters: &[String],
    body: &str,
    definitions: &BTreeMap<String, String>,
    functions: &BTreeMap<String, (Vec<String>, String)>,
    prescan_arguments: bool,
) -> String {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index + name.len() <= bytes.len() {
        let Some(relative) = line[index..].find(name) else {
            break;
        };
        let start = index + relative;
        let end = start + name.len();
        let boundary_before = start == 0
            || !(bytes[start - 1].is_ascii_alphanumeric()
                || matches!(bytes[start - 1], b'_' | b'$'));
        let boundary_after = end == bytes.len()
            || !(bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'$'));
        let mut open = end;
        while bytes
            .get(open)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == MACRO_BOUNDARY as u8)
        {
            open += 1;
        }
        if !boundary_before || !boundary_after || bytes.get(open) != Some(&b'(') {
            index = end;
            continue;
        }
        let mut cursor = open + 1;
        let mut depth = 1;
        let mut argument_start = cursor;
        let mut arguments = Vec::new();
        let mut quote = None;
        let mut escaped = false;
        while cursor < bytes.len() && depth != 0 {
            if let Some(active_quote) = quote {
                if escaped {
                    escaped = false;
                } else if bytes[cursor] == b'\\' {
                    escaped = true;
                } else if bytes[cursor] == active_quote {
                    quote = None;
                }
                cursor += 1;
                continue;
            }
            match bytes[cursor] {
                b'\'' | b'"' => quote = Some(bytes[cursor]),
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 && !(parameters.is_empty() && cursor == argument_start) {
                        arguments.push(line[argument_start..cursor].trim().to_owned());
                    }
                }
                b',' if depth == 1 => {
                    arguments.push(line[argument_start..cursor].trim().to_owned());
                    argument_start = cursor + 1;
                }
                _ => {}
            }
            cursor += 1;
        }
        let variadic = parameters
            .last()
            .is_some_and(|name| name.starts_with(VARIADIC_PARAMETER_PREFIX));
        if depth != 0 {
            index = end;
            continue;
        }
        if variadic {
            let fixed = parameters.len() - 1;
            if arguments.len() < fixed {
                index = end;
                continue;
            }
            if arguments.len() == fixed {
                arguments.push(MISSING_VARIADIC_ARGUMENT.into());
            } else {
                let variadic_arguments = arguments.split_off(fixed);
                arguments.push(variadic_arguments.join(","));
            }
        } else if arguments.len() != parameters.len() {
            index = end;
            continue;
        }
        let raw_arguments = arguments.clone();
        if prescan_arguments {
            for argument in &mut arguments {
                *argument = expand_macro_fragment(argument, definitions, functions);
            }
        }
        let parameter_names = parameters.iter().map(|name| {
            name.strip_prefix(VARIADIC_PARAMETER_PREFIX)
                .unwrap_or(name)
                .to_owned()
        });
        let substitutions: BTreeMap<_, _> = parameter_names.clone().zip(arguments).collect();
        let raw_substitutions: BTreeMap<_, _> = parameter_names.zip(raw_arguments).collect();
        let replacement = normalize_macro_whitespace(&substitute_function_body(
            body,
            &substitutions,
            &raw_substitutions,
        ));
        let replacement = protect_macro_identifier(&replacement, name);
        return format!(
            "{}{MACRO_BOUNDARY}{}{MACRO_BOUNDARY}{}",
            &line[..start],
            replacement,
            expand_function(
                &line[cursor..],
                name,
                parameters,
                body,
                definitions,
                functions,
                prescan_arguments,
            )
        );
    }
    line.to_owned()
}

fn normalize_macro_whitespace(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut quote = None;
    let mut escaped = false;
    let mut whitespace = false;
    for character in value.chars() {
        if let Some(active_quote) = quote {
            output.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == active_quote {
                quote = None;
            }
        } else if matches!(character, '\'' | '"') {
            if whitespace && !output.is_empty() {
                output.push(' ');
            }
            whitespace = false;
            quote = Some(character);
            output.push(character);
        } else if character.is_whitespace() {
            whitespace = true;
        } else {
            if whitespace && !output.is_empty() {
                output.push(' ');
            }
            whitespace = false;
            output.push(character);
        }
    }
    output
}

fn expand_macro_fragment(
    value: &str,
    definitions: &BTreeMap<String, String>,
    functions: &BTreeMap<String, (Vec<String>, String)>,
) -> String {
    let mut current = value.to_owned();
    for _ in 0..64 {
        let next = expand_function_aliases(&current, definitions, functions);
        let mut changed = false;
        for (name, (parameters, body)) in functions {
            let expanded =
                expand_function(&next, name, parameters, body, definitions, functions, true);
            if expanded != next {
                current = expanded;
                changed = true;
                break;
            }
        }
        if changed {
            continue;
        }
        let expanded = expand_once(&next, definitions);
        if expanded == current {
            return expanded;
        }
        current = expanded;
    }
    current
}

fn protect_macro_identifier(value: &str, name: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = String::with_capacity(value.len());
    let mut index = 0_usize;
    while index < bytes.len() {
        if matches!(bytes[index], b'"' | b'\'') {
            let quote = bytes[index];
            output.push(quote as char);
            index += 1;
            while index < bytes.len() {
                if bytes[index] >= 0x80 {
                    let character = value[index..].chars().next().expect("valid UTF-8 source");
                    output.push(character);
                    index += character.len_utf8();
                    continue;
                }
                output.push(bytes[index] as char);
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    index += 1;
                    output.push(bytes[index] as char);
                } else if bytes[index] == quote {
                    index += 1;
                    break;
                }
                index += 1;
            }
            continue;
        }
        if bytes[index].is_ascii_alphabetic()
            || matches!(bytes[index], b'_' | b'$')
            || bytes[index] >= 0x80
        {
            let start = index;
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric()
                    || matches!(bytes[index], b'_' | b'$')
                    || bytes[index] >= 0x80)
            {
                index += 1;
            }
            let word = &value[start..index];
            if word == name {
                output.push(DISABLED_MACRO_START);
                output.push_str(word);
                output.push(DISABLED_MACRO_END);
            } else {
                output.push_str(word);
            }
        } else {
            output.push(bytes[index] as char);
            index += 1;
        }
    }
    output
}

fn substitute_function_body(
    body: &str,
    substitutions: &BTreeMap<String, String>,
    raw_substitutions: &BTreeMap<String, String>,
) -> String {
    let bytes = body.as_bytes();
    let mut output = String::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        if matches!(bytes[index], b'"' | b'\'') {
            let quote = bytes[index];
            output.push(quote as char);
            index += 1;
            while index < bytes.len() {
                output.push(bytes[index] as char);
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    index += 1;
                    output.push(bytes[index] as char);
                } else if bytes[index] == quote {
                    index += 1;
                    break;
                }
                index += 1;
            }
        } else if bytes[index..].starts_with(b"##") {
            output.push(TOKEN_PASTE_MARKER);
            index += 2;
        } else if bytes[index] == b'#' {
            index += 1;
            while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
                index += 1;
            }
            let start = index;
            while bytes
                .get(index)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'$'))
            {
                index += 1;
            }
            let parameter = &body[start..index];
            if let Some(value) = raw_substitutions.get(parameter) {
                output.push_str(&stringify_macro_argument(value));
                continue;
            }
            output.push('#');
            output.push_str(parameter);
        } else if bytes[index].is_ascii_alphabetic()
            || matches!(bytes[index], b'_' | b'$')
            || bytes[index] >= 0x80
        {
            let start = index;
            index += 1;
            while bytes.get(index).is_some_and(|byte| {
                byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'$') || *byte >= 0x80
            }) {
                index += 1;
            }
            let word = &body[start..index];
            let pasted_left = body[..start].trim_end().ends_with("##");
            let pasted_right = body[index..].trim_start().starts_with("##");
            let pasted = pasted_left || pasted_right;
            let values = if pasted {
                raw_substitutions
            } else {
                substitutions
            };
            if let Some(value) = values.get(word) {
                if value == MISSING_VARIADIC_ARGUMENT {
                    output.push_str("__TINYCC_MISSING_VARIADIC__");
                } else if value.is_empty() {
                    output.push_str(if pasted_left && pasted_right {
                        "__TINYCC_EMPTY_JOIN__"
                    } else {
                        "__TINYCC_EMPTY_ARGUMENT__"
                    });
                } else if pasted {
                    output.extend(value.chars().filter(|character| {
                        !matches!(
                            *character,
                            MACRO_BOUNDARY | DISABLED_MACRO_START | DISABLED_MACRO_END
                        )
                    }));
                } else {
                    output.push_str(value);
                }
            } else {
                output.push_str(word);
            }
        } else {
            output.push(bytes[index] as char);
            index += 1;
        }
    }
    const MISSING_VARIADIC: &str = "__TINYCC_MISSING_VARIADIC__";
    while let Some(position) = output.find(MISSING_VARIADIC) {
        let marker_end = output[..position].trim_end().len();
        let Some(marker_position) = output[..marker_end].rfind(TOKEN_PASTE_MARKER) else {
            break;
        };
        if marker_position + TOKEN_PASTE_MARKER.len_utf8() != marker_end {
            break;
        }
        let before = output[..marker_position].trim_end().len();
        let start = if output.as_bytes().get(before.wrapping_sub(1)) == Some(&b',') {
            before - 1
        } else {
            marker_position
        };
        output.replace_range(start..position + MISSING_VARIADIC.len(), "");
    }
    let mut pasted = String::new();
    let mut rest = output.as_str();
    let saw_paste = rest.contains(TOKEN_PASTE_MARKER);
    while let Some(position) = rest.find(TOKEN_PASTE_MARKER) {
        pasted.push_str(rest[..position].trim_end());
        rest = rest[position + TOKEN_PASTE_MARKER.len_utf8()..].trim_start();
    }
    pasted.push_str(rest);
    if saw_paste {
        pasted.retain(|character| {
            !matches!(
                character,
                DISABLED_MACRO_START | DISABLED_MACRO_END | MACRO_BOUNDARY
            )
        });
    }
    let pasted = pasted
        .replace("__TINYCC_EMPTY_JOIN__", "")
        .replace("__TINYCC_MISSING_VARIADIC__", "")
        .replace("__TINYCC_EMPTY_ARGUMENT__", " ");
    normalize_macro_whitespace(&pasted)
}

fn stringify_macro_argument(value: &str) -> String {
    let value = normalize_macro_whitespace(&render_macro_markers(value.to_owned()));
    let mut output = String::with_capacity(value.len() + 2);
    let mut quote = None;
    let mut escaped = false;
    output.push('"');
    for character in value.chars() {
        if let Some(active_quote) = quote {
            if matches!(character, '"' | '\\') {
                output.push('\\');
            }
            output.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == active_quote {
                quote = None;
            }
        } else {
            if character == '"' {
                output.push('\\');
            }
            if matches!(character, '\'' | '"') {
                quote = Some(character);
            }
            output.push(character);
        }
    }
    output.push('"');
    output
}

fn syntax<T>(message: &str) -> Result<T, Error> {
    Err(Error::Syntax {
        offset: 0,
        message: message.into(),
    })
}

fn strip_line_comment(value: &str) -> &str {
    let bytes = value.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    for index in 0..bytes.len() {
        let byte = bytes[index];
        if escaped {
            escaped = false;
            continue;
        }
        if quote.is_some() && byte == b'\\' {
            escaped = true;
            continue;
        }
        if matches!(byte, b'\'' | b'"') {
            if quote == Some(byte) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(byte);
            }
            continue;
        }
        if quote.is_none() && byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            return &value[..index];
        }
    }
    value
}

fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut output = String::with_capacity(source.len());
    let mut index = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active_quote) = quote {
            if byte >= 0x80 {
                let character = source[index..].chars().next().expect("valid UTF-8 source");
                output.push(character);
                index += character.len_utf8();
                escaped = false;
                continue;
            }
            output.push(byte as char);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == active_quote {
                quote = None;
            }
            index += 1;
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            output.push(byte as char);
            index += 1;
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            output.push(' ');
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                if bytes[index] == 0x1e {
                    output.push('\u{1e}');
                }
                index += 1;
            }
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            output.push(' ');
            index += 2;
            while index < bytes.len() {
                if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    index += 2;
                    break;
                }
                if bytes[index] == b'\n' {
                    output.push('\n');
                } else if bytes[index] == 0x1e {
                    output.push('\u{1e}');
                }
                index += 1;
            }
        } else if byte >= 0x80 {
            let character = source[index..].chars().next().expect("valid UTF-8 source");
            output.push(character);
            index += character.len_utf8();
        } else {
            output.push(byte as char);
            index += 1;
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_built_angle_header_names_concatenate_tokens() {
        assert_eq!(
            include_operand("< tests/ 42test.h >"),
            Some(("tests/42test.h".into(), true))
        );
    }

    #[test]
    fn expands_object_macros_and_conditionals() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let output = processor.text("#define VALUE 21\n#if defined(VALUE)\nint main(){return VALUE * 2;}\n#else\nbad\n#endif\n", Path::new(".")).unwrap();
        assert!(output.contains("return 21 * 2"));
        assert!(!output.contains("bad"));
    }

    #[test]
    fn diagnostic_directives_expand_messages_and_respect_conditions() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let output = processor
            .text(
                "#if 0\n#error ignored\n#warning ignored\n#endif\n#warning active warning\nint value;\n",
                Path::new("."),
            )
            .unwrap();
        assert_eq!(output, "int value;\n");
        let error = processor
            .text(
                "#define REASON expanded failure\n#error REASON\n",
                Path::new("."),
            )
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Syntax { message, .. } if message == "#error expanded failure"
        ));
    }

    #[test]
    fn line_directives_update_logical_line_and_file() {
        let mut processor = Processor {
            definitions: BTreeMap::from([("__FILE__".into(), "\"input.c\"".into())]),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let output = processor
            .text(
                "__LINE__\n#line 20\n__LINE__\n#define LINE 30\n#line LINE \"virtual.c\"\n__LINE__ __FILE__\n",
                Path::new("."),
            )
            .unwrap();
        assert_eq!(output, "1\n20\n30 \"virtual.c\"\n");
    }

    #[test]
    fn mutually_recursive_macros_stop_when_the_active_macro_is_seen_again() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let source = "#define W Z\n#define Z(X) W(X,2)\n#define Y(X) Z(X)\n#define X Y\nreturn X(X(1));\n#define P Q\n#define Q(n) P(n,2)\nreturn P(1);\n#define A (B * B)\n#define B (A + A)\nreturn A + B;\n";
        assert_eq!(
            processor.text(source, Path::new(".")).unwrap(),
            "return Z(Z(1,2),2);\nreturn Q(1,2);\nreturn ((A + A) * (A + A)) + ((B * B) + (B * B));\n"
        );
    }

    #[test]
    fn comments_are_replaced_without_touching_literals_or_line_numbers() {
        assert_eq!(
            strip_comments("a/* hidden\nmacro */b // tail\n\"/* literal */\"\n"),
            "a \nb  \n\"/* literal */\"\n"
        );
    }

    #[test]
    fn function_arguments_are_prescanned_but_stringification_uses_raw_tokens() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let source = "#define f(a) f(2 * (a))\n#define x 2\n#define str(a) # a\nf(f(x))\nstr(x)\n";
        assert_eq!(
            processor.text(source, Path::new(".")).unwrap(),
            "f(2 * (f(2 * (2))))\n\"x\"\n"
        );
    }

    #[test]
    fn escaped_newlines_are_removed_without_inserting_whitespace() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let source = "#define str\\\n(value) # value\nstr(hello)\nvoid f(int, ..\\\n.);\n";
        assert_eq!(
            processor.text(source, Path::new(".")).unwrap(),
            "\"hello\"\nvoid f(int, ...);\n"
        );
    }

    #[test]
    fn function_macro_invocations_can_cross_physical_lines() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        assert_eq!(
            processor
                .text("#define twice(a) ((a) * 2)\ntwice\n(21)\n", Path::new("."))
                .unwrap(),
            "((21) * 2)\n"
        );
    }

    #[test]
    fn two_level_token_paste_expands_arguments_before_concatenation() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let source = "#define glue(a,b) a ## b\n#define xglue(a,b) glue(a,b)\n#define HIGHLOW 42\n#define LOW LOW + 1\nxglue(HIGH, LOW)\n";
        assert_eq!(processor.text(source, Path::new(".")).unwrap(), "42 + 1\n");
    }

    #[test]
    fn pasted_identifier_can_expand_back_to_the_disabled_outer_macro() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let source = "#define glue(a,b) a ## b\n#define xglue(a,b) glue(a,b)\nint onetwothree = 123;\n#define onetwothree4 onetwothree\n#define onetwothree xglue(onetwothree,4)\nint result = onetwothree;\n";
        assert_eq!(
            processor.text(source, Path::new(".")).unwrap(),
            "int onetwothree = 123;\nint result = onetwothree;\n"
        );
    }

    #[test]
    fn variadic_macros_capture_all_trailing_arguments() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        let source = "#define list(head, ...) head, __VA_ARGS__\nlist(1, 2, 3)\nlist(4)\n";
        assert_eq!(
            processor.text(source, Path::new(".")).unwrap(),
            "1, 2,3\n4,\n"
        );
    }

    #[test]
    fn gnu_named_variadic_parameters_are_supported() {
        let mut processor = Processor {
            definitions: BTreeMap::new(),
            functions: BTreeMap::new(),
            include_stack: Vec::new(),
            include_paths: Vec::new(),
            pragma_once: BTreeSet::new(),
            macro_stacks: BTreeMap::new(),
            counter: 0,
        };
        assert_eq!(
            processor
                .text(
                    "#define pair(first, rest...) first + rest\npair(1, 2, 3)\n#define call(format, args...) printf(format, ## args)\ncall(\"ok\")\n",
                    Path::new("."),
                )
                .unwrap(),
            "1 + 2,3\nprintf(\"ok\")\n"
        );
    }

    #[test]
    fn upstream_preprocessor_goldens_match() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/tests/pp");
        for name in [
            "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "14", "15", "17",
            "18", "19", "20", "21", "22",
        ] {
            let output = preprocess_file(&root.join(format!("{name}.c"))).unwrap();
            let expected = fs::read_to_string(root.join(format!("{name}.expect")))
                .unwrap()
                .replace("\r\n", "\n");
            assert_eq!(output, expected, "pp/{name}");
        }
    }
}
