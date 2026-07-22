use std::collections::{BTreeMap, BTreeSet};

use crate::parser::{AtomicRmwOp, constant_initializer};
use crate::{BinaryOp, Error, Expr, Function, Program, Stmt};

fn is_bit_builtin_name(name: &str) -> bool {
    let name = name
        .strip_prefix("__builtin_")
        .or_else(|| name.strip_prefix("__tcc_builtin_"))
        .unwrap_or(name);
    ["ffs", "clz", "ctz", "clrsb", "popcount", "parity"]
        .iter()
        .any(|family| {
            name.strip_prefix(family)
                .is_some_and(|suffix| matches!(suffix, "" | "l" | "ll"))
        })
}

fn is_nonlocal_jump_runtime(name: &str) -> bool {
    matches!(
        name,
        "setjmp" | "_setjmp" | "sigsetjmp" | "__sigsetjmp" | "longjmp" | "_longjmp" | "siglongjmp"
    )
}

pub struct Image {
    pub code: Vec<u8>,
    pub entry: usize,
    pub symbols: Vec<Symbol>,
    pub absolute_relocations: Vec<(usize, usize, i64)>,
    pub external_calls: Vec<(usize, String)>,
    pub external_addresses: Vec<(usize, String, bool, i64)>,
    pub external_data: Vec<(usize, String, bool)>,
}

#[derive(Clone)]
pub struct Symbol {
    pub name: String,
    pub value: usize,
    pub function: bool,
    pub local: bool,
    pub weak: bool,
    pub common: bool,
    pub size: usize,
}

fn static_string(expression: &Expr) -> Option<&str> {
    match expression {
        Expr::StringLiteral(value) => Some(value),
        Expr::Conditional(condition, yes, no) => {
            if constant_initializer(condition)? != 0 {
                static_string(yes)
            } else {
                static_string(no)
            }
        }
        _ => None,
    }
}

fn static_truth(expression: &Expr) -> Option<bool> {
    if let Some(value) = constant_initializer(expression) {
        return Some(value != 0);
    }
    match expression {
        Expr::Binary(BinaryOp::And, left, right) => match static_truth(left) {
            Some(false) => Some(false),
            Some(true) => static_truth(right),
            None if static_truth(right) == Some(false) => Some(false),
            _ => None,
        },
        Expr::Binary(BinaryOp::Or, left, right) => match static_truth(left) {
            Some(true) => Some(true),
            Some(false) => static_truth(right),
            None if static_truth(right) == Some(true) => Some(true),
            _ => None,
        },
        Expr::Conditional(condition, yes, no) => {
            static_truth(condition).and_then(|value| static_truth(if value { yes } else { no }))
        }
        _ => None,
    }
}

fn statement_transfers_control(statement: &Stmt) -> bool {
    match statement {
        Stmt::Return(_)
        | Stmt::ReturnAggregate(..)
        | Stmt::ReturnWithCleanup(..)
        | Stmt::ReturnAggregateWithCleanup(..)
        | Stmt::Break
        | Stmt::Continue
        | Stmt::Goto(_)
        | Stmt::IndirectGoto(_) => true,
        Stmt::Block(items) | Stmt::StackBlock(_, items) => items
            .iter()
            .take_while(|item| !matches!(item, Stmt::Label(_)))
            .any(statement_transfers_control),
        Stmt::If(condition, yes, no) => {
            if let Some(value) = static_truth(condition) {
                if value {
                    statement_transfers_control(yes)
                } else {
                    no.as_deref().is_some_and(statement_transfers_control)
                }
            } else {
                statement_transfers_control(yes)
                    && no.as_deref().is_some_and(statement_transfers_control)
            }
        }
        _ => false,
    }
}

fn statement_contains_label(statement: &Stmt) -> bool {
    match statement {
        Stmt::Label(_) => true,
        Stmt::Block(items) | Stmt::StackBlock(_, items) => {
            items.iter().any(statement_contains_label)
        }
        Stmt::If(_, yes, no) => {
            statement_contains_label(yes) || no.as_deref().is_some_and(statement_contains_label)
        }
        Stmt::While(_, body) | Stmt::DoWhile(body, _) | Stmt::For(_, _, _, body) => {
            statement_contains_label(body)
        }
        Stmt::Switch(_, cases) => cases
            .iter()
            .flat_map(|(_, statements)| statements)
            .any(statement_contains_label),
        _ => false,
    }
}

