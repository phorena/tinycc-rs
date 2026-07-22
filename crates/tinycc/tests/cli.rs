use std::{fs, process::Command};

/// Run a freshly compiled executable and return its exit code, retrying while
/// a concurrently forked test child still holds the writer's inherited file
/// descriptor (`ETXTBSY`).
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn exit_code(path: &std::path::Path) -> Option<i32> {
    let mut attempts = 0;
    loop {
        match Command::new(path).status() {
            Err(error)
                if error.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 40 =>
            {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            result => return result.unwrap().code(),
        }
    }
}

#[test]
fn compile_only_accepts_multiple_translation_units() {
    let directory =
        std::env::temp_dir().join(format!("tinycc-rs-cli-multi-c-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("first.c"), "int first(void) { return 1; }\n").unwrap();
    fs::write(
        directory.join("second.c"),
        "int second(void) { return 2; }\n",
    )
    .unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-c", "first.c", "second.c"])
        .status()
        .unwrap();
    assert!(status.success());
    for output in ["first.o", "second.o"] {
        assert!(
            fs::read(directory.join(output))
                .unwrap()
                .starts_with(b"\x7fELF")
        );
    }
    let invalid = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-c", "first.c", "second.c", "-o", "combined.o"])
        .status()
        .unwrap();
    assert!(!invalid.success());
    assert!(!directory.join("combined.o").exists());
    let _ = fs::remove_dir_all(directory);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn command_line_undefinitions_apply_in_argument_order() {
    use std::os::unix::fs::PermissionsExt;
    let directory =
        std::env::temp_dir().join(format!("tinycc-rs-cli-undef-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("builtin.c"),
        "#ifdef __TINYC__\nint main(void){return 1;}\n#else\nint main(void){return 42;}\n#endif\n",
    )
    .unwrap();
    let executable = directory.join("builtin");
    let status = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-U__TINYC__", "builtin.c", "-o", "builtin"])
        .status()
        .unwrap();
    assert!(status.success());
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(exit_code(&executable), Some(42));

    fs::write(
        directory.join("ordered.c"),
        "int main(void){return FLAG;}\n",
    )
    .unwrap();
    let ordered = directory.join("ordered");
    let status = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-UFLAG", "-DFLAG=37", "ordered.c", "-o", "ordered"])
        .status()
        .unwrap();
    assert!(status.success());
    fs::set_permissions(&ordered, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(exit_code(&ordered), Some(37));

    fs::write(
        directory.join("functions.c"),
        "int main(void){return TWICE(10)+FIRST(17,99)+GNU_FIRST(4,5,6);}\n",
    )
    .unwrap();
    let functions = directory.join("functions");
    let status = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args([
            "-DTWICE(value)=((value)*2)",
            "-DFIRST(head,...)=head",
            "-DGNU_FIRST(head,tail...)=head",
            "functions.c",
            "-o",
            "functions",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    fs::set_permissions(&functions, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(exit_code(&functions), Some(41));

    fs::write(
        directory.join("function-undef.c"),
        "#ifdef REMOVED\nint main(void){return 1;}\n#else\nint main(void){return 43;}\n#endif\n",
    )
    .unwrap();
    let function_undef = directory.join("function-undef");
    let status = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args([
            "-DREMOVED(value)=value",
            "-UREMOVED",
            "function-undef.c",
            "-o",
            "function-undef",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    fs::set_permissions(&function_undef, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(exit_code(&function_undef), Some(43));
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn standard_option_sets_the_tinycc_language_version() {
    let directory = std::env::temp_dir().join(format!("tinycc-rs-cli-std-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("version.c"), "__STDC_VERSION__\n").unwrap();
    let c11 = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-E", "-std=c11", "version.c"])
        .output()
        .unwrap();
    assert!(c11.status.success());
    assert_eq!(c11.stdout, b"201112L\n");
    let undefined = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-E", "-std=gnu11", "-U__STDC_VERSION__", "version.c"])
        .output()
        .unwrap();
    assert!(undefined.status.success());
    assert_eq!(undefined.stdout, b"__STDC_VERSION__\n");
    let fallback = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-E", "-std=c17", "version.c"])
        .output()
        .unwrap();
    assert!(fallback.status.success());
    assert_eq!(fallback.stdout, b"199901L\n");
    fs::write(
        directory.join("features.c"),
        "__STDC_NO_ATOMICS__ __STDC_NO_COMPLEX__ __STDC_NO_THREADS__ __STDC_UTF_16__ __STDC_UTF_32__ _REENTRANT\n",
    )
    .unwrap();
    let features = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args(["-E", "-std=c11", "-pthread", "features.c"])
        .output()
        .unwrap();
    assert!(features.status.success());
    assert_eq!(features.stdout, b"1 1 1 1 1 1\n");
    let overridden = Command::new(env!("CARGO_BIN_EXE_tinycc-rs"))
        .current_dir(&directory)
        .args([
            "-E",
            "-U__STDC_NO_ATOMICS__",
            "-U_REENTRANT",
            "-std=gnu11",
            "-pthread",
            "features.c",
        ])
        .output()
        .unwrap();
    assert!(overridden.status.success());
    assert!(
        String::from_utf8(overridden.stdout)
            .unwrap()
            .starts_with("__STDC_NO_ATOMICS__ 1 1 1 1 _REENTRANT")
    );
    let _ = fs::remove_dir_all(directory);
}