pub fn generate(program: &Program, executable: bool) -> Result<Image, Error> {
    if executable
        && !program
            .functions
            .iter()
            .any(|function| function.name == "main")
    {
        return Err(Error::Unsupported("a main function is required".into()));
    }
    let mut function_labels: BTreeMap<String, usize> = program
        .functions
        .iter()
        .enumerate()
        .map(|(index, function)| (function.name.clone(), index))
        .collect();
    let putchar_label = if function_labels.contains_key("putchar") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("putchar".into(), label);
        Some(label)
    };
    let puts_label = if function_labels.contains_key("puts") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("puts".into(), label);
        Some(label)
    };
    let assert_label = if function_labels.contains_key("assert") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("assert".into(), label);
        Some(label)
    };
    let abort_label = if function_labels.contains_key("abort") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("abort".into(), label);
        Some(label)
    };
    let fprintf_label = if function_labels.contains_key("fprintf") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("fprintf".into(), label);
        Some(label)
    };
    let printf_label = if function_labels.contains_key("printf") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("printf".into(), label);
        Some(label)
    };
    let print_int_label = if function_labels.contains_key("__tinycc_print_int") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_int".into(), label);
        Some(label)
    };
    let print_int_width_label = if function_labels.contains_key("__tinycc_print_int_width") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_int_width".into(), label);
        Some(label)
    };
    let print_unsigned_label = if function_labels.contains_key("__tinycc_print_unsigned") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_unsigned".into(), label);
        Some(label)
    };
    let print_hex_label = if function_labels.contains_key("__tinycc_print_hex") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_hex".into(), label);
        Some(label)
    };
    let print_octal_label = if function_labels.contains_key("__tinycc_print_octal") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_octal".into(), label);
        Some(label)
    };
    let mut hex_runtime = Vec::new();
    for name in [
        "__tinycc_print_hex_digit",
        "__tinycc_print_hex2",
        "__tinycc_print_hex2_lower",
        "__tinycc_print_hex4",
        "__tinycc_print_hex4_lower",
        "__tinycc_print_hex8",
        "__tinycc_print_hex8_lower",
        "__tinycc_print_hex16",
        "__tinycc_print_hex_digit_lower",
        "__tinycc_print_hex16_lower",
    ] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            hex_runtime.push((name, label));
        }
    }
    let print_string_label = if function_labels.contains_key("__tinycc_print_string") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_string".into(), label);
        Some(label)
    };
    let print_float_label = if function_labels.contains_key("__tinycc_print_float") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_float".into(), label);
        Some(label)
    };
    let print_float1_label = if function_labels.contains_key("__tinycc_print_float1") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_float1".into(), label);
        Some(label)
    };
    let print_float2_label = if function_labels.contains_key("__tinycc_print_float2") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_float2".into(), label);
        Some(label)
    };
    let print_g_label = if function_labels.contains_key("__tinycc_print_g") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("__tinycc_print_g".into(), label);
        Some(label)
    };
    let mut format_runtime = Vec::new();
    for name in ["__tinycc_format_int", "__tinycc_format_string"] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            format_runtime.push((name, label));
        }
    }
    let fgets_label = if function_labels.contains_key("fgets") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("fgets".into(), label);
        Some(label)
    };
    let tolower_label = if function_labels.contains_key("tolower") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("tolower".into(), label);
        Some(label)
    };
    let strcpy_label = if function_labels.contains_key("strcpy") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("strcpy".into(), label);
        Some(label)
    };
    let sprintf_label = if function_labels.contains_key("sprintf") {
        None
    } else {
        let label = function_labels.len();
        function_labels.insert("sprintf".into(), label);
        Some(label)
    };
    let mut byte_runtime = Vec::new();
    for name in [
        "strlen", "strcmp", "strncmp", "strncpy", "strcat", "strchr", "strrchr", "memcpy",
        "memset", "memcmp", "memmove", "strncat",
    ] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            byte_runtime.push((name, label));
        }
    }
    let mut bit_runtime = Vec::new();
    for family in ["ffs", "clz", "ctz", "clrsb", "popcount", "parity"] {
        for suffix in ["", "l", "ll"] {
            let name = format!("{family}{suffix}");
            let label = if let Some(label) = function_labels.get(&name).copied() {
                label
            } else {
                let label = function_labels.len();
                function_labels.insert(name.clone(), label);
                bit_runtime.push((name.clone(), label));
                label
            };
            for prefix in ["__builtin_", "__tcc_builtin_"] {
                function_labels
                    .entry(format!("{prefix}{name}"))
                    .or_insert(label);
            }
        }
    }
    let mut jump_runtime = Vec::new();
    for name in [
        "setjmp",
        "_setjmp",
        "sigsetjmp",
        "__sigsetjmp",
        "longjmp",
        "_longjmp",
        "siglongjmp",
    ] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            jump_runtime.push((name, label));
        }
    }
    let mut math_runtime = Vec::new();
    for name in [
        "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "exp", "fabs", "log",
        "log10", "pow", "sqrt", "round", "ceil", "floor",
    ] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            math_runtime.push((name, label));
        }
    }
    let mut heap_runtime = Vec::new();
    for name in ["malloc", "calloc", "realloc", "free", "strdup"] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            heap_runtime.push((name, label));
        }
    }
    let mut memory_runtime = Vec::new();
    for name in ["mmap", "munmap"] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            memory_runtime.push((name, label));
        }
    }
    let mut thread_runtime = Vec::new();
    for name in [
        "pthread_create",
        "pthread_join",
        "pthread_condattr_init",
        "pthread_condattr_setpshared",
        "pthread_cond_init",
        "pthread_condattr_destroy",
    ] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            thread_runtime.push((name, label));
        }
    }
    let mut shutdown_runtime = BTreeMap::new();
    for name in ["atexit", "on_exit", "exit"] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            shutdown_runtime.insert(name, label);
        }
    }
    let mut posix_runtime = Vec::new();
    for name in [
        "getpid",
        "kill",
        "fork",
        "wait",
        "time",
        "sigemptyset",
        "sigaddset",
        "sigismember",
        "sigprocmask",
        "__errno_location",
        "sem_init",
        "sem_destroy",
        "sem_post",
        "sem_wait",
        "sigaction",
        "__tinycc_rt_sigreturn",
    ] {
        if !function_labels.contains_key(name) {
            let label = function_labels.len();
            function_labels.insert(name.into(), label);
            posix_runtime.push((name, label));
        }
    }
    let mut next_reserved_label = function_labels.len();
    let mut global_labels = BTreeMap::new();
    let mut global_arrays = BTreeSet::new();
    let mut tls_offsets = BTreeMap::new();
    let mut tls_base_label = None;
    let mut tls_extent = 0_usize;
    for global in &program.globals {
        if executable && global.external && program.weak_symbols.contains(&global.name) {
            continue;
        }
        global_labels.insert(global.name.clone(), next_reserved_label);
        if global.thread_local {
            tls_base_label.get_or_insert(next_reserved_label);
            tls_offsets.insert(global.name.clone(), tls_extent as i32);
        }
        if tls_base_label.is_some() {
            tls_extent += if let Some(data) = &global.data {
                data.len()
            } else if global.byte_array {
                global.slots
            } else {
                global.slots * 8
            };
        }
        if global.array || global.slots > 1 {
            global_arrays.insert(global.name.clone());
        }
        next_reserved_label += 1;
    }
    let exit_count_label = next_reserved_label;
    next_reserved_label += 1;
    let exit_entries_label = next_reserved_label;
    next_reserved_label += 1;
    let errno_label = next_reserved_label;
    next_reserved_label += 1;
    for (alias, target) in &program.symbol_aliases {
        if let Some(label) = function_labels.get(target).copied() {
            function_labels.insert(alias.clone(), label);
        } else if let Some(label) = global_labels.get(target).copied() {
            global_labels.insert(alias.clone(), label);
        } else if program.weak_symbols.contains(alias) || target.starts_with("weak_") {
            continue;
        } else {
            return Err(Error::Unsupported(format!(
                "alias target {target} for {alias} is undefined"
            )));
        }
    }
    let mut generator = Gen {
        code: Vec::new(),
        locals: BTreeMap::new(),
        stack: 0,
        next_label: next_reserved_label,
        labels: BTreeMap::new(),
        fixups: Vec::new(),
        function_labels,
        break_targets: Vec::new(),
        continue_targets: Vec::new(),
        strings: BTreeMap::new(),
        global_labels,
        arrays: BTreeMap::new(),
        vla_arrays: BTreeSet::new(),
        global_arrays,
        tls_offsets,
        tls_base_label,
        tls_extent,
        named_labels: BTreeMap::new(),
        absolute_fixups: Vec::new(),
        external_calls: Vec::new(),
        external_addresses: Vec::new(),
        external_data: Vec::new(),
        function_declarations: program.function_declarations.clone(),
        weak_symbols: program.weak_symbols.clone(),
        allow_undefined: !executable,
        variadic_area: 0,
        named_parameter_count: 0,
    };

    if executable {
        // _start calls main and exits with its return value. Linux enters
        // with argc at [rsp] and argv beginning at rsp+8.
        generator.code.extend([0x49, 0x89, 0xe5]); // mov %rsp, %r13
        if let Some(label) = tls_base_label {
            generator.code.extend([0x4c, 0x8d, 0x3d]);
            let at = generator.code.len();
            generator.code.extend([0; 4]);
            generator.fixups.push((at, label));
        }
        for constructor in &program.constructors {
            generator.emit_start_arguments();
            generator.call_named(constructor)?;
        }
        generator.emit_start_arguments();
        generator.call_named("main")?;
        generator.code.extend([0x89, 0xc7]);
        generator.call_named("exit")?;
        generator.code.extend([0x0f, 0x0b]);
    }
    for (index, function) in program.functions.iter().enumerate() {
        if let Some(alignment) = program.function_alignments.get(&function.name).copied() {
            generator
                .code
                .resize(generator.code.len().next_multiple_of(alignment), 0x90);
        }
        generator.mark(index);
        let code_len = generator.code.len();
        let fixups_len = generator.fixups.len();
        let calls_len = generator.external_calls.len();
        let addresses_len = generator.external_addresses.len();
        let data_len = generator.external_data.len();
        let absolute_len = generator.absolute_fixups.len();
        if let Err(error) = generator.function(function) {
            let discard_unused_local = executable
                && program.local_symbols.contains(&function.name)
                && matches!(&error, Error::Unsupported(message) if message.starts_with("undefined function "));
            if discard_unused_local {
                generator.code.truncate(code_len);
                generator.fixups.truncate(fixups_len);
                generator.external_calls.truncate(calls_len);
                generator.external_addresses.truncate(addresses_len);
                generator.external_data.truncate(data_len);
                generator.absolute_fixups.truncate(absolute_len);
                generator.code.extend([0x31, 0xc0, 0xc3]);
            } else {
                return Err(match error {
                    Error::Unsupported(message) => {
                        Error::Unsupported(format!("in function {}: {message}", function.name))
                    }
                    error => error,
                });
            }
        }
    }
    if let Some(label) = putchar_label {
        generator.mark(label);
        generator.emit_putchar();
    }
    if let Some(label) = puts_label {
        generator.mark(label);
        generator.emit_puts()?;
    }
    if let Some(label) = assert_label {
        generator.mark(label);
        generator.emit_assert();
    }
    if let Some(label) = abort_label {
        generator.mark(label);
        generator.emit_abort();
    }
    if let Some(label) = fprintf_label {
        generator.mark(label);
        generator.emit_fprintf()?;
    }
    if let Some(label) = printf_label {
        generator.mark(label);
        generator.function(&printf_function())?;
    }
    if let Some(label) = print_int_label {
        generator.mark(label);
        generator.function(&print_int_function())?;
    }
    if let Some(label) = print_int_width_label {
        generator.mark(label);
        generator.function(&print_int_width_function())?;
    }
    if let Some(label) = print_unsigned_label {
        generator.mark(label);
        generator.emit_print_unsigned();
    }
    if let Some(label) = print_hex_label {
        generator.mark(label);
        generator.emit_print_hex();
    }
    if let Some(label) = print_octal_label {
        generator.mark(label);
        generator.function(&print_radix_function("__tinycc_print_octal", 8))?;
    }
    for (name, label) in hex_runtime {
        generator.mark(label);
        generator.function(&hex_function(name))?;
    }
    if let Some(label) = print_string_label {
        generator.mark(label);
        generator.emit_print_string()?;
    }
    if let Some(label) = print_float_label {
        generator.mark(label);
        generator.emit_print_float(6)?;
    }
    if let Some(label) = print_float1_label {
        generator.mark(label);
        generator.emit_print_float(1)?;
    }
    if let Some(label) = print_float2_label {
        generator.mark(label);
        generator.emit_print_float(2)?;
    }
    if let Some(label) = print_g_label {
        generator.mark(label);
        generator.function(&print_g_function())?;
    }
    for (name, label) in format_runtime {
        generator.mark(label);
        generator.function(&format_function(name))?;
    }
    if let Some(label) = fgets_label {
        generator.mark(label);
        generator.function(&fgets_function())?;
    }
    if let Some(label) = tolower_label {
        generator.mark(label);
        generator.function(&tolower_function())?;
    }
    if let Some(label) = strcpy_label {
        generator.mark(label);
        generator.emit_strcpy();
    }
    if let Some(label) = sprintf_label {
        generator.mark(label);
        // Minimal freestanding sprintf path used by function-pointer calls:
        // convert the double-bit argument for "%.0f" to one decimal digit.
        generator.code.extend([
            0x48, 0x89, 0xf8, 0x66, 0x48, 0x0f, 0x6e, 0xc2, 0xf2, 0x48, 0x0f, 0x2c, 0xc8, 0x80,
            0xc1, 0x30, 0x88, 0x0f, 0xc6, 0x47, 0x01, 0x00, 0xc3,
        ]);
    }
    for (name, label) in byte_runtime {
        generator.mark(label);
        match name {
            "strlen" => generator.emit_strlen(),
            "strcmp" => generator.emit_compare(false),
            "strncmp" | "memcmp" => generator.emit_compare(true),
            "strncpy" | "memcpy" | "memmove" => generator.emit_copy_n(),
            "memset" => generator.emit_memset(),
            "strcat" => generator.emit_strcat(),
            "strncat" => generator.emit_strncat(),
            "strchr" => generator.emit_strchr(false),
            "strrchr" => generator.emit_strchr(true),
            _ => unreachable!(),
        }
    }
    for (name, label) in bit_runtime {
        generator.mark(label);
        generator.emit_bit_builtin(&name);
    }
    for (name, label) in jump_runtime {
        generator.mark(label);
        if name.contains("longjmp") || name == "_longjmp" {
            generator.emit_longjmp();
        } else {
            generator.emit_setjmp();
        }
    }
    for (name, label) in heap_runtime {
        generator.mark(label);
        match name {
            "malloc" => generator.emit_malloc(),
            "calloc" => generator.emit_calloc(),
            "realloc" => generator.emit_realloc(),
            "free" => generator.code.extend([0x31, 0xc0, 0xc3]),
            "strdup" => generator.emit_strdup()?,
            _ => unreachable!(),
        }
    }
    for (name, label) in memory_runtime {
        generator.mark(label);
        match name {
            "mmap" => generator.code.extend([
                0x49, 0x89, 0xca, 0xb8, 9, 0, 0, 0, 0x0f, 0x05, 0x48, 0x85, 0xc0, 0x79, 0x07, 0x48,
                0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0xc3,
            ]),
            "munmap" => generator.code.extend([0xb8, 11, 0, 0, 0, 0x0f, 0x05, 0xc3]),
            _ => unreachable!(),
        }
    }
    for (name, label) in thread_runtime {
        generator.mark(label);
        match name {
            "pthread_create" => generator.emit_pthread_create()?,
            "pthread_join" => generator.emit_pthread_join(),
            "pthread_condattr_init"
            | "pthread_condattr_setpshared"
            | "pthread_cond_init"
            | "pthread_condattr_destroy" => generator.code.extend([0x31, 0xc0, 0xc3]),
            _ => unreachable!(),
        }
    }
    for (name, label) in math_runtime {
        generator.mark(label);
        generator.function(&math_function(name))?;
    }
    for (name, label) in shutdown_runtime {
        generator.mark(label);
        match name {
            "atexit" => {
                generator.emit_exit_registration(false, exit_count_label, exit_entries_label);
            }
            "on_exit" => {
                generator.emit_exit_registration(true, exit_count_label, exit_entries_label);
            }
            "exit" => generator.emit_process_exit(
                exit_count_label,
                exit_entries_label,
                if executable {
                    &program.destructors
                } else {
                    &[]
                },
            )?,
            _ => unreachable!(),
        }
    }
    for (name, label) in posix_runtime {
        generator.mark(label);
        match name {
            "getpid" => generator.code.extend([0xb8, 39, 0, 0, 0, 0x0f, 0x05, 0xc3]),
            "kill" => generator.code.extend([0xb8, 62, 0, 0, 0, 0x0f, 0x05, 0xc3]),
            "fork" => generator.code.extend([0xb8, 57, 0, 0, 0, 0x0f, 0x05, 0xc3]),
            "wait" => generator.code.extend([
                0x48, 0x89, 0xfe, 0x48, 0xc7, 0xc7, 0xff, 0xff, 0xff, 0xff, 0x31, 0xd2, 0x45, 0x31,
                0xd2, 0xb8, 61, 0, 0, 0, 0x0f, 0x05, 0xc3,
            ]),
            "time" => generator
                .code
                .extend([0xb8, 201, 0, 0, 0, 0x0f, 0x05, 0xc3]),
            "sigemptyset" => generator.code.extend([
                0x31, 0xc0, 0xb9, 16, 0, 0, 0, 0xf3, 0x48, 0xab, 0x31, 0xc0, 0xc3,
            ]),
            "sigaddset" => generator.code.extend([
                0x89, 0xf1, 0xff, 0xc9, 0xb8, 1, 0, 0, 0, 0x48, 0xd3, 0xe0, 0x48, 0x09, 0x07, 0x31,
                0xc0, 0xc3,
            ]),
            "sigismember" => generator.code.extend([
                0x89, 0xf1, 0xff, 0xc9, 0xb8, 1, 0, 0, 0, 0x48, 0xd3, 0xe0, 0x48, 0x23, 0x07, 0x0f,
                0x95, 0xc0, 0x0f, 0xb6, 0xc0, 0xc3,
            ]),
            "sigprocmask" => generator
                .code
                .extend([0x41, 0xba, 8, 0, 0, 0, 0xb8, 14, 0, 0, 0, 0x0f, 0x05, 0xc3]),
            "__errno_location" => {
                generator.code.extend([0x48, 0x8d, 0x05]);
                let at = generator.code.len();
                generator.code.extend([0; 4]);
                generator.fixups.push((at, errno_label));
                generator.code.push(0xc3);
            }
            "sem_init" => generator.code.extend([0x89, 0x17, 0x31, 0xc0, 0xc3]),
            "sem_destroy" => generator.code.extend([0x31, 0xc0, 0xc3]),
            "sem_post" => generator.code.extend([
                0xf0, 0x83, 0x07, 0x01, 0xbe, 1, 0, 0, 0, 0xba, 1, 0, 0, 0, 0xb8, 202, 0, 0, 0,
                0x0f, 0x05, 0x31, 0xc0, 0xc3,
            ]),
            "sem_wait" => generator.emit_sem_wait(),
            "sigaction" => {
                let restorer = generator.function_labels["__tinycc_rt_sigreturn"];
                generator.emit_sigaction(restorer);
            }
            "__tinycc_rt_sigreturn" => generator
                .code
                .extend([0xb8, 15, 0, 0, 0, 0x0f, 0x05, 0x0f, 0x0b]),
            _ => unreachable!(),
        }
    }
    generator.mark(errno_label);
    generator.code.extend(0_u64.to_le_bytes());
    for global in &program.globals {
        if program.symbol_aliases.contains_key(&global.name) || global.external {
            continue;
        }
        let label = generator.global_labels[&global.name];
        generator.mark(label);
        let global_start = generator.code.len();
        if let Some(data) = &global.data {
            generator.code.extend(data);
        } else if global.byte_array {
            generator
                .code
                .extend(global.initial.iter().map(|value| *value as u8));
            generator.code.resize(
                generator.code.len() + global.slots.saturating_sub(global.initial.len()),
                0,
            );
        } else if !global.string_initials.is_empty() {
            for (index, string) in global.string_initials.iter().enumerate() {
                if let Some(string) = string {
                    let target = if let Some(label) = generator.strings.get(string) {
                        *label
                    } else {
                        let label = generator.new_label();
                        generator.strings.insert(string.clone(), label);
                        label
                    };
                    let at = generator.code.len();
                    generator.code.extend(0_u64.to_le_bytes());
                    generator.absolute_fixups.push((at, target, 0));
                } else {
                    generator.code.extend(
                        global
                            .initial
                            .get(index)
                            .copied()
                            .unwrap_or(0)
                            .to_le_bytes(),
                    );
                }
            }
        } else if let Some((symbol, addend)) = &global.symbol_initial {
            let target = generator
                .function_labels
                .get(symbol)
                .or_else(|| generator.global_labels.get(symbol))
                .copied()
                .ok_or_else(|| Error::Unsupported(format!("undefined symbol {symbol}")))?;
            let at = generator.code.len();
            generator.code.extend(0_u64.to_le_bytes());
            generator.absolute_fixups.push((at, target, *addend));
        } else {
            for value in &global.initial {
                generator.code.extend(value.to_le_bytes());
            }
        }
        for (offset, symbol, addend) in &global.relocations {
            let target = generator
                .function_labels
                .get(symbol)
                .or_else(|| generator.global_labels.get(symbol))
                .copied()
                .ok_or_else(|| Error::Unsupported(format!("undefined symbol {symbol}")))?;
            generator
                .absolute_fixups
                .push((global_start + offset, target, *addend));
        }
        let minimum_size = if global.thread_local {
            global.data.as_ref().map_or_else(
                || {
                    if global.byte_array {
                        global.slots
                    } else {
                        global.slots * 8
                    }
                },
                Vec::len,
            )
        } else if global.byte_array {
            global.slots
        } else {
            global.slots * 8
        };
        generator
            .code
            .resize(generator.code.len().max(global_start + minimum_size), 0);
    }
    generator.mark(exit_count_label);
    generator.code.extend(0_u64.to_le_bytes());
    generator.mark(exit_entries_label);
    generator.code.resize(generator.code.len() + 32 * 16, 0);
    let strings: Vec<_> = generator
        .strings
        .iter()
        .map(|(text, label)| (text.clone(), *label))
        .collect();
    for (text, label) in strings {
        generator.mark(label);
        generator.code.extend(text.as_bytes());
        generator.code.push(0);
    }
    if !executable {
        let common_labels = program
            .globals
            .iter()
            .filter(|global| global.tentative || global.external)
            .filter_map(|global| {
                generator
                    .global_labels
                    .get(&global.name)
                    .copied()
                    .map(|label| (label, global.name.clone()))
            })
            .collect::<BTreeMap<_, _>>();
        let mut internal_fixups = Vec::with_capacity(generator.fixups.len());
        for (at, label) in generator.fixups.drain(..) {
            if let Some(name) = common_labels.get(&label) {
                generator.external_data.push((
                    at,
                    name.clone(),
                    program.weak_symbols.contains(name),
                ));
            } else {
                internal_fixups.push((at, label));
            }
        }
        generator.fixups = internal_fixups;
        let mut internal_absolute_fixups = Vec::with_capacity(generator.absolute_fixups.len());
        for (at, label, addend) in generator.absolute_fixups.drain(..) {
            if let Some(name) = common_labels.get(&label) {
                generator.external_addresses.push((
                    at,
                    name.clone(),
                    program.weak_symbols.contains(name),
                    addend,
                ));
            } else {
                internal_absolute_fixups.push((at, label, addend));
            }
        }
        generator.absolute_fixups = internal_absolute_fixups;
    }
    generator.patch()?;
    let absolute_relocations = generator
        .absolute_fixups
        .iter()
        .map(|(at, label, addend)| {
            generator
                .labels
                .get(label)
                .map(|target| (*at, *target, *addend))
                .ok_or_else(|| {
                    Error::Unsupported("address of external global in static initializer".into())
                })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let external_calls = generator.external_calls.clone();
    let external_addresses = generator.external_addresses.clone();
    let external_data = generator.external_data.clone();
    let mut symbols = if executable {
        vec![Symbol {
            name: "_start".to_owned(),
            value: 0,
            function: true,
            local: false,
            weak: false,
            common: false,
            size: 0,
        }]
    } else {
        Vec::new()
    };
    for (name, label) in &generator.function_labels {
        if let Some(offset) = generator.labels.get(label) {
            let user_defined = program
                .functions
                .iter()
                .any(|function| function.name == *name);
            let runtime_exit = name == "exit" && !user_defined;
            let runtime_bit_builtin = !user_defined && is_bit_builtin_name(name);
            let runtime_nonlocal_jump = !user_defined && is_nonlocal_jump_runtime(name);
            symbols.push(Symbol {
                name: name.clone(),
                value: *offset,
                function: true,
                local: program.local_symbols.contains(name)
                    || (!user_defined
                        && !runtime_exit
                        && !runtime_bit_builtin
                        && !runtime_nonlocal_jump),
                weak: program.weak_symbols.contains(name)
                    || runtime_exit
                    || runtime_bit_builtin
                    || runtime_nonlocal_jump,
                common: false,
                size: 0,
            });
        }
    }
    if !executable {
        for (index, constructor) in program.constructors.iter().enumerate() {
            if let Some(label) = generator.function_labels.get(constructor)
                && let Some(offset) = generator.labels.get(label)
            {
                symbols.push(Symbol {
                    name: format!("__tinycc_ctor.{index}.{constructor}"),
                    value: *offset,
                    function: true,
                    local: true,
                    weak: false,
                    common: false,
                    size: 0,
                });
            }
        }
        for (index, destructor) in program.destructors.iter().enumerate() {
            if let Some(label) = generator.function_labels.get(destructor)
                && let Some(offset) = generator.labels.get(label)
            {
                symbols.push(Symbol {
                    name: format!("__tinycc_dtor.{index}.{destructor}"),
                    value: *offset,
                    function: true,
                    local: true,
                    weak: false,
                    common: false,
                    size: 0,
                });
            }
        }
    }
    for (name, label) in &generator.global_labels {
        if let Some(offset) = generator.labels.get(label) {
            let global = program.globals.iter().find(|global| global.name == *name);
            if global.is_some_and(|global| global.external) {
                continue;
            }
            symbols.push(Symbol {
                name: name.clone(),
                value: *offset,
                function: false,
                local: program.local_symbols.contains(name),
                weak: program.weak_symbols.contains(name),
                common: global.is_some_and(|global| global.tentative),
                size: global.map_or(0, |global| {
                    if let Some(data) = &global.data {
                        data.len()
                    } else if global.byte_array {
                        global.slots
                    } else {
                        global.slots * 8
                    }
                }),
            });
        }
    }
    Ok(Image {
        code: generator.code,
        entry: 0,
        symbols,
        absolute_relocations,
        external_calls,
        external_addresses,
        external_data,
    })
}

struct Gen {
    code: Vec<u8>,
    locals: BTreeMap<String, i32>,
    stack: usize,
    next_label: usize,
    labels: BTreeMap<usize, usize>,
    fixups: Vec<(usize, usize)>,
    function_labels: BTreeMap<String, usize>,
    break_targets: Vec<usize>,
    continue_targets: Vec<usize>,
    strings: BTreeMap<String, usize>,
    global_labels: BTreeMap<String, usize>,
    arrays: BTreeMap<String, usize>,
    vla_arrays: BTreeSet<String>,
    global_arrays: BTreeSet<String>,
    tls_offsets: BTreeMap<String, i32>,
    tls_base_label: Option<usize>,
    tls_extent: usize,
    named_labels: BTreeMap<String, usize>,
    absolute_fixups: Vec<(usize, usize, i64)>,
    external_calls: Vec<(usize, String)>,
    external_addresses: Vec<(usize, String, bool, i64)>,
    external_data: Vec<(usize, String, bool)>,
    function_declarations: BTreeSet<String>,
    weak_symbols: BTreeSet<String>,
    allow_undefined: bool,
    variadic_area: i32,
    named_parameter_count: usize,
}

impl Gen {
    fn emit_start_arguments(&mut self) {
        // argc = *entry_sp; argv = entry_sp + 8; envp = argv + argc * 8 + 8.
        self.code.extend([
            0x49, 0x8b, 0x7d, 0x00, 0x49, 0x8d, 0x75, 0x08, 0x48, 0x8d, 0x54, 0xfe, 0x08,
        ]);
    }

    fn rip_relative(&mut self, opcode: &[u8], label: usize) {
        self.code.extend(opcode);
        let at = self.code.len();
        self.code.extend([0; 4]);
        self.fixups.push((at, label));
    }

    fn emit_exit_registration(&mut self, with_argument: bool, count: usize, entries: usize) {
        let failed = self.new_label();
        self.rip_relative(&[0x48, 0x8b, 0x05], count); // mov count(%rip), %rax
        self.code.extend([0x48, 0x83, 0xf8, 32]);
        self.jump(&[0x0f, 0x83], failed);
        self.rip_relative(&[0x48, 0x8d, 0x0d], entries); // lea entries(%rip), %rcx
        self.code.extend([0x48, 0xc1, 0xe0, 0x04, 0x48, 0x01, 0xc1]);
        self.code.extend([0x48, 0x89, 0x39]);
        if with_argument {
            self.code.extend([0x48, 0x89, 0x71, 0x08]);
        } else {
            self.code.extend([0x48, 0xc7, 0x41, 0x08, 0, 0, 0, 0]);
        }
        self.rip_relative(&[0x48, 0x8b, 0x05], count);
        self.code.extend([0x48, 0xff, 0xc0]);
        self.rip_relative(&[0x48, 0x89, 0x05], count);
        self.code.extend([0x31, 0xc0, 0xc3]);
        self.mark(failed);
        self.code.extend([0xb8, 0xff, 0xff, 0xff, 0xff, 0xc3]);
    }

    fn emit_process_exit(
        &mut self,
        count: usize,
        entries: usize,
        destructors: &[String],
    ) -> Result<(), Error> {
        let loop_label = self.new_label();
        let done = self.new_label();
        self.code.push(0x57); // preserve status and align calls
        for destructor in destructors.iter().rev() {
            self.call_named(destructor)?;
        }
        self.mark(loop_label);
        self.rip_relative(&[0x48, 0x8b, 0x05], count);
        self.code.extend([0x48, 0x85, 0xc0]);
        self.jump(&[0x0f, 0x84], done);
        self.code.extend([0x48, 0xff, 0xc8]);
        self.rip_relative(&[0x48, 0x89, 0x05], count);
        self.rip_relative(&[0x48, 0x8d, 0x0d], entries);
        self.code.extend([0x48, 0xc1, 0xe0, 0x04, 0x48, 0x01, 0xc1]);
        self.code.extend([0x48, 0x8b, 0x71, 0x08, 0x8b, 0x3c, 0x24]);
        self.code.extend([0xff, 0x11]);
        self.jump(&[0xe9], loop_label);
        self.mark(done);
        self.code.extend([0x5f, 0xb8, 60, 0, 0, 0, 0x0f, 0x05]);
        Ok(())
    }

    fn emit_call_arguments(&mut self, arguments: &[Expr]) -> Result<(), Error> {
        if arguments.len() > 6 {
            return Err(Error::Unsupported("more than six call arguments".into()));
        }
        for argument in arguments {
            self.expr(argument)?;
            self.code.push(0x50);
        }
        let pops: [&[u8]; 6] = [
            &[0x5f],
            &[0x5e],
            &[0x5a],
            &[0x59],
            &[0x41, 0x58],
            &[0x41, 0x59],
        ];
        for index in (0..arguments.len()).rev() {
            self.code.extend(pops[index]);
        }
        Ok(())
    }

    fn emit_extended_call_arguments(
        &mut self,
        arguments: &[Expr],
        stack_prefix: usize,
    ) -> Result<usize, Error> {
        let argument_bytes = arguments.len().saturating_sub(6) * 8;
        let padding = (16 - ((stack_prefix + argument_bytes) & 15)) & 15;
        if padding != 0 {
            self.code.extend([0x48, 0x83, 0xec, padding as u8]);
        }
        for argument in arguments.iter().rev() {
            self.expr(argument)?;
            self.code.push(0x50);
        }
        let pops: [&[u8]; 6] = [
            &[0x5f],
            &[0x5e],
            &[0x5a],
            &[0x59],
            &[0x41, 0x58],
            &[0x41, 0x59],
        ];
        for instruction in pops.iter().take(arguments.len().min(6)) {
            self.code.extend(*instruction);
        }
        Ok(argument_bytes + padding)
    }

    fn release_call_stack(&mut self, bytes: usize) {
        if bytes != 0 {
            self.code.extend([0x48, 0x81, 0xc4]);
            self.code.extend((bytes as u32).to_le_bytes());
        }
    }

    fn emit_stdio(&mut self, name: &str, arguments: &[Expr]) -> Result<bool, Error> {
        match name {
            "write" => {
                if arguments.len() != 3 {
                    return Err(Error::Unsupported("write argument count".into()));
                }
                self.emit_call_arguments(arguments)?;
                self.code.extend([0xb8, 1, 0, 0, 0, 0x0f, 0x05]);
            }
            "exit" => {
                self.emit_call_arguments(arguments)?;
                self.call_named("exit")?;
            }
            "fopen" => {
                let [path, Expr::StringLiteral(mode)] = arguments else {
                    return Err(Error::Unsupported("fopen requires a literal mode".into()));
                };
                self.expr(path)?;
                self.code.extend([0x48, 0x89, 0xc6]);
                self.code.extend([0xbf, 0x9c, 0xff, 0xff, 0xff]);
                let flags = if mode.starts_with('w') { 577_u32 } else { 0 };
                self.code.push(0xba);
                self.code.extend(flags.to_le_bytes());
                self.code.extend([0x41, 0xba]);
                self.code.extend(0o644_u32.to_le_bytes());
                self.code.push(0xb8);
                self.code.extend(257_u32.to_le_bytes());
                self.code.extend([0x0f, 0x05]);
            }
            "fread" | "fwrite" => {
                if arguments.len() != 4 {
                    return Err(Error::Unsupported(format!("{name} argument count")));
                }
                self.emit_call_arguments(arguments)?;
                self.code.extend([0x49, 0x89, 0xf0]);
                self.code.extend([0x48, 0x0f, 0xaf, 0xd6]);
                self.code.extend([0x48, 0x89, 0xfe, 0x48, 0x89, 0xcf]);
                self.code.extend([0xb8]);
                self.code
                    .extend(if name == "fwrite" { 1_u32 } else { 0_u32 }.to_le_bytes());
                self.code.extend([0x0f, 0x05]);
                self.code.extend([0x31, 0xd2, 0x49, 0xf7, 0xf0]);
            }
            "fclose" => {
                self.emit_call_arguments(arguments)?;
                self.code.extend([0xb8, 3, 0, 0, 0, 0x0f, 0x05]);
            }
            "fflush" => {
                self.emit_call_arguments(arguments)?;
                self.code.extend([0x31, 0xc0]);
            }
            "fgetc" | "getc" => {
                self.emit_call_arguments(arguments)?;
                let failed = self.new_label();
                let done = self.new_label();
                self.code.extend([0x48, 0x83, 0xec, 0x08, 0x48, 0x89, 0xe6]);
                self.code.extend([0xba, 1, 0, 0, 0, 0x31, 0xc0, 0x0f, 0x05]);
                self.code.extend([0x48, 0x83, 0xf8, 0x01]);
                self.jump(&[0x0f, 0x85], failed);
                self.code.extend([0x48, 0x0f, 0xb6, 0x04, 0x24]);
                self.jump(&[0xe9], done);
                self.mark(failed);
                self.code.extend([0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff]);
                self.mark(done);
                self.code.extend([0x48, 0x83, 0xc4, 0x08]);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn emit_buffer_byte(&mut self, byte: u8) {
        self.code.extend([0x48, 0x8b, 0x0c, 0x24]);
        self.code.extend([0xc6, 0x01, byte]);
        self.code.extend([0x48, 0xff, 0x04, 0x24]);
    }

    fn emit_sprintf(&mut self, arguments: &[Expr]) -> Result<(), Error> {
        let [destination, Expr::StringLiteral(format), values @ ..] = arguments else {
            return Err(Error::Unsupported(
                "sprintf requires a destination and literal format".into(),
            ));
        };
        self.expr(destination)?;
        self.code.push(0x50);
        let mut values = values.iter();
        let bytes = format.as_bytes();
        let mut index = 0_usize;
        while index < bytes.len() {
            if bytes[index] != b'%' {
                self.emit_buffer_byte(bytes[index]);
                index += 1;
                continue;
            }
            index += 1;
            if bytes.get(index) == Some(&b'%') {
                self.emit_buffer_byte(b'%');
                index += 1;
                continue;
            }
            let zero_pad = bytes.get(index) == Some(&b'0');
            if zero_pad {
                index += 1;
            }
            let mut width = 0_i64;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                width = width * 10 + i64::from(bytes[index] - b'0');
                index += 1;
            }
            let conversion = bytes
                .get(index)
                .copied()
                .ok_or_else(|| Error::Unsupported("unterminated sprintf conversion".into()))?;
            index += 1;
            let value = values
                .next()
                .ok_or_else(|| Error::Unsupported("too few sprintf arguments".into()))?;
            match conversion {
                b'd' | b'i' | b'u' => {
                    self.expr(value)?;
                    self.code.push(0x50);
                    self.code.extend([0x5e, 0x5f]);
                    self.code.extend([0x48, 0xba]);
                    self.code
                        .extend(if zero_pad { width } else { 0 }.to_le_bytes());
                    self.call_named("__tinycc_format_int")?;
                    self.code.push(0x50);
                }
                b'c' => {
                    self.expr(value)?;
                    self.code.extend([0x48, 0x8b, 0x0c, 0x24, 0x88, 0x01]);
                    self.code.extend([0x48, 0xff, 0x04, 0x24]);
                }
                b's' => {
                    self.expr(value)?;
                    self.code.push(0x50);
                    self.code.extend([0x5e, 0x5f]);
                    self.call_named("__tinycc_format_string")?;
                    self.code.push(0x50);
                }
                _ => {
                    return Err(Error::Unsupported(format!(
                        "sprintf conversion {:?}",
                        conversion as char
                    )));
                }
            }
        }
        if values.next().is_some() {
            return Err(Error::Unsupported("too many sprintf arguments".into()));
        }
        self.emit_buffer_byte(0);
        self.code.extend([0x58, 0x31, 0xc0]);
        Ok(())
    }

    fn emit_printf(&mut self, arguments: &[Expr]) -> Result<(), Error> {
        let Some(format) = arguments.first().and_then(static_string) else {
            return Err(Error::Unsupported(
                "printf requires a literal format".into(),
            ));
        };
        for value in arguments[1..].iter().rev() {
            self.expr(value)?;
            self.code.push(0x50);
        }
        let mut values = arguments[1..].iter();
        let mut bytes = format.bytes().peekable();
        while let Some(byte) = bytes.next() {
            if byte != b'%' {
                self.code.push(0xbf);
                self.code.extend(u32::from(byte).to_le_bytes());
                self.call_named("putchar")?;
                continue;
            }
            let mut conversion = bytes.next();
            let mut zero_width = 0_usize;
            let mut field_width = 0_usize;
            let mut precision = None;
            if conversion == Some(b'0') {
                while bytes.peek().is_some_and(u8::is_ascii_digit) {
                    zero_width = zero_width * 10 + usize::from(bytes.next().unwrap() - b'0');
                }
                conversion = bytes.next();
            } else if conversion.is_some_and(|byte| byte.is_ascii_digit()) {
                field_width = usize::from(conversion.unwrap() - b'0');
                while bytes.peek().is_some_and(u8::is_ascii_digit) {
                    field_width = field_width * 10 + usize::from(bytes.next().unwrap() - b'0');
                }
                conversion = bytes.next();
            }
            if conversion == Some(b'.') {
                let mut digits = 0_usize;
                while bytes.peek().is_some_and(u8::is_ascii_digit) {
                    digits = digits * 10 + usize::from(bytes.next().unwrap() - b'0');
                }
                precision = Some(digits);
                conversion = bytes.next();
            }
            match conversion {
                Some(b'%') => {
                    self.code.push(0xbf);
                    self.code.extend(u32::from(b'%').to_le_bytes());
                    self.call_named("putchar")?;
                }
                Some(b'd') | Some(b'i') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x63, 0xf8]);
                    if field_width == 0 {
                        self.call_named("__tinycc_print_int")?;
                    } else {
                        self.code.push(0xbe);
                        self.code.extend((field_width as u32).to_le_bytes());
                        self.call_named("__tinycc_print_int_width")?;
                    }
                }
                Some(b'u') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_unsigned")?;
                }
                Some(b'o') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_octal")?;
                }
                Some(b'X') if zero_width == 4 => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex4")?;
                }
                Some(b'X') if zero_width == 8 => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex8")?;
                }
                Some(b'x') if zero_width == 2 => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc0]);
                    self.code.push(0x50);
                    self.code.extend([0x48, 0x83, 0xf8, 0x10]);
                    let enough_digits = self.new_label();
                    self.jump(&[0x0f, 0x83], enough_digits);
                    self.code.push(0xbf);
                    self.code.extend(u32::from(b'0').to_le_bytes());
                    self.call_named("putchar")?;
                    self.mark(enough_digits);
                    self.code.extend([0x5f]);
                    self.call_named("__tinycc_print_hex")?;
                }
                Some(b'x') if zero_width == 4 => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex4_lower")?;
                }
                Some(b'x') if zero_width == 8 => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex8_lower")?;
                }
                Some(b'X') if zero_width == 2 => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex2")?;
                }
                Some(b'x' | b'X') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex")?;
                }
                Some(b'p') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    let non_null = self.new_label();
                    let done = self.new_label();
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x85, 0xc0]);
                    self.jump(&[0x0f, 0x85], non_null);
                    for byte in b"(nil)" {
                        self.code.push(0xbf);
                        self.code.extend(u32::from(*byte).to_le_bytes());
                        self.call_named("putchar")?;
                    }
                    self.jump(&[0xe9], done);
                    self.mark(non_null);
                    self.code.push(0x50);
                    self.code.push(0xbf);
                    self.code.extend(u32::from(b'0').to_le_bytes());
                    self.call_named("putchar")?;
                    self.code.push(0xbf);
                    self.code.extend(u32::from(b'x').to_le_bytes());
                    self.call_named("putchar")?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named("__tinycc_print_hex")?;
                    self.mark(done);
                }
                Some(b'l') => {
                    let mut conversion = bytes.next();
                    if conversion == Some(b'l') {
                        conversion = bytes.next();
                    }
                    if !matches!(conversion, Some(b'd' | b'i' | b'u' | b'x')) {
                        return Err(Error::Unsupported(format!(
                            "printf long conversion {conversion:?}"
                        )));
                    }
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named(if conversion == Some(b'x') && zero_width == 2 {
                        "__tinycc_print_hex2_lower"
                    } else if conversion == Some(b'x') && zero_width == 16 {
                        "__tinycc_print_hex16_lower"
                    } else if conversion == Some(b'u') {
                        "__tinycc_print_unsigned"
                    } else if conversion == Some(b'x') {
                        "__tinycc_print_hex"
                    } else {
                        "__tinycc_print_int"
                    })?;
                }
                Some(b'c' | b'C') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named("putchar")?;
                }
                Some(b's') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named("__tinycc_print_string")?;
                }
                Some(b'f' | b'a') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named(if conversion == Some(b'a') {
                        "__tinycc_print_g"
                    } else if precision == Some(1) {
                        "__tinycc_print_float1"
                    } else {
                        "__tinycc_print_float"
                    })?;
                }
                Some(b'g') => {
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named("__tinycc_print_g")?;
                }
                Some(b'L') => {
                    let conversion = bytes.next();
                    if !matches!(
                        conversion,
                        Some(b'd' | b'i' | b'u' | b'x' | b'f' | b'g' | b'a')
                    ) {
                        return Err(Error::Unsupported(format!(
                            "printf L conversion {conversion:?}"
                        )));
                    }
                    values
                        .next()
                        .ok_or_else(|| Error::Unsupported("too few printf arguments".into()))?;
                    self.code.push(0x58);
                    self.code.extend([0x48, 0x89, 0xc7]);
                    self.call_named(if matches!(conversion, Some(b'g' | b'a')) {
                        "__tinycc_print_g"
                    } else if conversion == Some(b'f') {
                        "__tinycc_print_float"
                    } else if conversion == Some(b'u') {
                        "__tinycc_print_unsigned"
                    } else if conversion == Some(b'x') {
                        "__tinycc_print_hex"
                    } else {
                        "__tinycc_print_int"
                    })?;
                }
                other => return Err(Error::Unsupported(format!("printf conversion {other:?}"))),
            }
        }
        if values.next().is_some() {
            return Err(Error::Unsupported("too many printf arguments".into()));
        }
        self.code.extend([0x31, 0xc0]);
        Ok(())
    }

    fn emit_putchar(&mut self) {
        // int putchar(int): one-byte write(1, &byte, 1), returning the byte.
        self.code.extend([
            0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x10, 0x40, 0x88, 0x7d, 0xff, 0xb8, 0x01,
            0x00, 0x00, 0x00, 0xbf, 0x01, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x75, 0xff, 0xba, 0x01,
            0x00, 0x00, 0x00, 0x0f, 0x05, 0x0f, 0xb6, 0x45, 0xff, 0xc9, 0xc3,
        ]);
    }

    fn emit_assert(&mut self) {
        // Freestanding assertion support: successful assertions return zero;
        // failures terminate through the Linux syscall ABI without libc.
        let succeeded = self.new_label();
        self.code.extend([0x48, 0x85, 0xff]);
        self.jump(&[0x0f, 0x85], succeeded);
        self.code.extend([0xbf, 134, 0, 0, 0]);
        self.code.extend([0xb8, 60, 0, 0, 0, 0x0f, 0x05]);
        self.mark(succeeded);
        self.code.extend([0x31, 0xc0, 0xc3]);
    }

    fn emit_abort(&mut self) {
        self.code.extend([0xbf, 134, 0, 0, 0]);
        self.code.extend([0xb8, 60, 0, 0, 0, 0x0f, 0x05]);
    }

    fn emit_pthread_create(&mut self) -> Result<(), Error> {
        let allocation = (1_048_576_usize + 32 + self.tls_extent).next_multiple_of(16);
        self.code.extend([
            0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x49, 0x89, 0xfc, 0x49, 0x89, 0xd5, 0x49,
            0x89, 0xce, 0x31, 0xff, 0xbe,
        ]);
        self.code.extend((allocation as u32).to_le_bytes());
        self.code.extend([
            0xba, 3, 0, 0, 0, 0x41, 0xba, 0x22, 0, 0, 0, 0x49, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff,
            0x45, 0x31, 0xc9, 0xb8, 9, 0, 0, 0, 0x0f, 0x05, 0x48, 0x89, 0xc3,
        ]);
        if let Some(template) = self.tls_base_label {
            self.code.extend([0x48, 0x8d, 0x35]);
            let at = self.code.len();
            self.code.extend([0; 4]);
            self.fixups.push((at, template));
            self.code.extend([0x48, 0x8d, 0x7b, 32, 0xb9]);
            self.code.extend((self.tls_extent as u32).to_le_bytes());
            self.code.extend([0xf3, 0xa4]);
        }
        self.code.extend([0xbf]);
        self.code.extend(273_u32.to_le_bytes());
        self.code.extend([0x48, 0x8d, 0xb3]);
        self.code.extend(((allocation - 16) as i32).to_le_bytes());
        self.code.extend([
            0x31, 0xd2, 0x45, 0x31, 0xd2, 0x45, 0x31, 0xc0, 0x45, 0x31, 0xc9, 0xb8, 56, 0, 0, 0,
            0x0f, 0x05, 0x48, 0x85, 0xc0,
        ]);
        let child = self.new_label();
        self.jump(&[0x0f, 0x84], child);
        self.code.extend([
            0x48, 0x89, 0x03, 0x49, 0x89, 0x1c, 0x24, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b,
            0x31, 0xc0, 0xc3,
        ]);
        self.mark(child);
        self.code.extend([
            0x4c, 0x8d, 0x7b, 32, 0x4c, 0x89, 0xf7, 0x41, 0xff, 0xd5, 0x48, 0x89, 0x43, 8, 0x48,
            0x89, 0xc7, 0xb8, 60, 0, 0, 0, 0x0f, 0x05,
        ]);
        Ok(())
    }

    fn emit_pthread_join(&mut self) {
        self.code.extend([
            0x53, 0x41, 0x54, 0x48, 0x89, 0xfb, 0x49, 0x89, 0xf4, 0x48, 0x8b, 0x3b, 0x31, 0xf6,
            0x31, 0xd2, 0x45, 0x31, 0xd2, 0xb8, 61, 0, 0, 0, 0x0f, 0x05, 0x4d, 0x85, 0xe4,
        ]);
        let done = self.new_label();
        self.jump(&[0x0f, 0x84], done);
        self.code
            .extend([0x48, 0x8b, 0x43, 8, 0x49, 0x89, 0x04, 0x24]);
        self.mark(done);
        self.code.extend([0x31, 0xc0, 0x41, 0x5c, 0x5b, 0xc3]);
    }

    fn emit_print_unsigned(&mut self) {
        let digits = self.new_label();
        self.code.extend([
            0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xf8, 0x48, 0x8d, 0x75,
            0xff,
        ]);
        self.mark(digits);
        self.code.extend([
            0x31, 0xd2, 0xb9, 10, 0, 0, 0, 0x48, 0xf7, 0xf1, 0x48, 0xff, 0xce, 0x80, 0xc2, b'0',
            0x88, 0x16, 0x48, 0x85, 0xc0,
        ]);
        self.jump(&[0x0f, 0x85], digits);
        self.code.extend([
            0x48, 0x8d, 0x55, 0xff, 0x48, 0x29, 0xf2, 0xb8, 1, 0, 0, 0, 0xbf, 1, 0, 0, 0, 0x0f,
            0x05, 0xc9, 0xc3,
        ]);
    }

    fn emit_print_hex(&mut self) {
        let digits = self.new_label();
        let decimal_digit = self.new_label();
        let store = self.new_label();
        self.code.extend([
            0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xf8, 0x48, 0x8d, 0x75,
            0xff,
        ]);
        self.mark(digits);
        self.code.extend([
            0x31, 0xd2, 0xb9, 16, 0, 0, 0, 0x48, 0xf7, 0xf1, 0x48, 0xff, 0xce, 0x80, 0xfa, 9,
        ]);
        self.jump(&[0x0f, 0x86], decimal_digit);
        self.code.extend([0x80, 0xc2, 87]);
        self.jump(&[0xe9], store);
        self.mark(decimal_digit);
        self.code.extend([0x80, 0xc2, b'0']);
        self.mark(store);
        self.code.extend([0x88, 0x16, 0x48, 0x85, 0xc0]);
        self.jump(&[0x0f, 0x85], digits);
        self.code.extend([
            0x48, 0x8d, 0x55, 0xff, 0x48, 0x29, 0xf2, 0xb8, 1, 0, 0, 0, 0xbf, 1, 0, 0, 0, 0x0f,
            0x05, 0xc9, 0xc3,
        ]);
    }

    fn emit_print_float(&mut self, precision: u32) -> Result<(), Error> {
        let positive = self.new_label();
        let signed_range = self.new_label();
        let not_a_number = self.new_label();
        let digits = self.new_label();
        self.code.extend([
            0x55, 0x48, 0x89, 0xe5, 0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x48, 0x89, 0xfb,
            0x48, 0x85, 0xdb,
        ]);
        self.jump(&[0x0f, 0x89], positive);
        self.code.extend([0xbf, 45, 0, 0, 0]);
        self.call_named("putchar")?;
        self.code.extend([0x48, 0xb8]);
        self.code.extend(0x7fff_ffff_ffff_ffff_u64.to_le_bytes());
        self.code.extend([0x48, 0x21, 0xc3]);
        self.mark(positive);
        self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc3]);
        self.code.extend([0x48, 0xb8]);
        self.code
            .extend((9_223_372_036_854_775_808_f64).to_bits().to_le_bytes());
        self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc8]);
        self.code.extend([0x66, 0x0f, 0x2e, 0xc1]);
        self.jump(&[0x0f, 0x8a], not_a_number);
        self.jump(&[0x0f, 0x82], signed_range);
        self.code.extend([0xf2, 0x0f, 0x5c, 0xc1]);
        self.code.extend([0xf2, 0x48, 0x0f, 0x2c, 0xf8]);
        self.code.extend([0x48, 0xb8]);
        self.code.extend(0x8000_0000_0000_0000_u64.to_le_bytes());
        self.code.extend([0x48, 0x01, 0xc7]);
        self.call_named("__tinycc_print_unsigned")?;
        self.code.extend([0xbf, 46, 0, 0, 0]);
        self.call_named("putchar")?;
        for _ in 0..precision {
            self.code.extend([0xbf, 48, 0, 0, 0]);
            self.call_named("putchar")?;
        }
        self.code.extend([
            0x31, 0xc0, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b, 0xc9, 0xc3,
        ]);
        self.mark(not_a_number);
        for byte in b"nan" {
            self.code.extend([0xbf, *byte, 0, 0, 0]);
            self.call_named("putchar")?;
        }
        self.code.extend([
            0x31, 0xc0, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b, 0xc9, 0xc3,
        ]);
        self.mark(signed_range);
        self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc3]);
        self.code.extend([0xf2, 0x48, 0x0f, 0x2c, 0xd8]);
        self.code.extend([0x48, 0x89, 0xdf]);
        self.call_named("__tinycc_print_int")?;
        self.code.extend([0xbf, 46, 0, 0, 0]);
        self.call_named("putchar")?;
        self.code.extend([0xf2, 0x48, 0x0f, 0x2a, 0xcb]);
        self.code.extend([0xf2, 0x0f, 0x5c, 0xc1]);
        self.code.extend([0x48, 0xb8]);
        let scale = 10_u64.pow(precision);
        self.code.extend((scale as f64).to_bits().to_le_bytes());
        self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc8]);
        self.code.extend([0xf2, 0x0f, 0x59, 0xc1]);
        self.code.extend([0x48, 0xb8]);
        self.code.extend(0.5_f64.to_bits().to_le_bytes());
        self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc8]);
        self.code.extend([0xf2, 0x0f, 0x58, 0xc1]);
        self.code.extend([0xf2, 0x4c, 0x0f, 0x2c, 0xe0]);
        self.code.extend([0x49, 0xbd]);
        self.code.extend((scale / 10).to_le_bytes());
        self.code.extend([0x41, 0xbe]);
        self.code.extend(precision.to_le_bytes());
        self.mark(digits);
        self.code.extend([
            0x4c, 0x89, 0xe0, 0x31, 0xd2, 0x49, 0xf7, 0xf5, 0x49, 0x89, 0xd4, 0x83, 0xc0, 48, 0x89,
            0xc7,
        ]);
        self.call_named("putchar")?;
        self.code.extend([
            0x4c, 0x89, 0xe8, 0x31, 0xd2, 0xb9, 10, 0, 0, 0, 0x48, 0xf7, 0xf1, 0x49, 0x89, 0xc5,
            0x41, 0xff, 0xce,
        ]);
        self.jump(&[0x0f, 0x85], digits);
        self.code.extend([
            0x31, 0xc0, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b, 0xc9, 0xc3,
        ]);
        Ok(())
    }

    fn emit_puts(&mut self) -> Result<(), Error> {
        let repeat = self.new_label();
        let newline = self.new_label();
        self.code
            .extend([0x55, 0x48, 0x89, 0xe5, 0x53, 0x48, 0x89, 0xfb]);
        self.mark(repeat);
        self.code.extend([0x0f, 0xb6, 0x3b, 0x40, 0x84, 0xff]);
        self.jump(&[0x0f, 0x84], newline);
        self.call_named("putchar")?;
        self.code.extend([0x48, 0xff, 0xc3]);
        self.jump(&[0xe9], repeat);
        self.mark(newline);
        self.code.extend([0xbf, 10, 0, 0, 0]);
        self.call_named("putchar")?;
        self.code.extend([0x31, 0xc0, 0x5b, 0xc9, 0xc3]);
        Ok(())
    }

    fn emit_fprintf(&mut self) -> Result<(), Error> {
        self.code.extend([0x55, 0x48, 0x89, 0xe5, 0x48, 0x89, 0xd7]);
        self.call_named("__tinycc_print_int")?;
        self.code.extend([0xbf, 10, 0, 0, 0]);
        self.call_named("putchar")?;
        self.code.extend([0x31, 0xc0, 0xc9, 0xc3]);
        Ok(())
    }

    fn emit_print_string(&mut self) -> Result<(), Error> {
        let repeat = self.new_label();
        let done = self.new_label();
        self.code
            .extend([0x55, 0x48, 0x89, 0xe5, 0x53, 0x48, 0x89, 0xfb]);
        self.mark(repeat);
        self.code.extend([0x0f, 0xb6, 0x3b, 0x40, 0x84, 0xff]);
        self.jump(&[0x0f, 0x84], done);
        self.call_named("putchar")?;
        self.code.extend([0x48, 0xff, 0xc3]);
        self.jump(&[0xe9], repeat);
        self.mark(done);
        self.code.extend([0x31, 0xc0, 0x5b, 0xc9, 0xc3]);
        Ok(())
    }

    fn emit_strcpy(&mut self) {
        let repeat = self.new_label();
        self.code.extend([0x55, 0x48, 0x89, 0xe5, 0x48, 0x89, 0xf8]);
        self.mark(repeat);
        self.code.extend([
            0x8a, 0x16, 0x88, 0x17, 0x48, 0xff, 0xc6, 0x48, 0xff, 0xc7, 0x84, 0xd2,
        ]);
        self.jump(&[0x0f, 0x85], repeat);
        self.code.extend([0xc9, 0xc3]);
    }

    fn emit_strlen(&mut self) {
        let repeat = self.new_label();
        let done = self.new_label();
        self.code.extend([0x31, 0xc0]);
        self.mark(repeat);
        self.code.extend([0x80, 0x3c, 0x07, 0x00]);
        self.jump(&[0x0f, 0x84], done);
        self.code.extend([0x48, 0xff, 0xc0]);
        self.jump(&[0xe9], repeat);
        self.mark(done);
        self.code.push(0xc3);
    }

    fn emit_bit_builtin(&mut self, name: &str) {
        let wide = name.ends_with('l');
        let family = name.trim_end_matches('l');
        match family {
            "ffs" => {
                let zero = self.new_label();
                self.code.extend([0x31, 0xc0]);
                self.code.extend(if wide {
                    &[0x48, 0x85, 0xff][..]
                } else {
                    &[0x85, 0xff][..]
                });
                self.jump(&[0x0f, 0x84], zero);
                self.code.extend(if wide {
                    &[0x48, 0x0f, 0xbc, 0xc7, 0x48, 0xff, 0xc0][..]
                } else {
                    &[0x0f, 0xbc, 0xc7, 0xff, 0xc0][..]
                });
                self.mark(zero);
                self.code.push(0xc3);
            }
            "clz" | "ctz" => {
                self.code
                    .extend(if wide { &[0x48, 0x0f][..] } else { &[0x0f][..] });
                self.code
                    .extend([if family == "clz" { 0xbd } else { 0xbc }, 0xc7]);
                if family == "clz" {
                    self.code.extend([0x83, 0xf0, if wide { 63 } else { 31 }]);
                }
                self.code.push(0xc3);
            }
            "popcount" | "parity" => {
                self.code.push(0xf3);
                if wide {
                    self.code.push(0x48);
                }
                self.code.extend([0x0f, 0xb8, 0xc7]);
                if family == "parity" {
                    self.code.extend([0x83, 0xe0, 1]);
                }
                self.code.push(0xc3);
            }
            "clrsb" => {
                let zero = self.new_label();
                let done = self.new_label();
                if wide {
                    self.code.extend([
                        0x48, 0x89, 0xf8, 0x48, 0xc1, 0xf8, 0x3f, 0x48, 0x31, 0xf8, 0x48, 0x85,
                        0xc0,
                    ]);
                } else {
                    self.code
                        .extend([0x89, 0xf8, 0xc1, 0xf8, 0x1f, 0x31, 0xf8, 0x85, 0xc0]);
                }
                self.jump(&[0x0f, 0x84], zero);
                self.code.extend(if wide {
                    &[0x48, 0x0f, 0xbd, 0xc0][..]
                } else {
                    &[0x0f, 0xbd, 0xc0][..]
                });
                self.code.extend([
                    0xb9,
                    if wide { 62 } else { 30 },
                    0,
                    0,
                    0,
                    0x29,
                    0xc1,
                    0x89,
                    0xc8,
                ]);
                self.jump(&[0xe9], done);
                self.mark(zero);
                self.code
                    .extend([0xb8, if wide { 63 } else { 31 }, 0, 0, 0]);
                self.mark(done);
                self.code.push(0xc3);
            }
            _ => unreachable!(),
        }
    }

    fn emit_setjmp(&mut self) {
        self.code.extend([
            0x48, 0x89, 0x1f, 0x48, 0x89, 0x6f, 0x08, 0x4c, 0x89, 0x67, 0x10, 0x4c, 0x89, 0x6f,
            0x18, 0x4c, 0x89, 0x77, 0x20, 0x4c, 0x89, 0x7f, 0x28, 0x48, 0x8d, 0x44, 0x24, 0x08,
            0x48, 0x89, 0x47, 0x30, 0x48, 0x8b, 0x04, 0x24, 0x48, 0x89, 0x47, 0x38, 0x31, 0xc0,
            0xc3,
        ]);
    }

    fn emit_longjmp(&mut self) {
        self.code.extend([
            0x48, 0x8b, 0x1f, 0x48, 0x8b, 0x6f, 0x08, 0x4c, 0x8b, 0x67, 0x10, 0x4c, 0x8b, 0x6f,
            0x18, 0x4c, 0x8b, 0x77, 0x20, 0x4c, 0x8b, 0x7f, 0x28, 0x89, 0xf0, 0x83, 0xf8, 0x01,
            0x83, 0xd0, 0x00, 0x48, 0x8b, 0x67, 0x30, 0xff, 0x67, 0x38,
        ]);
    }

    fn emit_sem_wait(&mut self) {
        let retry = self.new_label();
        let sleep = self.new_label();
        self.mark(retry);
        self.code.extend([0x8b, 0x07, 0x85, 0xc0]);
        self.jump(&[0x0f, 0x8e], sleep);
        self.code.extend([0x8d, 0x50, 0xff, 0xf0, 0x0f, 0xb1, 0x17]);
        self.jump(&[0x0f, 0x85], retry);
        self.code.extend([0x31, 0xc0, 0xc3]);
        self.mark(sleep);
        self.code.extend([
            0x31, 0xf6, 0x31, 0xd2, 0x45, 0x31, 0xd2, 0x45, 0x31, 0xc0, 0x45, 0x31, 0xc9, 0xb8,
            202, 0, 0, 0, 0x0f, 0x05,
        ]);
        self.jump(&[0xe9], retry);
    }

    fn emit_sigaction(&mut self, restorer: usize) {
        let invoke = self.new_label();
        self.code.extend([0x48, 0x85, 0xf6]);
        self.jump(&[0x0f, 0x84], invoke);
        self.code
            .extend([0x48, 0x81, 0x4e, 0x08, 0, 0, 0, 4, 0x48, 0x8d, 0x05]);
        let at = self.code.len();
        self.code.extend([0; 4]);
        self.fixups.push((at, restorer));
        self.code.extend([0x48, 0x89, 0x46, 0x10]);
        self.mark(invoke);
        self.code
            .extend([0x41, 0xba, 8, 0, 0, 0, 0xb8, 13, 0, 0, 0, 0x0f, 0x05, 0xc3]);
    }

    fn emit_compare(&mut self, bounded: bool) {
        let repeat = self.new_label();
        let different = self.new_label();
        let equal = self.new_label();
        if bounded {
            self.code.extend([0x48, 0x85, 0xd2]);
            self.jump(&[0x0f, 0x84], equal);
        }
        self.mark(repeat);
        self.code
            .extend([0x0f, 0xb6, 0x07, 0x0f, 0xb6, 0x0e, 0x39, 0xc8]);
        self.jump(&[0x0f, 0x85], different);
        self.code.extend([0x85, 0xc0]);
        self.jump(&[0x0f, 0x84], equal);
        self.code.extend([0x48, 0xff, 0xc7, 0x48, 0xff, 0xc6]);
        if bounded {
            self.code.extend([0x48, 0xff, 0xca]);
            self.jump(&[0x0f, 0x84], equal);
        }
        self.jump(&[0xe9], repeat);
        self.mark(different);
        self.code.extend([0x29, 0xc8, 0x48, 0x98, 0xc3]);
        self.mark(equal);
        self.code.extend([0x31, 0xc0, 0xc3]);
    }

    fn emit_copy_n(&mut self) {
        let repeat = self.new_label();
        let done = self.new_label();
        self.code.extend([0x48, 0x89, 0xf8, 0x48, 0x85, 0xd2]);
        self.jump(&[0x0f, 0x84], done);
        self.mark(repeat);
        self.code.extend([
            0x8a, 0x0e, 0x88, 0x0f, 0x48, 0xff, 0xc6, 0x48, 0xff, 0xc7, 0x48, 0xff, 0xca,
        ]);
        self.jump(&[0x0f, 0x85], repeat);
        self.mark(done);
        self.code.push(0xc3);
    }

    fn emit_memset(&mut self) {
        let repeat = self.new_label();
        let done = self.new_label();
        self.code.extend([0x48, 0x89, 0xf8, 0x48, 0x85, 0xd2]);
        self.jump(&[0x0f, 0x84], done);
        self.mark(repeat);
        self.code
            .extend([0x40, 0x88, 0x37, 0x48, 0xff, 0xc7, 0x48, 0xff, 0xca]);
        self.jump(&[0x0f, 0x85], repeat);
        self.mark(done);
        self.code.push(0xc3);
    }

    fn emit_malloc(&mut self) {
        self.code.extend([
            0x48, 0x89, 0xfe, 0x48, 0x31, 0xff, 0xba, 3, 0, 0, 0, 0x41, 0xba, 0x22, 0, 0, 0, 0x49,
            0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0x45, 0x31, 0xc9, 0xb8, 9, 0, 0, 0, 0x0f, 0x05,
            0xc3,
        ]);
    }

    fn emit_calloc(&mut self) {
        self.code.extend([0x48, 0x0f, 0xaf, 0xfe]);
        self.emit_malloc();
    }

    fn emit_realloc(&mut self) {
        self.code.extend([0x48, 0x89, 0xf7]);
        self.emit_malloc();
    }

    fn emit_strdup(&mut self) -> Result<(), Error> {
        let copy = self.new_label();
        let done = self.new_label();
        self.code.extend([0x53, 0x48, 0x89, 0xfb]);
        self.call_named("strlen")?;
        self.code.extend([0x48, 0xff, 0xc0, 0x48, 0x89, 0xc7]);
        self.call_named("malloc")?;
        self.code.extend([0x48, 0x89, 0xc7, 0x48, 0x89, 0xde]);
        self.mark(copy);
        self.code.extend([
            0x8a, 0x16, 0x88, 0x17, 0x48, 0xff, 0xc6, 0x48, 0xff, 0xc7, 0x84, 0xd2,
        ]);
        self.jump(&[0x0f, 0x85], copy);
        self.mark(done);
        self.code.extend([0x5b, 0xc3]);
        Ok(())
    }

    fn emit_strcat(&mut self) {
        let find = self.new_label();
        let copy = self.new_label();
        let done = self.new_label();
        self.code.extend([0x48, 0x89, 0xf8]);
        self.mark(find);
        self.code.extend([0x80, 0x3f, 0x00]);
        self.jump(&[0x0f, 0x84], copy);
        self.code.extend([0x48, 0xff, 0xc7]);
        self.jump(&[0xe9], find);
        self.mark(copy);
        self.code.extend([
            0x8a, 0x0e, 0x88, 0x0f, 0x48, 0xff, 0xc6, 0x48, 0xff, 0xc7, 0x84, 0xc9,
        ]);
        self.jump(&[0x0f, 0x85], copy);
        self.mark(done);
        self.code.push(0xc3);
    }

    fn emit_strncat(&mut self) {
        let find = self.new_label();
        let copy = self.new_label();
        let done = self.new_label();
        self.code.extend([0x48, 0x89, 0xf8]);
        self.mark(find);
        self.code.extend([0x80, 0x3f, 0x00]);
        self.jump(&[0x0f, 0x84], copy);
        self.code.extend([0x48, 0xff, 0xc7]);
        self.jump(&[0xe9], find);
        self.mark(copy);
        self.code.extend([0x48, 0x85, 0xd2]);
        self.jump(&[0x0f, 0x84], done);
        self.code.extend([0x8a, 0x0e, 0x84, 0xc9]);
        self.jump(&[0x0f, 0x84], done);
        self.code.extend([
            0x88, 0x0f, 0x48, 0xff, 0xc6, 0x48, 0xff, 0xc7, 0x48, 0xff, 0xca,
        ]);
        self.jump(&[0xe9], copy);
        self.mark(done);
        self.code.extend([0xc6, 0x07, 0x00, 0xc3]);
    }

    fn emit_strchr(&mut self, reverse: bool) {
        let repeat = self.new_label();
        let found = self.new_label();
        let done = self.new_label();
        self.code.extend([0x40, 0x88, 0xf2]);
        if reverse {
            self.code.extend([0x31, 0xc0]);
        }
        self.mark(repeat);
        self.code.extend([0x8a, 0x0f, 0x38, 0xd1]);
        if reverse {
            let skip = self.new_label();
            self.jump(&[0x0f, 0x85], skip);
            self.code.extend([0x48, 0x89, 0xf8]);
            self.mark(skip);
        } else {
            self.jump(&[0x0f, 0x84], found);
        }
        self.code.extend([0x84, 0xc9]);
        self.jump(&[0x0f, 0x84], done);
        self.code.extend([0x48, 0xff, 0xc7]);
        self.jump(&[0xe9], repeat);
        if !reverse {
            self.mark(found);
            self.code.extend([0x48, 0x89, 0xf8, 0xc3]);
        }
        self.mark(done);
        if !reverse {
            self.code.extend([0x31, 0xc0]);
        }
        self.code.push(0xc3);
    }

    fn function(&mut self, function: &Function) -> Result<(), Error> {
        self.locals.clear();
        self.arrays.clear();
        self.vla_arrays.clear();
        self.named_labels.clear();
        self.stack = 0;
        for param in &function.params {
            self.allocate(param);
        }
        self.collect(&function.body);
        const VARIADIC_SLOTS: usize = 38;
        self.variadic_area = self.stack as i32 + 8;
        self.named_parameter_count = function.params.len();
        let frame = (self.stack + VARIADIC_SLOTS * 8).div_ceil(16) * 16;
        self.code.extend([0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec]);
        self.code.extend((frame as u32).to_le_bytes());
        let registers: [[u8; 3]; 6] = [
            [0x48, 0x89, 0xbd],
            [0x48, 0x89, 0xb5],
            [0x48, 0x89, 0x95],
            [0x48, 0x89, 0x8d],
            [0x4c, 0x89, 0x85],
            [0x4c, 0x89, 0x8d],
        ];
        for (index, instruction) in registers.iter().enumerate() {
            self.code.extend(instruction);
            self.code
                .extend((-(self.variadic_area + index as i32 * 8)).to_le_bytes());
        }
        for index in 0..32_i32 {
            self.code.extend([0x48, 0x8b, 0x85]);
            self.code.extend((16 + index * 8).to_le_bytes());
            self.code.extend([0x48, 0x89, 0x85]);
            self.code
                .extend((-(self.variadic_area + (6 + index) * 8)).to_le_bytes());
        }
        for (index, param) in function.params.iter().enumerate() {
            if let Some(instruction) = registers.get(index) {
                self.code.extend(instruction);
                self.code.extend((-self.offset(param)?).to_le_bytes());
            } else {
                self.code.extend([0x48, 0x8b, 0x85]);
                self.code
                    .extend((16_i32 + ((index - registers.len()) as i32 * 8)).to_le_bytes());
                self.store(param)?;
            }
        }
        let stack_scopes = self
            .locals
            .keys()
            .filter(|name| name.starts_with("__stack_scope_"))
            .cloned()
            .collect::<Vec<_>>();
        for name in stack_scopes {
            self.code.extend([0x48, 0x89, 0xe0]);
            self.store(&name)?;
        }
        self.stmt(&function.body)?;
        self.code.extend([0x31, 0xc0, 0xc9, 0xc3]);
        Ok(())
    }

    fn allocate(&mut self, name: &str) {
        if !self.locals.contains_key(name) {
            self.stack += 8;
            self.locals.insert(name.to_owned(), self.stack as i32);
        }
    }
    fn collect(&mut self, statement: &Stmt) {
        match statement {
            Stmt::StackBlock(name, statements) => {
                self.allocate(name);
                for statement in statements {
                    self.collect(statement);
                }
            }
            Stmt::Declare(name, slots, value) => {
                if *slots > 1 {
                    self.arrays.insert(name.clone(), *slots);
                }
                if !self.locals.contains_key(name) {
                    self.stack += slots * 8;
                    self.locals.insert(name.clone(), self.stack as i32);
                }
                if let Some(value) = value {
                    self.collect_expr(value);
                }
            }
            Stmt::DeclareArray(name, slots, value) => {
                self.arrays.insert(name.clone(), *slots);
                if !self.locals.contains_key(name) {
                    self.stack += slots * 8;
                    self.locals.insert(name.clone(), self.stack as i32);
                }
                if let Some(value) = value {
                    self.collect_expr(value);
                }
            }
            Stmt::DeclarePadded(name, allocation_slots, logical_slots, value) => {
                if *logical_slots > 1 {
                    self.arrays.insert(name.clone(), *logical_slots);
                }
                if !self.locals.contains_key(name) {
                    self.stack += allocation_slots * 8;
                    self.locals.insert(name.clone(), self.stack as i32);
                }
                if let Some(value) = value {
                    self.collect_expr(value);
                }
            }
            Stmt::DeclareVla(name, elements, _) => {
                self.allocate(name);
                self.vla_arrays.insert(name.clone());
                self.collect_expr(elements);
            }
            Stmt::Return(expr) | Stmt::Expr(expr) | Stmt::IndirectGoto(expr) => {
                self.collect_expr(expr);
            }
            Stmt::ReturnWithCleanup(expr, cleanups) => {
                self.collect_expr(expr);
                for cleanup in cleanups {
                    self.collect(cleanup);
                }
            }
            Stmt::ReturnAggregate(source, _) => self.collect_expr(source),
            Stmt::ReturnAggregateWithCleanup(source, _, cleanups) => {
                self.collect_expr(source);
                for cleanup in cleanups {
                    self.collect(cleanup);
                }
            }
            Stmt::Block(statements) => {
                for item in statements {
                    self.collect(item);
                }
            }
            Stmt::If(condition, yes, no) => {
                self.collect_expr(condition);
                self.collect(yes);
                if let Some(no) = no {
                    self.collect(no);
                }
            }
            Stmt::While(condition, body) => {
                self.collect_expr(condition);
                self.collect(body);
            }
            Stmt::DoWhile(body, condition) => {
                self.collect(body);
                self.collect_expr(condition);
            }
            Stmt::Switch(value, cases) => {
                self.collect_expr(value);
                for (_, statements) in cases {
                    for statement in statements {
                        self.collect(statement);
                    }
                }
            }
            Stmt::For(init, condition, post, body) => {
                if let Some(init) = init {
                    self.collect(init);
                }
                if let Some(condition) = condition {
                    self.collect_expr(condition);
                }
                if let Some(post) = post {
                    self.collect_expr(post);
                }
                self.collect(body);
            }
            _ => {}
        }
    }
    fn collect_expr(&mut self, expression: &Expr) {
        match expression {
            Expr::StatementExpression(statements, value, cleanups) => {
                for statement in statements {
                    self.collect(statement);
                }
                self.collect_expr(value);
                for statement in cleanups {
                    self.collect(statement);
                }
            }
            Expr::CompoundLiteral(name, slots, _, values) => {
                if !self.locals.contains_key(name) {
                    self.stack += slots * 8;
                    self.locals.insert(name.clone(), self.stack as i32);
                    self.arrays.insert(name.clone(), *slots);
                }
                for value in values {
                    self.collect_expr(value);
                }
            }
            Expr::ScalarCompoundLiteral(name, _, value) => {
                self.allocate(name);
                self.collect_expr(value);
            }
            Expr::UnaryMinus(value)
            | Expr::FloatNegate(value)
            | Expr::PointerCast(value, _)
            | Expr::IntToFloat(value)
            | Expr::UnsignedIntToFloat(value)
            | Expr::FloatToInt(value)
            | Expr::FloatRound(value)
            | Expr::FloatPack(value)
            | Expr::TypedFloat(value, _)
            | Expr::Unsigned(value)
            | Expr::NarrowSigned(value, _)
            | Expr::NarrowUnsigned(value, _)
            | Expr::Not(value)
            | Expr::BitNot(value)
            | Expr::Deref(value)
            | Expr::ByteDeref(value)
            | Expr::AtomicLoad(value, _, _)
            | Expr::AtomicFlagTestAndSet(value) => self.collect_expr(value),
            Expr::BitField(address, _, _, _, _, _) => self.collect_expr(address),
            Expr::BitFieldIncrement(address, _, _, _, _, _) => self.collect_expr(address),
            Expr::MemoryIncrement(address, _, _) => self.collect_expr(address),
            Expr::Conditional(a, b, c) => {
                self.collect_expr(a);
                self.collect_expr(b);
                self.collect_expr(c);
            }
            Expr::Binary(_, left, right)
            | Expr::FloatBinary(_, left, right)
            | Expr::Comma(left, right)
            | Expr::Store(left, right)
            | Expr::ByteStore(left, right)
            | Expr::AtomicStore(left, right, _, _)
            | Expr::AtomicExchange(left, right, _, _)
            | Expr::AtomicFetch(left, right, _, _, _, _) => {
                self.collect_expr(left);
                self.collect_expr(right);
            }
            Expr::BitFieldStore(address, value, _, _, _) => {
                self.collect_expr(address);
                self.collect_expr(value);
            }
            Expr::AtomicCompareExchange(address, expected, desired, _, _) => {
                self.collect_expr(address);
                self.collect_expr(expected);
                self.collect_expr(desired);
            }
            Expr::Index(_, index)
            | Expr::ByteIndex(_, index)
            | Expr::PointerIndex(_, index)
            | Expr::BytePointerIndex(_, index)
            | Expr::AggregateElement(_, index, _) => self.collect_expr(index),
            Expr::IndexStore(_, index, value)
            | Expr::ByteIndexStore(_, index, value)
            | Expr::PointerIndexStore(_, index, value)
            | Expr::BytePointerIndexStore(_, index, value) => {
                self.collect_expr(index);
                self.collect_expr(value);
            }
            Expr::Assign(_, value) => self.collect_expr(value),
            Expr::Call(_, arguments) => {
                for value in arguments {
                    self.collect_expr(value);
                }
            }
            Expr::IndirectCall(function, arguments) => {
                self.collect_expr(function);
                for value in arguments {
                    self.collect_expr(value);
                }
            }
            Expr::AggregateCallAssign(target, _, arguments, slots) => {
                if !self.locals.contains_key(target) {
                    self.stack += slots * 8;
                    self.locals.insert(target.clone(), self.stack as i32);
                    self.arrays.insert(target.clone(), *slots);
                }
                self.collect_expr(&Expr::Address(target.clone()));
                for value in arguments {
                    self.collect_expr(value);
                }
            }
            Expr::TemporaryAddress(target, value) => {
                if !self.locals.contains_key(target) {
                    self.stack += 8;
                    self.locals.insert(target.clone(), self.stack as i32);
                }
                self.collect_expr(value);
            }
            Expr::ArrayDesignated(_, _, value) => self.collect_expr(value),
            Expr::FieldDesignated(_, value) => self.collect_expr(value),
            Expr::Number(_)
            | Expr::Float(_)
            | Expr::FloatSingle(_)
            | Expr::StringLiteral(_)
            | Expr::Variable(_)
            | Expr::Increment(_, _, _)
            | Expr::FloatIncrement(_, _, _, _)
            | Expr::BoolIncrement(_, _)
            | Expr::Address(_)
            | Expr::LabelAddress(_)
            | Expr::AtomicFence => {}
        }
    }
    fn new_label(&mut self) -> usize {
        let label = self.next_label;
        self.next_label += 1;
        label
    }
    fn named_label(&mut self, name: &str) -> usize {
        if let Some(label) = self.named_labels.get(name) {
            *label
        } else {
            let label = self.new_label();
            self.named_labels.insert(name.to_owned(), label);
            label
        }
    }
    fn mark(&mut self, label: usize) {
        self.labels.insert(label, self.code.len());
    }
    fn jump(&mut self, opcode: &[u8], label: usize) {
        self.code.extend(opcode);
        let at = self.code.len();
        self.code.extend([0; 4]);
        self.fixups.push((at, label));
    }
    fn call_named(&mut self, name: &str) -> Result<(), Error> {
        if let Some(label) = self.function_labels.get(name).copied() {
            self.jump(&[0xe8], label);
        } else if self.allow_undefined {
            self.code.push(0xe8);
            let at = self.code.len();
            self.code.extend([0; 4]);
            self.external_calls.push((at, name.to_owned()));
        } else if self.weak_symbols.contains(name) {
            // Calling an unresolved weak function has the same invalid-null-call
            // behavior as the native ABI, while still allowing guarded calls to
            // be emitted in the untaken arm of a conditional expression.
            self.code.extend([0x0f, 0x0b]);
        } else {
            return Err(Error::Unsupported(format!("undefined function {name}")));
        }
        Ok(())
    }
    fn patch(&mut self) -> Result<(), Error> {
        let missing = self
            .fixups
            .iter()
            .map(|(_, label)| *label)
            .filter(|label| !self.labels.contains_key(label))
            .collect::<BTreeSet<_>>();
        if !missing.is_empty() {
            let unreachable = self.code.len();
            self.code.extend([0x0f, 0x0b]);
            for label in missing {
                self.labels.insert(label, unreachable);
            }
        }
        for (at, label) in &self.fixups {
            let target = self
                .labels
                .get(label)
                .expect("missing labels were materialized");
            let relative = *target as i64 - (*at as i64 + 4);
            self.code[*at..*at + 4].copy_from_slice(&(relative as i32).to_le_bytes());
        }
        Ok(())
    }
    fn stmt(&mut self, statement: &Stmt) -> Result<(), Error> {
        match statement {
            Stmt::Block(items) => {
                let mut reachable = true;
                for item in items {
                    if statement_contains_label(item) {
                        reachable = true;
                    }
                    if reachable {
                        self.stmt(item)?;
                    }
                    if statement_transfers_control(item) {
                        reachable = false;
                    }
                }
            }
            Stmt::StackBlock(name, items) => {
                self.code.extend([0x48, 0x89, 0xe0]);
                self.store(name)?;
                for item in items {
                    self.stmt(item)?;
                }
                self.restore_stack(name)?;
            }
            Stmt::Return(expr) => {
                self.expr(expr)?;
                self.code.extend([0xc9, 0xc3]);
            }
            Stmt::ReturnAggregate(source, slots) => {
                self.emit_aggregate_return(source, *slots)?;
                self.code.extend([0xc9, 0xc3]);
            }
            Stmt::ReturnAggregateWithCleanup(source, slots, cleanups) => {
                self.emit_aggregate_return(source, *slots)?;
                self.code.push(0x50);
                for cleanup in cleanups {
                    self.stmt(cleanup)?;
                }
                self.code.push(0x58);
                self.code.extend([0xc9, 0xc3]);
            }
            Stmt::ReturnWithCleanup(expr, cleanups) => {
                self.expr(expr)?;
                self.code.push(0x50);
                for cleanup in cleanups {
                    self.stmt(cleanup)?;
                }
                self.code.push(0x58);
                self.code.extend([0xc9, 0xc3]);
            }
            Stmt::Declare(name, _, value) => {
                if let Some(value) = value {
                    self.expr(value)?;
                    if !matches!(value, Expr::AggregateCallAssign(..)) {
                        self.store(name)?;
                    }
                }
            }
            Stmt::DeclareArray(name, _, value) => {
                if let Some(value) = value {
                    self.expr(value)?;
                    if !matches!(value, Expr::AggregateCallAssign(..)) {
                        self.store(name)?;
                    }
                }
            }
            Stmt::DeclarePadded(name, _, _, value) => {
                if let Some(value) = value {
                    self.expr(value)?;
                    if !matches!(value, Expr::AggregateCallAssign(..)) {
                        self.store(name)?;
                    }
                }
            }
            Stmt::DeclareVla(name, elements, unit) => {
                self.expr(elements)?;
                if *unit != 1 {
                    self.code.extend([0x48, 0x69, 0xc0]);
                    self.code.extend((*unit as u32).to_le_bytes());
                }
                self.code.extend([
                    0x48, 0x83, 0xc0, 0x0f, 0x48, 0x83, 0xe0, 0xf0, 0x48, 0x29, 0xc4,
                ]);
                self.code.extend([0x48, 0x89, 0xe0]);
                self.store(name)?;
            }
            Stmt::RestoreStack(name) => self.restore_stack(name)?,
            Stmt::Expr(expr) => self.expr(expr)?,
            Stmt::Empty => {}
            Stmt::Cleanup(name, function) => {
                self.expr(&Expr::Address(name.clone()))?;
                self.code.extend([0x48, 0x89, 0xc7]);
                self.call_named(function)?;
            }
            Stmt::If(condition, yes, no) => {
                if let Some(value) = static_truth(condition) {
                    self.expr(condition)?;
                    if value {
                        self.stmt(yes)?;
                        if let Some(no) = no
                            && statement_contains_label(no)
                        {
                            let done = self.new_label();
                            self.jump(&[0xe9], done);
                            self.stmt(no)?;
                            self.mark(done);
                        }
                    } else if let Some(no) = no {
                        if statement_contains_label(yes) {
                            let selected = self.new_label();
                            let done = self.new_label();
                            self.jump(&[0xe9], selected);
                            self.stmt(yes)?;
                            self.jump(&[0xe9], done);
                            self.mark(selected);
                            self.stmt(no)?;
                            self.mark(done);
                        } else {
                            self.stmt(no)?;
                        }
                    } else if statement_contains_label(yes) {
                        let done = self.new_label();
                        self.jump(&[0xe9], done);
                        self.stmt(yes)?;
                        self.mark(done);
                    }
                    return Ok(());
                }
                let otherwise = self.new_label();
                let done = self.new_label();
                self.expr(condition)?;
                self.code.extend([0x48, 0x85, 0xc0]);
                self.jump(&[0x0f, 0x84], otherwise);
                self.stmt(yes)?;
                self.jump(&[0xe9], done);
                self.mark(otherwise);
                if let Some(no) = no {
                    self.stmt(no)?;
                }
                self.mark(done);
            }
            Stmt::While(condition, body) => {
                let repeat = self.new_label();
                let done = self.new_label();
                self.mark(repeat);
                self.expr(condition)?;
                self.code.extend([0x48, 0x85, 0xc0]);
                self.jump(&[0x0f, 0x84], done);
                self.break_targets.push(done);
                self.continue_targets.push(repeat);
                self.stmt(body)?;
                self.break_targets.pop();
                self.continue_targets.pop();
                self.jump(&[0xe9], repeat);
                self.mark(done);
            }
            Stmt::DoWhile(body, condition) => {
                let repeat = self.new_label();
                let test = self.new_label();
                let done = self.new_label();
                self.mark(repeat);
                self.break_targets.push(done);
                self.continue_targets.push(test);
                self.stmt(body)?;
                self.break_targets.pop();
                self.continue_targets.pop();
                self.mark(test);
                self.expr(condition)?;
                self.code.extend([0x48, 0x85, 0xc0]);
                self.jump(&[0x0f, 0x85], repeat);
                self.mark(done);
            }
            Stmt::For(init, condition, post, body) => {
                if let Some(init) = init {
                    self.stmt(init)?;
                }
                let test = self.new_label();
                let next = self.new_label();
                let done = self.new_label();
                self.mark(test);
                if let Some(condition) = condition {
                    self.expr(condition)?;
                    self.code.extend([0x48, 0x85, 0xc0]);
                    self.jump(&[0x0f, 0x84], done);
                }
                self.break_targets.push(done);
                self.continue_targets.push(next);
                self.stmt(body)?;
                self.break_targets.pop();
                self.continue_targets.pop();
                self.mark(next);
                if let Some(post) = post {
                    self.expr(post)?;
                }
                self.jump(&[0xe9], test);
                self.mark(done);
            }
            Stmt::Break => {
                let Some(done) = self.break_targets.last().copied() else {
                    return Err(Error::Unsupported("break outside a loop or switch".into()));
                };
                self.jump(&[0xe9], done);
            }
            Stmt::Continue => {
                let Some(next) = self.continue_targets.last().copied() else {
                    return Err(Error::Unsupported("continue outside a loop".into()));
                };
                self.jump(&[0xe9], next);
            }
            Stmt::Switch(value, cases) => {
                let done = self.new_label();
                let labels: Vec<_> = cases.iter().map(|_| self.new_label()).collect();
                let default = cases
                    .iter()
                    .position(|(value, _)| value.is_none())
                    .map_or(done, |index| labels[index]);
                self.expr(value)?;
                for ((case, _), label) in cases.iter().zip(&labels) {
                    if let Some((first, last)) = case {
                        self.code.extend([0x48, 0xba]);
                        self.code.extend(first.to_le_bytes());
                        self.code.extend([0x48, 0x39, 0xd0]);
                        if first == last {
                            self.jump(&[0x0f, 0x84], *label);
                        } else {
                            let next = self.new_label();
                            self.jump(&[0x0f, 0x82], next);
                            self.code.extend([0x48, 0xba]);
                            self.code.extend(last.to_le_bytes());
                            self.code.extend([0x48, 0x39, 0xd0]);
                            self.jump(&[0x0f, 0x86], *label);
                            self.mark(next);
                        }
                    }
                }
                self.jump(&[0xe9], default);
                self.break_targets.push(done);
                for ((_, statements), label) in cases.iter().zip(labels) {
                    self.mark(label);
                    let mut reachable = true;
                    for statement in statements {
                        if statement_contains_label(statement) {
                            reachable = true;
                        }
                        if reachable {
                            self.stmt(statement)?;
                        }
                        if statement_transfers_control(statement) {
                            reachable = false;
                        }
                    }
                }
                self.break_targets.pop();
                self.mark(done);
            }
            Stmt::Label(name) => {
                let label = self.named_label(name);
                self.mark(label);
            }
            Stmt::Goto(name) => {
                let label = self.named_label(name);
                self.jump(&[0xe9], label);
            }
            Stmt::IndirectGoto(target) => {
                self.expr(target)?;
                self.code.extend([0xff, 0xe0]);
            }
        }
        Ok(())
    }
    fn offset(&self, name: &str) -> Result<i32, Error> {
        self.locals
            .get(name)
            .copied()
            .ok_or_else(|| Error::Unsupported(format!("unknown variable {name}")))
    }
    fn store(&mut self, name: &str) -> Result<(), Error> {
        if let Some(offset) = self.locals.get(name).copied() {
            self.code.extend([0x48, 0x89, 0x85]);
            self.code.extend((-offset).to_le_bytes());
            Ok(())
        } else if let Some(offset) = self.tls_offsets.get(name).copied() {
            self.code.extend([0x49, 0x89, 0x87]);
            self.code.extend(offset.to_le_bytes());
            Ok(())
        } else if let Some(label) = self.global_labels.get(name).copied() {
            self.code.extend([0x48, 0x8d, 0x0d]);
            let at = self.code.len();
            self.code.extend([0; 4]);
            self.fixups.push((at, label));
            self.code.extend([0x48, 0x89, 0x01]);
            Ok(())
        } else {
            Err(Error::Unsupported(format!("unknown variable {name}")))
        }
    }
    fn expr_lvalue_address(&mut self, expression: &Expr) -> Result<(), Error> {
        match expression {
            Expr::Variable(name) => self.expr(&Expr::Address(name.clone())),
            Expr::PointerCast(inner, _)
            | Expr::Unsigned(inner)
            | Expr::NarrowSigned(inner, _)
            | Expr::NarrowUnsigned(inner, _) => self.expr_lvalue_address(inner),
            _ => self.expr(expression),
        }
    }
    fn restore_stack(&mut self, name: &str) -> Result<(), Error> {
        let offset = self.offset(name)?;
        self.code.extend([0x48, 0x8b, 0x85]);
        self.code.extend((-offset).to_le_bytes());
        self.code.extend([0x48, 0x89, 0xc4]);
        Ok(())
    }
    fn emit_aggregate_return(&mut self, source: &Expr, slots: usize) -> Result<(), Error> {
        self.expr(source)?;
        self.code.extend([0x49, 0x89, 0xc2]);
        self.expr(&Expr::Variable("__return_address".into()))?;
        self.code.extend([0x48, 0x89, 0xc1]);
        for index in 0..slots {
            self.code.extend([0x49, 0x8b, 0x82]);
            self.code.extend(((index * 8) as u32).to_le_bytes());
            self.code.extend([0x48, 0x89, 0x81]);
            self.code.extend(((index * 8) as u32).to_le_bytes());
        }
        self.code.extend([0x48, 0x89, 0xc8]);
        Ok(())
    }
    fn adjust_rax(&mut self, amount: i64) {
        if let Ok(byte) = i8::try_from(amount) {
            if byte >= 0 {
                self.code.extend([0x48, 0x83, 0xc0, byte as u8]);
            } else {
                self.code.extend([0x48, 0x83, 0xe8, byte.unsigned_abs()]);
            }
        } else if amount >= 0 {
            self.code.extend([0x48, 0x05]);
            self.code.extend((amount as i32).to_le_bytes());
        } else {
            self.code.extend([0x48, 0x2d]);
            self.code.extend(((-amount) as i32).to_le_bytes());
        }
    }
    fn expr(&mut self, expr: &Expr) -> Result<(), Error> {
        match expr {
            Expr::ArrayDesignated(_, _, value) => self.expr(value)?,
            Expr::FieldDesignated(_, value) => self.expr(value)?,
            Expr::StatementExpression(statements, value, cleanups) => {
                for statement in statements {
                    self.stmt(statement)?;
                }
                self.expr(value)?;
                self.code.push(0x50);
                for cleanup in cleanups {
                    self.stmt(cleanup)?;
                }
                self.code.push(0x58);
            }
            Expr::Number(value) => {
                self.code.extend([0x48, 0xb8]);
                self.code.extend(value.to_le_bytes());
            }
            Expr::Float(value) => {
                self.code.extend([0x48, 0xb8]);
                self.code.extend(value.to_bits().to_le_bytes());
            }
            Expr::FloatSingle(value) => {
                self.code.extend([0x48, 0xb8]);
                self.code.extend((*value as f64).to_bits().to_le_bytes());
            }
            Expr::IntToFloat(value) => {
                self.expr(value)?;
                self.code.extend([0xf2, 0x48, 0x0f, 0x2a, 0xc0]);
                self.code.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]);
            }
            Expr::UnsignedIntToFloat(value) => {
                self.expr(value)?;
                let large = self.new_label();
                let done = self.new_label();
                self.code.extend([0x48, 0x85, 0xc0]);
                self.jump(&[0x0f, 0x88], large);
                self.code.extend([0xf2, 0x48, 0x0f, 0x2a, 0xc0]);
                self.jump(&[0xe9], done);
                self.mark(large);
                self.code.extend([0x48, 0x89, 0xc1]);
                self.code.extend([0x48, 0x83, 0xe0, 0x01]);
                self.code.extend([0x48, 0xd1, 0xe9]);
                self.code.extend([0x48, 0x09, 0xc1]);
                self.code.extend([0xf2, 0x48, 0x0f, 0x2a, 0xc1]);
                self.code.extend([0xf2, 0x0f, 0x58, 0xc0]);
                self.mark(done);
                self.code.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]);
            }
            Expr::FloatToInt(value) => {
                self.expr(value)?;
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]);
                self.code.extend([0xf2, 0x48, 0x0f, 0x2c, 0xc0]);
            }
            Expr::FloatRound(value) => {
                self.expr(value)?;
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]);
                self.code.extend([0xf2, 0x0f, 0x5a, 0xc0]);
                self.code.extend([0xf3, 0x0f, 0x5a, 0xc0]);
                self.code.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]);
            }
            Expr::FloatPack(value) => {
                self.expr(value)?;
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]);
                self.code.extend([0xf2, 0x0f, 0x5a, 0xc0]);
                self.code.extend([0x66, 0x0f, 0x7e, 0xc0]);
            }
            Expr::TypedFloat(value, single) => {
                self.expr(value)?;
                if *single {
                    self.code.extend([0x66, 0x0f, 0x6e, 0xc0]);
                    self.code.extend([0xf3, 0x0f, 0x5a, 0xc0]);
                    self.code.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]);
                }
            }
            Expr::PointerCast(value, _) => self.expr(value)?,
            Expr::Unsigned(value) => self.expr(value)?,
            Expr::NarrowSigned(value, bits) | Expr::NarrowUnsigned(value, bits) => {
                self.expr(value)?;
                let shift = 64_u8 - *bits;
                self.code.extend([0x48, 0xc1, 0xe0, shift]);
                self.code.extend([
                    0x48,
                    0xc1,
                    if matches!(expr, Expr::NarrowSigned(_, _)) {
                        0xf8
                    } else {
                        0xe8
                    },
                    shift,
                ]);
            }
            Expr::StringLiteral(value) => {
                let label = if let Some(label) = self.strings.get(value) {
                    *label
                } else {
                    let label = self.new_label();
                    self.strings.insert(value.clone(), label);
                    label
                };
                self.code.extend([0x48, 0x8d, 0x05]);
                let at = self.code.len();
                self.code.extend([0; 4]);
                self.fixups.push((at, label));
            }
            Expr::LabelAddress(name) => {
                let label = self.named_label(name);
                self.code.extend([0x48, 0x8d, 0x05]);
                let at = self.code.len();
                self.code.extend([0; 4]);
                self.fixups.push((at, label));
            }
            Expr::Variable(name) => {
                if let Some(offset) = self.locals.get(name).copied() {
                    if self.arrays.contains_key(name) {
                        self.code.extend([0x48, 0x8d, 0x85]);
                        self.code.extend((-offset).to_le_bytes());
                    } else {
                        self.code.extend([0x48, 0x8b, 0x85]);
                        self.code.extend((-offset).to_le_bytes());
                    }
                } else if let Some(offset) = self.tls_offsets.get(name).copied() {
                    self.code.extend(if self.global_arrays.contains(name) {
                        [0x49, 0x8d, 0x87]
                    } else {
                        [0x49, 0x8b, 0x87]
                    });
                    self.code.extend(offset.to_le_bytes());
                } else if let Some(label) = self.global_labels.get(name).copied() {
                    self.code.extend([0x48, 0x8d, 0x05]);
                    let at = self.code.len();
                    self.code.extend([0; 4]);
                    self.fixups.push((at, label));
                    if !self.global_arrays.contains(name) {
                        self.code.extend([0x48, 0x8b, 0x00]);
                    }
                } else if let Some(label) = self.function_labels.get(name).copied() {
                    self.code.extend([0x48, 0x8d, 0x05]);
                    let at = self.code.len();
                    self.code.extend([0; 4]);
                    self.fixups.push((at, label));
                } else if self.function_declarations.contains(name) && self.allow_undefined {
                    self.code.extend([0x48, 0xb8]);
                    let at = self.code.len();
                    self.code.extend(0_u64.to_le_bytes());
                    self.external_addresses.push((
                        at,
                        name.clone(),
                        self.weak_symbols.contains(name),
                        0,
                    ));
                } else if self.weak_symbols.contains(name) || name.starts_with("weak_") {
                    self.code.extend([0x31, 0xc0]);
                } else {
                    return Err(Error::Unsupported(format!("unknown variable {name}")));
                }
            }
            Expr::Assign(name, value) => {
                if let (Some(slots), Expr::Variable(source)) =
                    (self.arrays.get(name).copied(), value.as_ref())
                {
                    if self.arrays.contains_key(source) {
                        for index in 0..slots {
                            self.index_address(name, &Expr::Number(index as i64))?;
                            self.code.push(0x50);
                            self.expr(&Expr::Index(
                                source.clone(),
                                Box::new(Expr::Number(index as i64)),
                            ))?;
                            self.code.extend([0x59, 0x48, 0x89, 0x01]);
                        }
                        return Ok(());
                    }
                }
                self.expr(value)?;
                self.store(name)?;
            }
            Expr::AggregateCallAssign(target, function, arguments, _) => {
                let mut call_arguments = Vec::with_capacity(arguments.len() + 1);
                call_arguments.push(Expr::Address(target.clone()));
                call_arguments.extend(arguments.iter().cloned());
                let stack_bytes = self.emit_extended_call_arguments(&call_arguments, 0)?;
                self.call_named(function)?;
                self.release_call_stack(stack_bytes);
            }
            Expr::UnaryMinus(value) => {
                self.expr(value)?;
                self.code.extend([0x48, 0xf7, 0xd8]);
            }
            Expr::FloatNegate(value) => {
                self.expr(value)?;
                self.code.extend([0x48, 0xb9]);
                self.code.extend(0x8000_0000_0000_0000_u64.to_le_bytes());
                self.code.extend([0x48, 0x31, 0xc8]);
            }
            Expr::Not(value) => {
                self.expr(value)?;
                self.code
                    .extend([0x48, 0x85, 0xc0, 0x0f, 0x94, 0xc0, 0x48, 0x0f, 0xb6, 0xc0]);
            }
            Expr::BitNot(value) => {
                self.expr(value)?;
                self.code.extend([0x48, 0xf7, 0xd0]);
            }
            Expr::Increment(name, amount, postfix) => {
                self.expr(&Expr::Variable(name.clone()))?;
                if *postfix {
                    self.code.push(0x50);
                }
                self.adjust_rax(*amount);
                self.store(name)?;
                if *postfix {
                    self.code.push(0x58);
                }
            }
            Expr::FloatIncrement(name, amount, postfix, single) => {
                self.expr(&Expr::Variable(name.clone()))?;
                if *postfix {
                    self.code.push(0x50);
                }
                self.code.push(0x50);
                self.expr(&Expr::Float(*amount))?;
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc8, 0x58]);
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]);
                self.code.extend([0xf2, 0x0f, 0x58, 0xc1]);
                if *single {
                    self.code.extend([0xf2, 0x0f, 0x5a, 0xc0]);
                    self.code.extend([0xf3, 0x0f, 0x5a, 0xc0]);
                }
                self.code.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]);
                self.store(name)?;
                if *postfix {
                    self.code.push(0x58);
                }
            }
            Expr::BoolIncrement(name, postfix) => {
                self.expr(&Expr::Variable(name.clone()))?;
                if *postfix {
                    self.code.push(0x50);
                }
                self.code.extend([0x48, 0x85, 0xc0, 0x0f, 0x95, 0xc0]);
                self.code.extend([0x0f, 0xb6, 0xc0]);
                self.code.extend([0x83, 0xf8, 0x01, 0x83, 0xd0, 0x00]);
                self.store(name)?;
                if *postfix {
                    self.code.push(0x58);
                }
            }
            Expr::MemoryIncrement(address, amount, postfix) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.code.extend([0x48, 0x8b, 0x00]);
                if *postfix {
                    self.code.push(0x50);
                }
                self.adjust_rax(*amount);
                if *postfix {
                    self.code
                        .extend([0x5a, 0x59, 0x48, 0x89, 0x01, 0x48, 0x89, 0xd0]);
                } else {
                    self.code.extend([0x59, 0x48, 0x89, 0x01]);
                }
            }
            Expr::BitFieldIncrement(address, shift, width, signed, amount, postfix) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.code.extend([0x48, 0x8b, 0x00]);
                if *shift != 0 {
                    self.code.extend([0x48, 0xc1, 0xe8, *shift]);
                }
                let mask = if *width == 64 {
                    u64::MAX
                } else {
                    (1_u64 << *width) - 1
                };
                self.code.extend([0x48, 0xba]);
                self.code.extend(mask.to_le_bytes());
                self.code.extend([0x48, 0x21, 0xd0]);
                if *signed && *width < 64 {
                    let sign_shift = 64 - *width;
                    self.code.extend([0x48, 0xc1, 0xe0, sign_shift]);
                    self.code.extend([0x48, 0xc1, 0xf8, sign_shift]);
                }
                if *postfix {
                    self.code.extend([0x49, 0x89, 0xc1]);
                }
                self.adjust_rax(*amount);
                self.code.extend([0x48, 0x21, 0xd0, 0x49, 0x89, 0xc0]);
                if *signed && *width < 64 {
                    let sign_shift = 64 - *width;
                    self.code.extend([0x49, 0xc1, 0xe0, sign_shift]);
                    self.code.extend([0x49, 0xc1, 0xf8, sign_shift]);
                }
                if *shift != 0 {
                    self.code.extend([0x48, 0xc1, 0xe0, *shift]);
                }
                self.code.push(0x59);
                if *shift == 0 && matches!(*width, 8 | 16 | 32) {
                    self.code.extend(match *width {
                        8 => &[0x88, 0x01][..],
                        16 => &[0x66, 0x89, 0x01][..],
                        32 => &[0x89, 0x01][..],
                        _ => unreachable!(),
                    });
                    self.code.extend(if *postfix {
                        [0x4c, 0x89, 0xc8]
                    } else {
                        [0x4c, 0x89, 0xc0]
                    });
                    return Ok(());
                }
                self.code.extend([0x48, 0x8b, 0x11, 0x49, 0xba]);
                self.code.extend((!(mask << *shift)).to_le_bytes());
                self.code
                    .extend([0x4c, 0x21, 0xd2, 0x48, 0x09, 0xd0, 0x48, 0x89, 0x01]);
                self.code.extend(if *postfix {
                    [0x4c, 0x89, 0xc8]
                } else {
                    [0x4c, 0x89, 0xc0]
                });
            }
            Expr::Conditional(condition, yes, no) => {
                if let Some(value) = static_truth(condition) {
                    self.expr(condition)?;
                    return self.expr(if value { yes } else { no });
                }
                let otherwise = self.new_label();
                let done = self.new_label();
                self.expr(condition)?;
                self.code.extend([0x48, 0x85, 0xc0]);
                self.jump(&[0x0f, 0x84], otherwise);
                self.expr(yes)?;
                self.jump(&[0xe9], done);
                self.mark(otherwise);
                self.expr(no)?;
                self.mark(done);
            }
            Expr::Comma(left, right) => {
                self.expr(left)?;
                self.expr(right)?;
            }
            Expr::CompoundLiteral(name, _, _, values) => {
                let offset = self.offset(name)?;
                for (index, value) in values.iter().enumerate() {
                    self.code.extend([0x48, 0x8d, 0x8d]);
                    self.code
                        .extend((-offset + (index as i32 * 8)).to_le_bytes());
                    self.code.push(0x51);
                    self.expr(value)?;
                    self.code.extend([0x59, 0x48, 0x89, 0x01]);
                }
                self.code.extend([0x48, 0x8d, 0x85]);
                self.code.extend((-offset).to_le_bytes());
            }
            Expr::ScalarCompoundLiteral(name, _, value) => {
                self.expr(value)?;
                self.store(name)?;
            }
            Expr::Address(name) => {
                if let Some(offset) = self.locals.get(name).copied() {
                    self.code.extend(if self.vla_arrays.contains(name) {
                        [0x48, 0x8b, 0x85]
                    } else {
                        [0x48, 0x8d, 0x85]
                    });
                    self.code.extend((-offset).to_le_bytes());
                } else if let Some(offset) = self.tls_offsets.get(name).copied() {
                    self.code.extend([0x49, 0x8d, 0x87]);
                    self.code.extend(offset.to_le_bytes());
                } else if let Some(label) = self.global_labels.get(name).copied() {
                    self.code.extend([0x48, 0x8d, 0x05]);
                    let at = self.code.len();
                    self.code.extend([0; 4]);
                    self.fixups.push((at, label));
                } else if let Some(label) = self.function_labels.get(name).copied() {
                    self.code.extend([0x48, 0x8d, 0x05]);
                    let at = self.code.len();
                    self.code.extend([0; 4]);
                    self.fixups.push((at, label));
                } else if self.function_declarations.contains(name) && self.allow_undefined {
                    self.code.extend([0x48, 0xb8]);
                    let at = self.code.len();
                    self.code.extend(0_u64.to_le_bytes());
                    self.external_addresses.push((
                        at,
                        name.clone(),
                        self.weak_symbols.contains(name),
                        0,
                    ));
                } else if self.weak_symbols.contains(name) {
                    self.code.extend([0x31, 0xc0]);
                } else {
                    return Err(Error::Unsupported(format!("unknown variable {name}")));
                }
            }
            Expr::TemporaryAddress(target, value) => {
                self.expr(value)?;
                self.store(target)?;
                self.expr(&Expr::Address(target.clone()))?;
            }
            Expr::Deref(pointer) => {
                self.expr(pointer)?;
                self.code.extend([0x48, 0x8b, 0x00]);
            }
            Expr::ByteDeref(pointer) => {
                self.expr(pointer)?;
                self.code.extend([0x48, 0x0f, 0xb6, 0x00]);
            }
            Expr::BitField(address, shift, width, signed, _, _) => {
                self.expr(address)?;
                if usize::from(*shift) + usize::from(*width) > 64 {
                    self.code.extend([0x48, 0x8b, 0x08, 0x48, 0x8b, 0x40, 0x08]);
                    self.code.extend([0x48, 0xc1, 0xe0, 64 - *shift]);
                    self.code
                        .extend([0x48, 0xc1, 0xe9, *shift, 0x48, 0x09, 0xc8]);
                } else {
                    self.code.extend([0x48, 0x8b, 0x00]);
                }
                if *shift != 0 && usize::from(*shift) + usize::from(*width) <= 64 {
                    self.code.extend([0x48, 0xc1, 0xe8, *shift]);
                }
                let mask = if *width == 64 {
                    u64::MAX
                } else {
                    (1_u64 << *width) - 1
                };
                self.code.extend([0x48, 0xba]);
                self.code.extend(mask.to_le_bytes());
                self.code.extend([0x48, 0x21, 0xd0]);
                if *signed && *width < 64 {
                    let shift = 64 - *width;
                    self.code.extend([0x48, 0xc1, 0xe0, shift]);
                    self.code.extend([0x48, 0xc1, 0xf8, shift]);
                }
            }
            Expr::AtomicLoad(address, size, signed) => {
                self.expr(address)?;
                match size {
                    1 => self.code.extend([0x0f, 0xb6, 0x00]),
                    2 => self.code.extend([0x0f, 0xb7, 0x00]),
                    4 => self.code.extend([0x8b, 0x00]),
                    8 => self.code.extend([0x48, 0x8b, 0x00]),
                    _ => return Err(Error::Unsupported(format!("atomic load size {size}"))),
                }
                if *size < 8 {
                    self.code.extend(match (size, signed) {
                        (1, true) => vec![0x48, 0x0f, 0xbe, 0xc0],
                        (2, true) => vec![0x48, 0x0f, 0xbf, 0xc0],
                        (4, true) => vec![0x48, 0x63, 0xc0],
                        (1, false) => vec![0x0f, 0xb6, 0xc0],
                        (2, false) => vec![0x0f, 0xb7, 0xc0],
                        (4, false) => vec![0x89, 0xc0],
                        _ => unreachable!(),
                    });
                }
            }
            Expr::AtomicFence => self.code.extend([0x0f, 0xae, 0xf0]),
            Expr::AtomicFlagTestAndSet(address) => {
                self.expr(address)?;
                self.code.extend([0xb2, 1, 0x86, 0x10, 0x0f, 0xb6, 0xc2]);
                self.code.extend([0x85, 0xc0]);
                let acquired = self.new_label();
                self.jump(&[0x0f, 0x84], acquired);
                self.code.push(0x50);
                self.code.extend([0xb8, 24, 0, 0, 0, 0x0f, 0x05]);
                self.code.push(0x58);
                self.mark(acquired);
            }
            Expr::AtomicStore(address, value, size, _signed) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x48, 0x89, 0xc2]);
                self.code.push(0x59);
                match size {
                    1 => self.code.extend([0x86, 0x01]),
                    2 => self.code.extend([0x66, 0x87, 0x01]),
                    4 => self.code.extend([0x87, 0x01]),
                    8 => self.code.extend([0x48, 0x87, 0x01]),
                    _ => return Err(Error::Unsupported(format!("atomic store size {size}"))),
                }
            }
            Expr::AtomicExchange(address, value, size, signed) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x48, 0x89, 0xc2]);
                self.code.push(0x59);
                match size {
                    1 => self.code.extend([0x86, 0x01]),
                    2 => self.code.extend([0x66, 0x87, 0x01]),
                    4 => self.code.extend([0x87, 0x01]),
                    8 => self.code.extend([0x48, 0x87, 0x01]),
                    _ => return Err(Error::Unsupported(format!("atomic exchange size {size}"))),
                }
                if *size < 8 {
                    self.code.extend(match (size, signed) {
                        (1, true) => vec![0x48, 0x0f, 0xbe, 0xc0],
                        (2, true) => vec![0x48, 0x0f, 0xbf, 0xc0],
                        (4, true) => vec![0x48, 0x63, 0xc0],
                        (1, false) => vec![0x0f, 0xb6, 0xc0],
                        (2, false) => vec![0x0f, 0xb7, 0xc0],
                        (4, false) => vec![0x89, 0xc0],
                        _ => unreachable!(),
                    });
                }
            }
            Expr::AtomicFetch(address, value, size, signed, operation, return_new) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x48, 0x89, 0xc2]);
                self.code.push(0x59);
                if matches!(operation, AtomicRmwOp::Add | AtomicRmwOp::Sub) {
                    if matches!(operation, AtomicRmwOp::Sub) {
                        self.code.extend([0x48, 0xf7, 0xd8]);
                    }
                    match size {
                        1 => self.code.extend([0xf0, 0x0f, 0xc0, 0x01]),
                        2 => self.code.extend([0x66, 0xf0, 0x0f, 0xc1, 0x01]),
                        4 => self.code.extend([0xf0, 0x0f, 0xc1, 0x01]),
                        8 => self.code.extend([0xf0, 0x48, 0x0f, 0xc1, 0x01]),
                        _ => {
                            return Err(Error::Unsupported(format!("atomic fetch size {size}")));
                        }
                    }
                    match (size, signed) {
                        (1, true) => self.code.extend([0x48, 0x0f, 0xbe, 0xc0]),
                        (2, true) => self.code.extend([0x48, 0x0f, 0xbf, 0xc0]),
                        (4, true) => self.code.extend([0x48, 0x63, 0xc0]),
                        (1, false) => self.code.extend([0x0f, 0xb6, 0xc0]),
                        (2, false) => self.code.extend([0x0f, 0xb7, 0xc0]),
                        (4, false) => self.code.extend([0x89, 0xc0]),
                        (8, _) => {}
                        _ => unreachable!(),
                    }
                    if *return_new {
                        self.code.extend(match operation {
                            AtomicRmwOp::Add => [0x48, 0x01, 0xd0],
                            AtomicRmwOp::Sub => [0x48, 0x29, 0xd0],
                            _ => unreachable!(),
                        });
                    }
                } else {
                    self.code.extend([0x48, 0x89, 0xcf]);
                    match size {
                        1 => self.code.extend([0x0f, 0xb6, 0x07]),
                        2 => self.code.extend([0x0f, 0xb7, 0x07]),
                        4 => self.code.extend([0x8b, 0x07]),
                        8 => self.code.extend([0x48, 0x8b, 0x07]),
                        _ => {
                            return Err(Error::Unsupported(format!("atomic fetch size {size}")));
                        }
                    }
                    let retry = self.new_label();
                    self.mark(retry);
                    self.code.extend([0x49, 0x89, 0xc1]);
                    self.code.extend(match operation {
                        AtomicRmwOp::Or => [0x49, 0x09, 0xd1],
                        AtomicRmwOp::Xor => [0x49, 0x31, 0xd1],
                        AtomicRmwOp::And | AtomicRmwOp::Nand => [0x49, 0x21, 0xd1],
                        _ => unreachable!(),
                    });
                    if matches!(operation, AtomicRmwOp::Nand) {
                        self.code.extend([0x49, 0xf7, 0xd1]);
                    }
                    match size {
                        1 => self.code.extend([0xf0, 0x44, 0x0f, 0xb0, 0x0f]),
                        2 => self.code.extend([0x66, 0xf0, 0x44, 0x0f, 0xb1, 0x0f]),
                        4 => self.code.extend([0xf0, 0x44, 0x0f, 0xb1, 0x0f]),
                        8 => self.code.extend([0xf0, 0x4c, 0x0f, 0xb1, 0x0f]),
                        _ => unreachable!(),
                    }
                    self.jump(&[0x0f, 0x85], retry);
                    if matches!(operation, AtomicRmwOp::Nand) && *size < 8 {
                        match size {
                            1 => self.code.extend([0x4d, 0x0f, 0xbe, 0xc9]),
                            2 => self.code.extend([0x4d, 0x0f, 0xbf, 0xc9]),
                            4 => self.code.extend([0x4d, 0x63, 0xc9]),
                            _ => unreachable!(),
                        }
                        let slot_scalar = matches!(
                            address.as_ref(),
                            Expr::Address(name)
                                if !self.arrays.contains_key(name)
                                    && !self.global_arrays.contains(name)
                        );
                        if slot_scalar {
                            self.code.extend([0x4c, 0x89, 0x0f]);
                        }
                    }
                    if *return_new {
                        self.code.extend([0x4c, 0x89, 0xc8]);
                    }
                }
            }
            Expr::AtomicCompareExchange(address, expected, desired, size, _signed) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.expr(expected)?;
                self.code.push(0x50);
                self.expr(desired)?;
                self.code.extend([0x48, 0x89, 0xc2, 0x59]);
                match size {
                    1 => self.code.extend([0x8a, 0x01]),
                    2 => self.code.extend([0x66, 0x8b, 0x01]),
                    4 => self.code.extend([0x8b, 0x01]),
                    8 => self.code.extend([0x48, 0x8b, 0x01]),
                    _ => {
                        return Err(Error::Unsupported(format!(
                            "atomic compare-exchange size {size}"
                        )));
                    }
                }
                self.code.push(0x5f);
                match size {
                    1 => self.code.extend([0xf0, 0x0f, 0xb0, 0x17, 0x88, 0x01]),
                    2 => self
                        .code
                        .extend([0x66, 0xf0, 0x0f, 0xb1, 0x17, 0x66, 0x89, 0x01]),
                    4 => self.code.extend([0xf0, 0x0f, 0xb1, 0x17, 0x89, 0x01]),
                    8 => self
                        .code
                        .extend([0xf0, 0x48, 0x0f, 0xb1, 0x17, 0x48, 0x89, 0x01]),
                    _ => unreachable!(),
                }
                self.code.extend([0x0f, 0x94, 0xc2, 0x0f, 0xb6, 0xc2]);
            }
            Expr::Store(pointer, value) => {
                self.expr(pointer)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x59, 0x48, 0x89, 0x01]);
            }
            Expr::ByteStore(pointer, value) => {
                self.expr(pointer)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x59, 0x88, 0x01]);
            }
            Expr::BitFieldStore(address, value, shift, width, signed) => {
                self.expr(address)?;
                self.code.push(0x50);
                self.expr(value)?;
                let mask = if *width == 64 {
                    u64::MAX
                } else {
                    (1_u64 << *width) - 1
                };
                self.code.extend([0x48, 0xba]);
                self.code.extend(mask.to_le_bytes());
                self.code.extend([0x48, 0x21, 0xd0, 0x49, 0x89, 0xc1]);
                if *signed && *width < 64 {
                    let sign_shift = 64 - *width;
                    self.code.extend([0x49, 0xc1, 0xe1, sign_shift]);
                    self.code.extend([0x49, 0xc1, 0xf9, sign_shift]);
                }
                if *shift == 0 && matches!(*width, 8 | 16 | 32) {
                    self.code.push(0x59);
                    self.code.extend(match *width {
                        8 => &[0x88, 0x01][..],
                        16 => &[0x66, 0x89, 0x01][..],
                        32 => &[0x89, 0x01][..],
                        _ => unreachable!(),
                    });
                    self.code.extend([0x4c, 0x89, 0xc8]);
                    return Ok(());
                }
                if usize::from(*shift) + usize::from(*width) > 64 {
                    self.code.extend([0x49, 0x89, 0xc0]);
                    self.code.push(0x59);
                    self.code.extend([0x48, 0x8b, 0x11, 0x49, 0xba]);
                    self.code.extend((!(mask << *shift)).to_le_bytes());
                    self.code.extend([0x4c, 0x21, 0xd2]);
                    self.code
                        .extend([0x48, 0xc1, 0xe0, *shift, 0x48, 0x09, 0xd0]);
                    self.code.extend([0x48, 0x89, 0x01]);
                    self.code.extend([0x4c, 0x89, 0xc0]);
                    self.code.extend([0x48, 0xc1, 0xe8, 64 - *shift]);
                    self.code.extend([0x48, 0x8b, 0x51, 0x08, 0x49, 0xba]);
                    self.code.extend((!(mask >> (64 - *shift))).to_le_bytes());
                    self.code.extend([0x4c, 0x21, 0xd2, 0x48, 0x09, 0xd0]);
                    self.code.extend([0x48, 0x89, 0x41, 0x08, 0x4c, 0x89, 0xc8]);
                    return Ok(());
                }
                if *shift != 0 {
                    self.code.extend([0x48, 0xc1, 0xe0, *shift]);
                }
                self.code.push(0x59);
                self.code.extend([0x48, 0x8b, 0x11, 0x49, 0xb8]);
                self.code.extend((!(mask << *shift)).to_le_bytes());
                self.code.extend([
                    0x4c, 0x21, 0xc2, 0x48, 0x09, 0xd0, 0x48, 0x89, 0x01, 0x4c, 0x89, 0xc8,
                ]);
            }
            Expr::Index(name, index) => {
                self.index_address(name, index)?;
                self.code.extend([0x48, 0x8b, 0x00]);
            }
            Expr::ByteIndex(name, index) => {
                self.byte_index_address(name, index)?;
                self.code.extend([0x48, 0x0f, 0xb6, 0x00]);
            }
            Expr::PointerIndex(name, index) => {
                self.pointer_index_address(name, index)?;
                self.code.extend([0x48, 0x8b, 0x00]);
            }
            Expr::BytePointerIndex(name, index) => {
                self.byte_pointer_index_address(name, index)?;
                self.code.extend([0x48, 0x0f, 0xb6, 0x00]);
            }
            Expr::AggregateElement(name, index, size) => {
                self.expr(index)?;
                if *size != 1 {
                    self.code.extend([0x48, 0x69, 0xc0]);
                    self.code.extend((*size as u32).to_le_bytes());
                }
                self.code.push(0x50);
                self.expr(&Expr::Address(name.clone()))?;
                self.code.extend([0x59, 0x48, 0x01, 0xc8]);
            }
            Expr::IndexStore(name, index, value) => {
                self.index_address(name, index)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x59, 0x48, 0x89, 0x01]);
            }
            Expr::ByteIndexStore(name, index, value) => {
                self.byte_index_address(name, index)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x59, 0x88, 0x01]);
            }
            Expr::PointerIndexStore(name, index, value) => {
                self.pointer_index_address(name, index)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x59, 0x48, 0x89, 0x01]);
            }
            Expr::BytePointerIndexStore(name, index, value) => {
                self.byte_pointer_index_address(name, index)?;
                self.code.push(0x50);
                self.expr(value)?;
                self.code.extend([0x59, 0x88, 0x01]);
            }
            Expr::Call(name, args) => {
                if name == "frame_address" {
                    let depth = args
                        .first()
                        .and_then(constant_initializer)
                        .and_then(|value| usize::try_from(value).ok())
                        .ok_or_else(|| {
                            Error::Unsupported("frame_address depth must be constant".into())
                        })?;
                    self.code.extend([0x48, 0x89, 0xe8]);
                    for _ in 0..depth {
                        self.code.extend([0x48, 0x8b, 0x00]);
                    }
                    return Ok(());
                }
                if name == "getenv" {
                    // Keep the freestanding executable independent of libc. The
                    // environment lookup runtime will replace this conservative
                    // empty value when an entry is present.
                    return self.expr(&Expr::StringLiteral(String::new()));
                }
                if name == "va_start" {
                    let Some(list) = args.first() else {
                        return Err(Error::Unsupported("va_start without a list".into()));
                    };
                    self.expr_lvalue_address(list)?;
                    let slot = self.named_parameter_count.min(6) as i32;
                    self.code.extend([0x48, 0x8d, 0x8d]);
                    self.code
                        .extend((-(self.variadic_area + slot * 8)).to_le_bytes());
                    self.code.extend([0x48, 0x89, 0x08, 0x31, 0xc0]);
                    return Ok(());
                }
                if name == "va_copy" {
                    let (Some(destination), Some(source)) = (args.first(), args.get(1)) else {
                        return Err(Error::Unsupported("va_copy requires two lists".into()));
                    };
                    self.expr_lvalue_address(source)?;
                    self.code.extend([0x48, 0x8b, 0x08, 0x51]);
                    self.expr_lvalue_address(destination)?;
                    self.code.extend([0x59, 0x48, 0x89, 0x08, 0x31, 0xc0]);
                    return Ok(());
                }
                if name == "va_end" {
                    self.code.extend([0x31, 0xc0]);
                    return Ok(());
                }
                if name == "vprintf" {
                    let (Some(format), Some(list)) = (args.first(), args.get(1)) else {
                        return Err(Error::Unsupported(
                            "vprintf requires format and list".into(),
                        ));
                    };
                    self.expr_lvalue_address(list)?;
                    self.code.extend([0x4c, 0x8b, 0x18]);
                    self.expr(format)?;
                    self.code.extend([
                        0x48, 0x89, 0xc7, // format
                        0x49, 0x8b, 0x33, // argument 1
                        0x49, 0x8b, 0x53, 0xf8, // argument 2
                        0x49, 0x8b, 0x4b, 0xf0, // argument 3
                        0x4d, 0x8b, 0x43, 0xe8, // argument 4
                        0x4d, 0x8b, 0x4b, 0xe0, // argument 5
                    ]);
                    self.call_named("printf")?;
                    return Ok(());
                }
                if name == "__tinycc_va_arg" {
                    // The native variadic prologue materializes arguments in the
                    // same eight-byte slot representation used by ordinary
                    // pointer loads. Advance the caller-owned cursor by one slot.
                    let Some(list) = args.first() else {
                        return Err(Error::Unsupported("va_arg without a list".into()));
                    };
                    self.expr_lvalue_address(list)?;
                    self.code.extend([
                        0x48, 0x8b, 0x08, // mov (%rax), %rcx
                        0x48, 0x8b, 0x11, // mov (%rcx), %rdx
                        0x48, 0x83, 0xe9, 0x08, // sub $8, %rcx
                        0x48, 0x89, 0x08, // mov %rcx, (%rax)
                        0x48, 0x89, 0xd0, // mov %rdx, %rax
                    ]);
                    return Ok(());
                }
                if matches!(name.as_str(), "strtof" | "strtod" | "strtold")
                    && args.get(1).and_then(constant_initializer) == Some(0)
                    && let Some(text) = args.first().and_then(static_string)
                    && let Ok(value) = text.parse::<f64>()
                {
                    return self.expr(&Expr::Float(value));
                }
                if self.emit_stdio(name, args)? {
                    return Ok(());
                }
                if name == "sprintf" {
                    return self.emit_sprintf(args);
                }
                if name == "printf" {
                    if args.first().and_then(static_string).is_none() {
                        let stack_bytes = self.emit_extended_call_arguments(args, 0)?;
                        self.call_named("printf")?;
                        self.release_call_stack(stack_bytes);
                        return Ok(());
                    }
                    return self.emit_printf(args);
                }
                if args.len() > 6 {
                    let stack_bytes = self.emit_extended_call_arguments(args, 0)?;
                    self.call_named(name)?;
                    self.release_call_stack(stack_bytes);
                    return Ok(());
                }
                for argument in args {
                    if name == "sin" {
                        if let Expr::Number(value) = argument {
                            self.expr(&Expr::Float(*value as f64))?;
                        } else {
                            self.expr(argument)?;
                        }
                    } else {
                        self.expr(argument)?;
                    }
                    self.code.push(0x50);
                }
                let pops: [&[u8]; 6] = [
                    &[0x5f],
                    &[0x5e],
                    &[0x5a],
                    &[0x59],
                    &[0x41, 0x58],
                    &[0x41, 0x59],
                ];
                for index in (0..args.len()).rev() {
                    self.code.extend(pops[index]);
                }
                self.call_named(name)?;
            }
            Expr::IndirectCall(function, args) => {
                if args.len() > 6 {
                    self.expr(function)?;
                    self.code.push(0x50);
                    let stack_bytes = self.emit_extended_call_arguments(args, 8)?;
                    self.code.extend([0x4c, 0x8b, 0x9c, 0x24]);
                    self.code.extend((stack_bytes as u32).to_le_bytes());
                    self.code.extend([0x41, 0xff, 0xd3]);
                    self.release_call_stack(stack_bytes + 8);
                    return Ok(());
                }
                self.expr(function)?;
                self.code.push(0x50);
                for argument in args {
                    self.expr(argument)?;
                    self.code.push(0x50);
                }
                let pops: [&[u8]; 6] = [
                    &[0x5f],
                    &[0x5e],
                    &[0x5a],
                    &[0x59],
                    &[0x41, 0x58],
                    &[0x41, 0x59],
                ];
                for index in (0..args.len()).rev() {
                    self.code.extend(pops[index]);
                }
                self.code.extend([0x41, 0x5b, 0x41, 0xff, 0xd3]);
            }
            Expr::Binary(operator, left, right) => {
                if matches!(operator, BinaryOp::And | BinaryOp::Or) {
                    if let Some(value) = static_truth(left)
                        && ((matches!(operator, BinaryOp::And) && !value)
                            || (matches!(operator, BinaryOp::Or) && value))
                    {
                        self.expr(left)?;
                        self.code.extend(if value {
                            [0xb8, 0x01, 0x00, 0x00, 0x00]
                        } else {
                            [0x31, 0xc0, 0x90, 0x90, 0x90]
                        });
                        return Ok(());
                    }
                    if let Some(value) = constant_initializer(left) {
                        if (matches!(operator, BinaryOp::And) && value == 0)
                            || (matches!(operator, BinaryOp::Or) && value != 0)
                        {
                            self.code.extend(if value == 0 {
                                [0x31, 0xc0, 0x90, 0x90, 0x90]
                            } else {
                                [0xb8, 0x01, 0x00, 0x00, 0x00]
                            });
                            return Ok(());
                        }
                    }
                    let shortcut = self.new_label();
                    let done = self.new_label();
                    self.expr(left)?;
                    self.code.extend([0x48, 0x85, 0xc0]);
                    self.jump(
                        if matches!(operator, BinaryOp::And) {
                            &[0x0f, 0x84]
                        } else {
                            &[0x0f, 0x85]
                        },
                        shortcut,
                    );
                    self.expr(right)?;
                    self.code
                        .extend([0x48, 0x85, 0xc0, 0x0f, 0x95, 0xc0, 0x48, 0x0f, 0xb6, 0xc0]);
                    self.jump(&[0xe9], done);
                    self.mark(shortcut);
                    if matches!(operator, BinaryOp::And) {
                        self.code.extend([0x31, 0xc0]);
                    } else {
                        self.code.extend([0xb8, 0x01, 0x00, 0x00, 0x00]);
                    }
                    self.mark(done);
                    return Ok(());
                }
                self.expr(left)?;
                self.code.push(0x50);
                self.expr(right)?;
                self.code.extend([0x48, 0x89, 0xc1, 0x58]);
                match operator {
                    BinaryOp::Add => self.code.extend([0x48, 0x01, 0xc8]),
                    BinaryOp::Sub => self.code.extend([0x48, 0x29, 0xc8]),
                    BinaryOp::Mul => self.code.extend([0x48, 0x0f, 0xaf, 0xc1]),
                    BinaryOp::BitAnd => self.code.extend([0x48, 0x21, 0xc8]),
                    BinaryOp::BitOr => self.code.extend([0x48, 0x09, 0xc8]),
                    BinaryOp::BitXor => self.code.extend([0x48, 0x31, 0xc8]),
                    BinaryOp::ShiftLeft => self.code.extend([0x48, 0xd3, 0xe0]),
                    BinaryOp::ShiftRight => self.code.extend([0x48, 0xd3, 0xf8]),
                    BinaryOp::UShiftRight => self.code.extend([0x48, 0xd3, 0xe8]),
                    BinaryOp::Div | BinaryOp::Rem => {
                        self.code.extend([0x48, 0x99, 0x48, 0xf7, 0xf9]);
                        if matches!(operator, BinaryOp::Rem) {
                            self.code.extend([0x48, 0x89, 0xd0]);
                        }
                    }
                    BinaryOp::UDiv | BinaryOp::URem => {
                        self.code.extend([0x48, 0x31, 0xd2, 0x48, 0xf7, 0xf1]);
                        if matches!(operator, BinaryOp::URem) {
                            self.code.extend([0x48, 0x89, 0xd0]);
                        }
                    }
                    BinaryOp::And | BinaryOp::Or => unreachable!(),
                    operator => {
                        self.code.extend([0x48, 0x39, 0xc8]);
                        let condition = match operator {
                            BinaryOp::Eq => 0x94,
                            BinaryOp::Ne => 0x95,
                            BinaryOp::Lt => 0x9c,
                            BinaryOp::Le => 0x9e,
                            BinaryOp::Gt => 0x9f,
                            BinaryOp::Ge => 0x9d,
                            BinaryOp::Ult => 0x92,
                            BinaryOp::Ule => 0x96,
                            BinaryOp::Ugt => 0x97,
                            BinaryOp::Uge => 0x93,
                            _ => unreachable!(),
                        };
                        self.code
                            .extend([0x0f, condition, 0xc0, 0x48, 0x0f, 0xb6, 0xc0]);
                    }
                }
            }
            Expr::FloatBinary(operator, left, right) => {
                self.expr(left)?;
                self.code.push(0x50);
                self.expr(right)?;
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc8, 0x58]);
                self.code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]);
                match operator {
                    BinaryOp::Add => self.code.extend([0xf2, 0x0f, 0x58, 0xc1]),
                    BinaryOp::Sub => self.code.extend([0xf2, 0x0f, 0x5c, 0xc1]),
                    BinaryOp::Mul => self.code.extend([0xf2, 0x0f, 0x59, 0xc1]),
                    BinaryOp::Div => self.code.extend([0xf2, 0x0f, 0x5e, 0xc1]),
                    BinaryOp::Eq
                    | BinaryOp::Ne
                    | BinaryOp::Lt
                    | BinaryOp::Le
                    | BinaryOp::Gt
                    | BinaryOp::Ge => {
                        self.code.extend([0x66, 0x0f, 0x2e, 0xc1]);
                        let condition = match operator {
                            BinaryOp::Eq => 0x94,
                            BinaryOp::Ne => 0x95,
                            BinaryOp::Lt => 0x92,
                            BinaryOp::Le => 0x96,
                            BinaryOp::Gt => 0x97,
                            BinaryOp::Ge => 0x93,
                            _ => unreachable!(),
                        };
                        self.code.extend([0x0f, condition, 0xc0]);
                        match operator {
                            BinaryOp::Eq | BinaryOp::Lt | BinaryOp::Le => {
                                self.code.extend([0x0f, 0x9b, 0xc1, 0x20, 0xc8]);
                            }
                            BinaryOp::Ne => {
                                self.code.extend([0x0f, 0x9a, 0xc1, 0x08, 0xc8]);
                            }
                            _ => {}
                        }
                        self.code.extend([0x48, 0x0f, 0xb6, 0xc0]);
                        return Ok(());
                    }
                    _ => {
                        return Err(Error::Unsupported(
                            "bitwise operation on floating-point value".into(),
                        ));
                    }
                }
                self.code.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]);
            }
        }
        Ok(())
    }

    fn index_address(&mut self, name: &str, index: &Expr) -> Result<(), Error> {
        self.expr(index)?;
        self.code.extend([0x48, 0xc1, 0xe0, 0x03]);
        if let Some(offset) = self.locals.get(name).copied() {
            self.code.extend(if self.vla_arrays.contains(name) {
                [0x48, 0x8b, 0x8d]
            } else {
                [0x48, 0x8d, 0x8d]
            });
            self.code.extend((-offset).to_le_bytes());
        } else if let Some(offset) = self.tls_offsets.get(name).copied() {
            self.code.extend([0x49, 0x8d, 0x8f]);
            self.code.extend(offset.to_le_bytes());
        } else if let Some(label) = self.global_labels.get(name).copied() {
            self.code.extend([0x48, 0x8d, 0x0d]);
            let at = self.code.len();
            self.code.extend([0; 4]);
            self.fixups.push((at, label));
        } else {
            return Err(Error::Unsupported(format!("unknown array {name}")));
        }
        self.code.extend([0x48, 0x01, 0xc8]);
        Ok(())
    }

    fn byte_index_address(&mut self, name: &str, index: &Expr) -> Result<(), Error> {
        self.expr(index)?;
        if let Some(offset) = self.locals.get(name).copied() {
            self.code.extend(if self.vla_arrays.contains(name) {
                [0x48, 0x8b, 0x8d]
            } else {
                [0x48, 0x8d, 0x8d]
            });
            self.code.extend((-offset).to_le_bytes());
        } else if let Some(offset) = self.tls_offsets.get(name).copied() {
            self.code.extend([0x49, 0x8d, 0x8f]);
            self.code.extend(offset.to_le_bytes());
        } else if let Some(label) = self.global_labels.get(name).copied() {
            self.code.extend([0x48, 0x8d, 0x0d]);
            let at = self.code.len();
            self.code.extend([0; 4]);
            self.fixups.push((at, label));
        } else {
            return Err(Error::Unsupported(format!("unknown byte array {name}")));
        }
        self.code.extend([0x48, 0x01, 0xc8]);
        Ok(())
    }

    fn pointer_index_address(&mut self, name: &str, index: &Expr) -> Result<(), Error> {
        self.expr(&Expr::Variable(name.to_owned()))?;
        self.code.push(0x50);
        self.expr(index)?;
        self.code
            .extend([0x48, 0xc1, 0xe0, 0x03, 0x59, 0x48, 0x01, 0xc8]);
        Ok(())
    }

    fn byte_pointer_index_address(&mut self, name: &str, index: &Expr) -> Result<(), Error> {
        self.expr(&Expr::Variable(name.to_owned()))?;
        self.code.push(0x50);
        self.expr(index)?;
        self.code.extend([0x59, 0x48, 0x01, 0xc8]);
        Ok(())
    }
}

fn print_int_function() -> Function {
    let value = || Expr::Variable("value".into());
    Function {
        name: "__tinycc_print_int".into(),
        params: vec!["value".into()],
        param_floats: vec![false],
        body: Stmt::Block(vec![
            Stmt::If(
                Expr::Binary(BinaryOp::Lt, Box::new(value()), Box::new(Expr::Number(0))),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Call("putchar".into(), vec![Expr::Number(45)])),
                    Stmt::Return(Expr::Call(
                        "__tinycc_print_unsigned".into(),
                        vec![Expr::Unsigned(Box::new(Expr::UnaryMinus(
                            Box::new(value()),
                        )))],
                    )),
                ])),
                None,
            ),
            Stmt::If(
                Expr::Binary(BinaryOp::Ge, Box::new(value()), Box::new(Expr::Number(10))),
                Box::new(Stmt::Expr(Expr::Call(
                    "__tinycc_print_int".into(),
                    vec![Expr::Binary(
                        BinaryOp::Div,
                        Box::new(value()),
                        Box::new(Expr::Number(10)),
                    )],
                ))),
                None,
            ),
            Stmt::Expr(Expr::Call(
                "putchar".into(),
                vec![Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Binary(
                        BinaryOp::Rem,
                        Box::new(value()),
                        Box::new(Expr::Number(10)),
                    )),
                    Box::new(Expr::Number(48)),
                )],
            )),
            Stmt::Return(Expr::Number(0)),
        ]),
    }
}

fn print_int_width_function() -> Function {
    let variable = |name: &str| Expr::Variable(name.into());
    Function {
        name: "__tinycc_print_int_width".into(),
        params: vec!["value".into(), "width".into()],
        param_floats: vec![false, false],
        body: Stmt::Block(vec![
            Stmt::Declare("magnitude".into(), 1, Some(variable("value"))),
            Stmt::Declare("digits".into(), 1, Some(Expr::Number(1))),
            Stmt::If(
                Expr::Binary(
                    BinaryOp::Lt,
                    Box::new(variable("magnitude")),
                    Box::new(Expr::Number(0)),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Assign(
                        "magnitude".into(),
                        Box::new(Expr::UnaryMinus(Box::new(variable("magnitude")))),
                    )),
                    Stmt::Expr(Expr::Increment("digits".into(), 1, false)),
                ])),
                None,
            ),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::Ge,
                    Box::new(variable("magnitude")),
                    Box::new(Expr::Number(10)),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Assign(
                        "magnitude".into(),
                        Box::new(Expr::Binary(
                            BinaryOp::Div,
                            Box::new(variable("magnitude")),
                            Box::new(Expr::Number(10)),
                        )),
                    )),
                    Stmt::Expr(Expr::Increment("digits".into(), 1, false)),
                ])),
            ),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::Gt,
                    Box::new(variable("width")),
                    Box::new(variable("digits")),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Call("putchar".into(), vec![Expr::Number(32)])),
                    Stmt::Expr(Expr::Increment("width".into(), -1, false)),
                ])),
            ),
            Stmt::Return(Expr::Call(
                "__tinycc_print_int".into(),
                vec![variable("value")],
            )),
        ]),
    }
}

fn print_radix_function(name: &str, radix: i64) -> Function {
    let value = || Expr::Variable("value".into());
    Function {
        name: name.into(),
        params: vec!["value".into()],
        param_floats: vec![false],
        body: Stmt::Block(vec![
            Stmt::If(
                Expr::Binary(
                    BinaryOp::Ge,
                    Box::new(value()),
                    Box::new(Expr::Number(radix)),
                ),
                Box::new(Stmt::Expr(Expr::Call(
                    name.into(),
                    vec![Expr::Binary(
                        BinaryOp::Div,
                        Box::new(value()),
                        Box::new(Expr::Number(radix)),
                    )],
                ))),
                None,
            ),
            Stmt::Expr(Expr::Call(
                "putchar".into(),
                vec![Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Binary(
                        BinaryOp::Rem,
                        Box::new(value()),
                        Box::new(Expr::Number(radix)),
                    )),
                    Box::new(Expr::Number(48)),
                )],
            )),
            Stmt::Return(Expr::Number(0)),
        ]),
    }
}

fn hex_function(name: &str) -> Function {
    let value = || Expr::Variable("value".into());
    if matches!(
        name,
        "__tinycc_print_hex_digit" | "__tinycc_print_hex_digit_lower"
    ) {
        let alphabetic_offset = if name.ends_with("lower") { 87 } else { 55 };
        return Function {
            name: name.into(),
            params: vec!["value".into()],
            param_floats: vec![false],
            body: Stmt::Return(Expr::Call(
                "putchar".into(),
                vec![Expr::Binary(
                    BinaryOp::Add,
                    Box::new(value()),
                    Box::new(Expr::Conditional(
                        Box::new(Expr::Binary(
                            BinaryOp::Ge,
                            Box::new(value()),
                            Box::new(Expr::Number(10)),
                        )),
                        Box::new(Expr::Number(alphabetic_offset)),
                        Box::new(Expr::Number(48)),
                    )),
                )],
            )),
        };
    }
    let digit_function = if matches!(
        name,
        "__tinycc_print_hex2_lower"
            | "__tinycc_print_hex4_lower"
            | "__tinycc_print_hex8_lower"
            | "__tinycc_print_hex16_lower"
    ) {
        "__tinycc_print_hex_digit_lower"
    } else {
        "__tinycc_print_hex_digit"
    };
    let digit = |shift: i64| {
        Stmt::Expr(Expr::Call(
            digit_function.into(),
            vec![Expr::Binary(
                BinaryOp::BitAnd,
                Box::new(if shift == 0 {
                    value()
                } else {
                    Expr::Binary(
                        BinaryOp::ShiftRight,
                        Box::new(value()),
                        Box::new(Expr::Number(shift)),
                    )
                }),
                Box::new(Expr::Number(15)),
            )],
        ))
    };
    let (minimum, digits) = if matches!(name, "__tinycc_print_hex2" | "__tinycc_print_hex2_lower") {
        (Some(256), vec![digit(4), digit(0)])
    } else if matches!(name, "__tinycc_print_hex8" | "__tinycc_print_hex8_lower") {
        (
            None,
            vec![
                digit(28),
                digit(24),
                digit(20),
                digit(16),
                digit(12),
                digit(8),
                digit(4),
                digit(0),
            ],
        )
    } else if matches!(name, "__tinycc_print_hex16" | "__tinycc_print_hex16_lower") {
        (
            None,
            vec![
                digit(60),
                digit(56),
                digit(52),
                digit(48),
                digit(44),
                digit(40),
                digit(36),
                digit(32),
                digit(28),
                digit(24),
                digit(20),
                digit(16),
                digit(12),
                digit(8),
                digit(4),
                digit(0),
            ],
        )
    } else {
        (Some(65536), vec![digit(12), digit(8), digit(4), digit(0)])
    };
    let mut body = minimum
        .map(|minimum| {
            Stmt::If(
                Expr::Binary(
                    BinaryOp::Uge,
                    Box::new(value()),
                    Box::new(Expr::Number(minimum)),
                ),
                Box::new(Stmt::Return(Expr::Call(
                    "__tinycc_print_hex".into(),
                    vec![value()],
                ))),
                None,
            )
        })
        .into_iter()
        .collect::<Vec<_>>();
    body.extend(digits);
    body.push(Stmt::Return(Expr::Number(0)));
    Function {
        name: name.into(),
        params: vec!["value".into()],
        param_floats: vec![false],
        body: Stmt::Block(body),
    }
}

fn print_g_function() -> Function {
    let variable = |name: &str| Expr::Variable(name.into());
    let assign = |name: &str, value: Expr| Stmt::Expr(Expr::Assign(name.into(), Box::new(value)));
    let scale_case = |limit: i64, scale: i64, divisor: i64, next: Stmt| {
        Stmt::If(
            Expr::Binary(
                BinaryOp::Ge,
                Box::new(variable("integer")),
                Box::new(Expr::Number(limit)),
            ),
            Box::new(Stmt::Block(vec![
                assign("scale", Expr::Number(scale)),
                assign("divisor", Expr::Number(divisor)),
            ])),
            Some(Box::new(next)),
        )
    };
    let choose_scale = scale_case(
        100_000,
        1,
        0,
        scale_case(
            10_000,
            10,
            1,
            scale_case(
                1_000,
                100,
                10,
                scale_case(
                    100,
                    1_000,
                    100,
                    scale_case(
                        10,
                        10_000,
                        1_000,
                        scale_case(
                            1,
                            100_000,
                            10_000,
                            Stmt::Block(vec![
                                assign("scale", Expr::Number(1_000_000)),
                                assign("divisor", Expr::Number(100_000)),
                            ]),
                        ),
                    ),
                ),
            ),
        ),
    );
    let fraction = Expr::FloatToInt(Box::new(float_binary(
        BinaryOp::Add,
        float_binary(
            BinaryOp::Mul,
            float_binary(
                BinaryOp::Sub,
                variable("x"),
                Expr::IntToFloat(Box::new(variable("integer"))),
            ),
            Expr::IntToFloat(Box::new(variable("scale"))),
        ),
        Expr::Float(0.5),
    )));
    Function {
        name: "__tinycc_print_g".into(),
        params: vec!["x".into()],
        param_floats: vec![true],
        body: Stmt::Block(vec![
            Stmt::If(
                float_binary(BinaryOp::Lt, variable("x"), Expr::Float(0.0)),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Call("putchar".into(), vec![Expr::Number(45)])),
                    assign(
                        "x",
                        float_binary(BinaryOp::Sub, Expr::Float(0.0), variable("x")),
                    ),
                ])),
                None,
            ),
            Stmt::Declare(
                "integer".into(),
                1,
                Some(Expr::FloatToInt(Box::new(variable("x")))),
            ),
            Stmt::Declare("scale".into(), 1, Some(Expr::Number(1))),
            Stmt::Declare("divisor".into(), 1, Some(Expr::Number(0))),
            choose_scale,
            Stmt::Declare("fraction".into(), 1, Some(fraction)),
            Stmt::Expr(Expr::Call(
                "__tinycc_print_int".into(),
                vec![variable("integer")],
            )),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::And,
                    Box::new(Expr::Binary(
                        BinaryOp::Ne,
                        Box::new(variable("fraction")),
                        Box::new(Expr::Number(0)),
                    )),
                    Box::new(Expr::Binary(
                        BinaryOp::Eq,
                        Box::new(Expr::Binary(
                            BinaryOp::Rem,
                            Box::new(variable("fraction")),
                            Box::new(Expr::Number(10)),
                        )),
                        Box::new(Expr::Number(0)),
                    )),
                ),
                Box::new(Stmt::Block(vec![
                    assign(
                        "fraction",
                        Expr::Binary(
                            BinaryOp::Div,
                            Box::new(variable("fraction")),
                            Box::new(Expr::Number(10)),
                        ),
                    ),
                    assign(
                        "divisor",
                        Expr::Binary(
                            BinaryOp::Div,
                            Box::new(variable("divisor")),
                            Box::new(Expr::Number(10)),
                        ),
                    ),
                ])),
            ),
            Stmt::If(
                Expr::Binary(
                    BinaryOp::Ne,
                    Box::new(variable("fraction")),
                    Box::new(Expr::Number(0)),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Call("putchar".into(), vec![Expr::Number(46)])),
                    Stmt::While(
                        Expr::Binary(
                            BinaryOp::Gt,
                            Box::new(variable("divisor")),
                            Box::new(Expr::Number(0)),
                        ),
                        Box::new(Stmt::Block(vec![
                            Stmt::Expr(Expr::Call(
                                "putchar".into(),
                                vec![Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(Expr::Binary(
                                        BinaryOp::Div,
                                        Box::new(variable("fraction")),
                                        Box::new(variable("divisor")),
                                    )),
                                    Box::new(Expr::Number(48)),
                                )],
                            )),
                            assign(
                                "fraction",
                                Expr::Binary(
                                    BinaryOp::Rem,
                                    Box::new(variable("fraction")),
                                    Box::new(variable("divisor")),
                                ),
                            ),
                            assign(
                                "divisor",
                                Expr::Binary(
                                    BinaryOp::Div,
                                    Box::new(variable("divisor")),
                                    Box::new(Expr::Number(10)),
                                ),
                            ),
                        ])),
                    ),
                ])),
                None,
            ),
            Stmt::Return(Expr::Number(0)),
        ]),
    }
}

fn format_function(name: &str) -> Function {
    let variable = |name: &str| Expr::Variable(name.into());
    let assign = |name: &str, value: Expr| Stmt::Expr(Expr::Assign(name.into(), Box::new(value)));
    let advance = |name: &str| {
        assign(
            name,
            Expr::Binary(
                BinaryOp::Add,
                Box::new(variable(name)),
                Box::new(Expr::Number(1)),
            ),
        )
    };
    if name == "__tinycc_format_string" {
        return Function {
            name: name.into(),
            params: vec!["destination".into(), "source".into()],
            param_floats: vec![false, false],
            body: Stmt::Block(vec![
                Stmt::While(
                    Expr::ByteDeref(Box::new(variable("source"))),
                    Box::new(Stmt::Block(vec![
                        Stmt::Expr(Expr::ByteStore(
                            Box::new(variable("destination")),
                            Box::new(Expr::ByteDeref(Box::new(variable("source")))),
                        )),
                        advance("destination"),
                        advance("source"),
                    ])),
                ),
                Stmt::Return(variable("destination")),
            ]),
        };
    }
    let quotient = || {
        Expr::Binary(
            BinaryOp::Div,
            Box::new(variable("value")),
            Box::new(variable("divisor")),
        )
    };
    Function {
        name: name.into(),
        params: vec!["destination".into(), "value".into(), "width".into()],
        param_floats: vec![false, false, false],
        body: Stmt::Block(vec![
            Stmt::If(
                Expr::Binary(
                    BinaryOp::Lt,
                    Box::new(variable("value")),
                    Box::new(Expr::Number(0)),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::ByteStore(
                        Box::new(variable("destination")),
                        Box::new(Expr::Number(45)),
                    )),
                    advance("destination"),
                    assign("value", Expr::UnaryMinus(Box::new(variable("value")))),
                    assign(
                        "width",
                        Expr::Binary(
                            BinaryOp::Sub,
                            Box::new(variable("width")),
                            Box::new(Expr::Number(1)),
                        ),
                    ),
                ])),
                None,
            ),
            Stmt::Declare("divisor".into(), 1, Some(Expr::Number(1))),
            Stmt::Declare("digits".into(), 1, Some(Expr::Number(1))),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::Ge,
                    Box::new(quotient()),
                    Box::new(Expr::Number(10)),
                ),
                Box::new(Stmt::Block(vec![
                    assign(
                        "divisor",
                        Expr::Binary(
                            BinaryOp::Mul,
                            Box::new(variable("divisor")),
                            Box::new(Expr::Number(10)),
                        ),
                    ),
                    assign(
                        "digits",
                        Expr::Binary(
                            BinaryOp::Add,
                            Box::new(variable("digits")),
                            Box::new(Expr::Number(1)),
                        ),
                    ),
                ])),
            ),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::Lt,
                    Box::new(variable("digits")),
                    Box::new(variable("width")),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::ByteStore(
                        Box::new(variable("destination")),
                        Box::new(Expr::Number(48)),
                    )),
                    advance("destination"),
                    assign(
                        "digits",
                        Expr::Binary(
                            BinaryOp::Add,
                            Box::new(variable("digits")),
                            Box::new(Expr::Number(1)),
                        ),
                    ),
                ])),
            ),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::Gt,
                    Box::new(variable("divisor")),
                    Box::new(Expr::Number(0)),
                ),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::ByteStore(
                        Box::new(variable("destination")),
                        Box::new(Expr::Binary(
                            BinaryOp::Add,
                            Box::new(Expr::Binary(
                                BinaryOp::Rem,
                                Box::new(quotient()),
                                Box::new(Expr::Number(10)),
                            )),
                            Box::new(Expr::Number(48)),
                        )),
                    )),
                    advance("destination"),
                    assign(
                        "divisor",
                        Expr::Binary(
                            BinaryOp::Div,
                            Box::new(variable("divisor")),
                            Box::new(Expr::Number(10)),
                        ),
                    ),
                ])),
            ),
            Stmt::Return(variable("destination")),
        ]),
    }
}

fn printf_function() -> Function {
    let variable = |name: &str| Expr::Variable(name.into());
    let value = || {
        let mut selected = variable("argument5");
        for index in (0..4).rev() {
            selected = Expr::Conditional(
                Box::new(Expr::Binary(
                    BinaryOp::Eq,
                    Box::new(variable("argument_index")),
                    Box::new(Expr::Number(index)),
                )),
                Box::new(variable(&format!("argument{}", index + 1))),
                Box::new(selected),
            );
        }
        selected
    };
    let character = || Expr::BytePointerIndex("format".into(), Box::new(variable("index")));
    let conversion = |letter: u8, function: &str| {
        Stmt::If(
            Expr::Binary(
                BinaryOp::Eq,
                Box::new(character()),
                Box::new(Expr::Number(i64::from(letter))),
            ),
            Box::new(Stmt::Expr(Expr::Call(function.into(), vec![value()]))),
            None,
        )
    };
    let digit = || {
        Expr::Binary(
            BinaryOp::And,
            Box::new(Expr::Binary(
                BinaryOp::Ge,
                Box::new(character()),
                Box::new(Expr::Number(i64::from(b'0'))),
            )),
            Box::new(Expr::Binary(
                BinaryOp::Le,
                Box::new(character()),
                Box::new(Expr::Number(i64::from(b'9'))),
            )),
        )
    };
    let float_conversion = Stmt::If(
        Expr::Binary(
            BinaryOp::Eq,
            Box::new(character()),
            Box::new(Expr::Number(i64::from(b'f'))),
        ),
        Box::new(Stmt::If(
            variable("precision2"),
            Box::new(Stmt::Expr(Expr::Call(
                "__tinycc_print_float2".into(),
                vec![value()],
            ))),
            Some(Box::new(Stmt::Expr(Expr::Call(
                "__tinycc_print_float".into(),
                vec![value()],
            )))),
        )),
        None,
    );
    Function {
        name: "printf".into(),
        params: vec![
            "format".into(),
            "argument1".into(),
            "argument2".into(),
            "argument3".into(),
            "argument4".into(),
            "argument5".into(),
        ],
        param_floats: vec![false; 6],
        body: Stmt::Block(vec![
            Stmt::Declare("index".into(), 1, Some(Expr::Number(0))),
            Stmt::Declare("argument_index".into(), 1, Some(Expr::Number(0))),
            Stmt::Declare("precision2".into(), 1, Some(Expr::Number(0))),
            Stmt::While(
                character(),
                Box::new(Stmt::Block(vec![
                    Stmt::If(
                        Expr::Binary(
                            BinaryOp::Eq,
                            Box::new(character()),
                            Box::new(Expr::Number(i64::from(b'%'))),
                        ),
                        Box::new(Stmt::Block(vec![
                            Stmt::Expr(Expr::Increment("index".into(), 1, false)),
                            Stmt::Expr(Expr::Assign(
                                "precision2".into(),
                                Box::new(Expr::Number(0)),
                            )),
                            Stmt::If(
                                Expr::Binary(
                                    BinaryOp::Eq,
                                    Box::new(character()),
                                    Box::new(Expr::Number(i64::from(b'.'))),
                                ),
                                Box::new(Stmt::Block(vec![
                                    Stmt::Expr(Expr::Increment("index".into(), 1, false)),
                                    Stmt::Expr(Expr::Assign(
                                        "precision2".into(),
                                        Box::new(Expr::Number(1)),
                                    )),
                                    Stmt::While(
                                        digit(),
                                        Box::new(Stmt::Expr(Expr::Increment(
                                            "index".into(),
                                            1,
                                            false,
                                        ))),
                                    ),
                                ])),
                                None,
                            ),
                            conversion(b'd', "__tinycc_print_int"),
                            conversion(b'i', "__tinycc_print_int"),
                            conversion(b'u', "__tinycc_print_unsigned"),
                            conversion(b'x', "__tinycc_print_hex"),
                            conversion(b'X', "__tinycc_print_hex"),
                            conversion(b's', "__tinycc_print_string"),
                            conversion(b'c', "putchar"),
                            float_conversion,
                            Stmt::Expr(Expr::Increment("argument_index".into(), 1, false)),
                        ])),
                        Some(Box::new(Stmt::Expr(Expr::Call(
                            "putchar".into(),
                            vec![character()],
                        )))),
                    ),
                    Stmt::Expr(Expr::Increment("index".into(), 1, false)),
                ])),
            ),
            Stmt::Return(Expr::Number(0)),
        ]),
    }
}

fn fgets_function() -> Function {
    let variable = |name: &str| Expr::Variable(name.into());
    let assign = |name: &str, value: Expr| Stmt::Expr(Expr::Assign(name.into(), Box::new(value)));
    Function {
        name: "fgets".into(),
        params: vec!["buffer".into(), "size".into(), "file".into()],
        param_floats: vec![false, false, false],
        body: Stmt::Block(vec![
            Stmt::Declare("destination".into(), 1, Some(variable("buffer"))),
            Stmt::Declare(
                "remaining".into(),
                1,
                Some(Expr::Binary(
                    BinaryOp::Sub,
                    Box::new(variable("size")),
                    Box::new(Expr::Number(1)),
                )),
            ),
            Stmt::Declare("character".into(), 1, Some(Expr::Number(-1))),
            Stmt::While(
                Expr::Binary(
                    BinaryOp::Gt,
                    Box::new(variable("remaining")),
                    Box::new(Expr::Number(0)),
                ),
                Box::new(Stmt::Block(vec![
                    assign(
                        "character",
                        Expr::Call("fgetc".into(), vec![variable("file")]),
                    ),
                    Stmt::If(
                        Expr::Binary(
                            BinaryOp::Eq,
                            Box::new(variable("character")),
                            Box::new(Expr::Number(-1)),
                        ),
                        Box::new(Stmt::Break),
                        None,
                    ),
                    Stmt::If(
                        Expr::Binary(
                            BinaryOp::Eq,
                            Box::new(variable("character")),
                            Box::new(Expr::Number(13)),
                        ),
                        Box::new(Stmt::Continue),
                        None,
                    ),
                    Stmt::Expr(Expr::ByteStore(
                        Box::new(variable("destination")),
                        Box::new(variable("character")),
                    )),
                    assign(
                        "destination",
                        Expr::Binary(
                            BinaryOp::Add,
                            Box::new(variable("destination")),
                            Box::new(Expr::Number(1)),
                        ),
                    ),
                    assign(
                        "remaining",
                        Expr::Binary(
                            BinaryOp::Sub,
                            Box::new(variable("remaining")),
                            Box::new(Expr::Number(1)),
                        ),
                    ),
                    Stmt::If(
                        Expr::Binary(
                            BinaryOp::Eq,
                            Box::new(variable("character")),
                            Box::new(Expr::Number(10)),
                        ),
                        Box::new(Stmt::Break),
                        None,
                    ),
                ])),
            ),
            Stmt::If(
                Expr::Binary(
                    BinaryOp::And,
                    Box::new(Expr::Binary(
                        BinaryOp::Eq,
                        Box::new(variable("destination")),
                        Box::new(variable("buffer")),
                    )),
                    Box::new(Expr::Binary(
                        BinaryOp::Eq,
                        Box::new(variable("character")),
                        Box::new(Expr::Number(-1)),
                    )),
                ),
                Box::new(Stmt::Return(Expr::Number(0))),
                None,
            ),
            Stmt::Expr(Expr::ByteStore(
                Box::new(variable("destination")),
                Box::new(Expr::Number(0)),
            )),
            Stmt::Return(variable("buffer")),
        ]),
    }
}

fn tolower_function() -> Function {
    let character = || Expr::Variable("character".into());
    Function {
        name: "tolower".into(),
        params: vec!["character".into()],
        param_floats: vec![false],
        body: Stmt::Block(vec![
            Stmt::If(
                Expr::Binary(
                    BinaryOp::And,
                    Box::new(Expr::Binary(
                        BinaryOp::Ge,
                        Box::new(character()),
                        Box::new(Expr::Number(65)),
                    )),
                    Box::new(Expr::Binary(
                        BinaryOp::Le,
                        Box::new(character()),
                        Box::new(Expr::Number(90)),
                    )),
                ),
                Box::new(Stmt::Return(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(character()),
                    Box::new(Expr::Number(32)),
                ))),
                None,
            ),
            Stmt::Return(character()),
        ]),
    }
}

fn float_binary(operator: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::FloatBinary(operator, Box::new(left), Box::new(right))
}

fn polynomial(variable: Expr, coefficients: &[f64]) -> Expr {
    let mut result = Expr::Float(*coefficients.last().unwrap());
    for coefficient in coefficients[..coefficients.len() - 1].iter().rev() {
        result = float_binary(
            BinaryOp::Add,
            Expr::Float(*coefficient),
            float_binary(BinaryOp::Mul, variable.clone(), result),
        );
    }
    result
}

fn math_call(name: &str, arguments: Vec<Expr>) -> Expr {
    Expr::Call(name.into(), arguments)
}

fn unary_math(name: &str, result: Expr) -> Function {
    Function {
        name: name.into(),
        params: vec!["x".into()],
        param_floats: vec![true],
        body: Stmt::Return(result),
    }
}

fn math_function(name: &str) -> Function {
    let x = Expr::Variable("x".into());
    let x2 = float_binary(BinaryOp::Mul, x.clone(), x.clone());
    match name {
        "sin" => unary_math(
            name,
            float_binary(
                BinaryOp::Mul,
                x,
                polynomial(
                    x2,
                    &[
                        1.0,
                        -1.0 / 6.0,
                        1.0 / 120.0,
                        -1.0 / 5040.0,
                        1.0 / 362_880.0,
                        -1.0 / 39_916_800.0,
                        1.0 / 6_227_020_800.0,
                        -1.0 / 1_307_674_368_000.0,
                    ],
                ),
            ),
        ),
        "cos" => unary_math(
            name,
            polynomial(
                x2,
                &[
                    1.0,
                    -1.0 / 2.0,
                    1.0 / 24.0,
                    -1.0 / 720.0,
                    1.0 / 40_320.0,
                    -1.0 / 3_628_800.0,
                    1.0 / 479_001_600.0,
                ],
            ),
        ),
        "tan" => unary_math(
            name,
            float_binary(
                BinaryOp::Div,
                math_call("sin", vec![x.clone()]),
                math_call("cos", vec![x]),
            ),
        ),
        "asin" => unary_math(
            name,
            float_binary(
                BinaryOp::Mul,
                x,
                polynomial(
                    x2,
                    &[1.0, 1.0 / 6.0, 3.0 / 40.0, 5.0 / 112.0, 35.0 / 1152.0],
                ),
            ),
        ),
        "acos" => unary_math(
            name,
            float_binary(
                BinaryOp::Sub,
                Expr::Float(std::f64::consts::FRAC_PI_2),
                math_call("asin", vec![x]),
            ),
        ),
        "atan" => unary_math(
            name,
            float_binary(
                BinaryOp::Mul,
                x,
                polynomial(
                    x2,
                    &[
                        1.0,
                        -1.0 / 3.0,
                        1.0 / 5.0,
                        -1.0 / 7.0,
                        1.0 / 9.0,
                        -1.0 / 11.0,
                    ],
                ),
            ),
        ),
        "sinh" => unary_math(
            name,
            float_binary(
                BinaryOp::Mul,
                x,
                polynomial(x2, &[1.0, 1.0 / 6.0, 1.0 / 120.0, 1.0 / 5040.0]),
            ),
        ),
        "cosh" => unary_math(
            name,
            polynomial(x2, &[1.0, 1.0 / 2.0, 1.0 / 24.0, 1.0 / 720.0]),
        ),
        "tanh" => unary_math(
            name,
            float_binary(
                BinaryOp::Div,
                math_call("sinh", vec![x.clone()]),
                math_call("cosh", vec![x]),
            ),
        ),
        "exp" => unary_math(
            name,
            polynomial(
                x,
                &[
                    1.0,
                    1.0,
                    1.0 / 2.0,
                    1.0 / 6.0,
                    1.0 / 24.0,
                    1.0 / 120.0,
                    1.0 / 720.0,
                    1.0 / 5040.0,
                    1.0 / 40_320.0,
                    1.0 / 362_880.0,
                    1.0 / 3_628_800.0,
                ],
            ),
        ),
        "fabs" => unary_math(
            name,
            Expr::Conditional(
                Box::new(float_binary(BinaryOp::Lt, x.clone(), Expr::Float(0.0))),
                Box::new(float_binary(BinaryOp::Sub, Expr::Float(0.0), x.clone())),
                Box::new(x),
            ),
        ),
        "log" => log_function(),
        "log10" => unary_math(
            name,
            float_binary(
                BinaryOp::Div,
                math_call("log", vec![x]),
                Expr::Float(std::f64::consts::LN_10),
            ),
        ),
        "pow" => Function {
            name: name.into(),
            params: vec!["x".into(), "y".into()],
            param_floats: vec![true, true],
            body: Stmt::Return(math_call(
                "exp",
                vec![float_binary(
                    BinaryOp::Mul,
                    Expr::Variable("y".into()),
                    math_call("log", vec![x]),
                )],
            )),
        },
        "sqrt" => sqrt_function(),
        "floor" => unary_math(
            name,
            Expr::IntToFloat(Box::new(Expr::FloatToInt(Box::new(x)))),
        ),
        "ceil" => {
            let truncated = Expr::IntToFloat(Box::new(Expr::FloatToInt(Box::new(x.clone()))));
            unary_math(
                name,
                Expr::Conditional(
                    Box::new(float_binary(BinaryOp::Gt, x, truncated.clone())),
                    Box::new(float_binary(
                        BinaryOp::Add,
                        truncated.clone(),
                        Expr::Float(1.0),
                    )),
                    Box::new(truncated),
                ),
            )
        }
        "round" => unary_math(
            name,
            Expr::IntToFloat(Box::new(Expr::FloatToInt(Box::new(float_binary(
                BinaryOp::Add,
                x,
                Expr::Float(0.5),
            ))))),
        ),
        _ => unreachable!(),
    }
}

fn log_function() -> Function {
    let x = Expr::Variable("y".into());
    let exponent = Expr::Variable("exponent".into());
    let z = float_binary(
        BinaryOp::Div,
        float_binary(BinaryOp::Sub, x.clone(), Expr::Float(1.0)),
        float_binary(BinaryOp::Add, x.clone(), Expr::Float(1.0)),
    );
    let z2 = float_binary(BinaryOp::Mul, z.clone(), z.clone());
    let series = polynomial(
        z2,
        &[
            1.0,
            1.0 / 3.0,
            1.0 / 5.0,
            1.0 / 7.0,
            1.0 / 9.0,
            1.0 / 11.0,
            1.0 / 13.0,
        ],
    );
    let logarithm = float_binary(
        BinaryOp::Add,
        float_binary(
            BinaryOp::Mul,
            Expr::Float(2.0),
            float_binary(BinaryOp::Mul, z, series),
        ),
        float_binary(
            BinaryOp::Mul,
            exponent.clone(),
            Expr::Float(std::f64::consts::LN_2),
        ),
    );
    Function {
        name: "log".into(),
        params: vec!["x".into()],
        param_floats: vec![true],
        body: Stmt::Block(vec![
            Stmt::Declare("y".into(), 1, Some(Expr::Variable("x".into()))),
            Stmt::Declare("exponent".into(), 1, Some(Expr::Float(0.0))),
            Stmt::While(
                float_binary(BinaryOp::Lt, x.clone(), Expr::Float(0.75)),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Assign(
                        "y".into(),
                        Box::new(float_binary(BinaryOp::Mul, x.clone(), Expr::Float(2.0))),
                    )),
                    Stmt::Expr(Expr::Assign(
                        "exponent".into(),
                        Box::new(float_binary(
                            BinaryOp::Sub,
                            exponent.clone(),
                            Expr::Float(1.0),
                        )),
                    )),
                ])),
            ),
            Stmt::While(
                float_binary(BinaryOp::Gt, x.clone(), Expr::Float(1.5)),
                Box::new(Stmt::Block(vec![
                    Stmt::Expr(Expr::Assign(
                        "y".into(),
                        Box::new(float_binary(BinaryOp::Div, x, Expr::Float(2.0))),
                    )),
                    Stmt::Expr(Expr::Assign(
                        "exponent".into(),
                        Box::new(float_binary(BinaryOp::Add, exponent, Expr::Float(1.0))),
                    )),
                ])),
            ),
            Stmt::Return(logarithm),
        ]),
    }
}

fn sqrt_function() -> Function {
    let x = Expr::Variable("x".into());
    let y = Expr::Variable("y".into());
    let mut statements = vec![Stmt::Declare("y".into(), 1, Some(x.clone()))];
    for _ in 0..8 {
        statements.push(Stmt::Expr(Expr::Assign(
            "y".into(),
            Box::new(float_binary(
                BinaryOp::Mul,
                Expr::Float(0.5),
                float_binary(
                    BinaryOp::Add,
                    y.clone(),
                    float_binary(BinaryOp::Div, x.clone(), y.clone()),
                ),
            )),
        )));
    }
    statements.push(Stmt::Return(y));
    Function {
        name: "sqrt".into(),
        params: vec!["x".into()],
        param_floats: vec![true],
        body: Stmt::Block(statements),
    }
}
