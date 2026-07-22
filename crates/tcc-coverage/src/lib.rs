//! Safe implementation of the coverage-section consumer in `lib/tcov.c`.

use std::{
    collections::BTreeMap,
    fmt::{self, Write as _},
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Truncated { offset: usize, needed: usize },
    InvalidUtf8 { offset: usize },
    InvalidReportOffset(usize),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Truncated { offset, needed } => {
                write!(
                    f,
                    "truncated coverage section at byte {offset} (need {needed} bytes)"
                )
            }
            Self::InvalidUtf8 { offset } => write!(f, "non-UTF-8 string at byte {offset}"),
            Self::InvalidReportOffset(offset) => {
                write!(
                    f,
                    "coverage report path offset {offset} is outside the section"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    pub first: u32,
    pub last: u32,
    pub count: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Function {
    pub name: String,
    pub first_line: u32,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceFile {
    pub path: String,
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Coverage {
    pub report_path: PathBuf,
    pub files: Vec<SourceFile>,
}

fn take(bytes: &[u8], offset: usize, size: usize) -> Result<&[u8], Error> {
    bytes
        .get(offset..offset.saturating_add(size))
        .ok_or(Error::Truncated {
            offset,
            needed: size,
        })
}

fn little_endian(bytes: &[u8], offset: usize, size: usize) -> Result<u64, Error> {
    let value = take(bytes, offset, size)?;
    Ok(value
        .iter()
        .rev()
        .fold(0_u64, |result, byte| (result << 8) | u64::from(*byte)))
}

fn c_string(bytes: &[u8], offset: &mut usize) -> Result<String, Error> {
    let tail = bytes.get(*offset..).ok_or(Error::Truncated {
        offset: *offset,
        needed: 1,
    })?;
    let length = tail
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(Error::Truncated {
            offset: *offset,
            needed: 1,
        })?;
    let start = *offset;
    let text = std::str::from_utf8(&tail[..length])
        .map_err(|_| Error::InvalidUtf8 { offset: start })?
        .to_owned();
    *offset += length + 1;
    Ok(text)
}

/// Parse the binary layout documented in `lib/tcov.c`.
pub fn parse(bytes: &[u8]) -> Result<Coverage, Error> {
    let report_offset = little_endian(bytes, 0, 4)? as usize;
    if report_offset >= bytes.len() {
        return Err(Error::InvalidReportOffset(report_offset));
    }
    let mut report_cursor = report_offset;
    let report_path = PathBuf::from(c_string(bytes, &mut report_cursor)?);
    let mut cursor = 4;
    let mut files: Vec<SourceFile> = Vec::new();

    loop {
        let filename = c_string(bytes, &mut cursor)?;
        if filename.is_empty() {
            break;
        }
        let file_index = files
            .iter()
            .position(|file| file.path == filename)
            .unwrap_or_else(|| {
                files.push(SourceFile {
                    path: filename.clone(),
                    functions: Vec::new(),
                });
                files.len() - 1
            });

        loop {
            let function_name = c_string(bytes, &mut cursor)?;
            if function_name.is_empty() {
                break;
            }
            cursor = (cursor + 7) & !7;
            let first_line = little_endian(bytes, cursor, 8)? as u32;
            cursor += 8;
            let function_index = files[file_index]
                .functions
                .iter()
                .position(|function| function.name == function_name)
                .unwrap_or_else(|| {
                    files[file_index].functions.push(Function {
                        name: function_name.clone(),
                        first_line,
                        lines: Vec::new(),
                    });
                    files[file_index].functions.len() - 1
                });
            loop {
                let packed = little_endian(bytes, cursor, 8)?;
                if packed & 0xff != 0xff {
                    cursor += 1;
                    break;
                }
                let count = little_endian(bytes, cursor + 8, 8)?;
                files[file_index].functions[function_index]
                    .lines
                    .push(Line {
                        first: ((packed >> 8) & 0x0fff_ffff) as u32,
                        last: (packed >> 36) as u32,
                        count,
                    });
                cursor += 16;
            }
        }
    }

    for file in &mut files {
        file.functions.sort_by_key(|function| function.first_line);
        for function in &mut file.functions {
            function
                .lines
                .sort_by_key(|line| (line.first, std::cmp::Reverse(line.count)));
        }
    }
    Ok(Coverage { report_path, files })
}

fn old_counts(report: &str) -> BTreeMap<(String, u32), (u64, bool)> {
    let mut result = BTreeMap::new();
    let mut file = String::new();
    for line in report.lines() {
        if let Some(rest) = line.split("0:File:").nth(1) {
            file = rest.split(" Functions:").next().unwrap_or(rest).to_owned();
            continue;
        }
        let mut fields = line.splitn(3, ':');
        let count = fields.next().unwrap_or("").trim();
        let number = fields.next().unwrap_or("").trim().parse::<u32>();
        let Ok(number) = number else { continue };
        let starred = count.ends_with('*');
        let digits = count.trim_end_matches('*').trim();
        if let Ok(value) = digits.parse::<u64>() {
            result.insert((file.clone(), number), (value, starred));
        }
    }
    result
}

fn percentage(hit: usize, total: usize) -> f64 {
    100.0 * hit as f64 / total.max(1) as f64
}

fn source_lines(path: &Path) -> io::Result<Vec<String>> {
    let source = fs::read_to_string(path)?;
    Ok(source.split_inclusive('\n').map(str::to_owned).collect())
}

/// Render the same textual report format as `__store_test_coverage`.
pub fn render(coverage: &Coverage, previous: Option<&str>) -> String {
    let previous_runs = previous
        .and_then(|text| text.lines().next())
        .and_then(|line| line.rsplit(':').next())
        .and_then(|runs| runs.parse::<u32>().ok())
        .unwrap_or(0);
    let prior = previous.map(old_counts).unwrap_or_default();
    let mut files = coverage.files.clone();
    for file in &mut files {
        for function in &mut file.functions {
            for line in &mut function.lines {
                if let Some((old, starred)) = prior.get(&(file.path.clone(), line.first)) {
                    if !starred {
                        line.count = line.count.saturating_add(*old);
                    }
                }
            }
        }
    }

    let function_count = files.iter().map(|file| file.functions.len()).sum::<usize>();
    let blocks = files
        .iter()
        .flat_map(|file| &file.functions)
        .flat_map(|function| &function.lines);
    let (block_count, blocks_run) = blocks.fold((0, 0), |(all, hit), line| {
        (all + 1, hit + usize::from(line.count != 0))
    });
    let mut output = format!(
        "        -:    0:Runs:{}\n        -:    0:All:{} Files:{} Functions:{} {:.2}%\n",
        previous_runs + 1,
        coverage.report_path.display(),
        files.len(),
        function_count,
        percentage(blocks_run, block_count)
    );

    for file in &files {
        let Ok(source) = source_lines(Path::new(&file.path)) else {
            continue;
        };
        let file_blocks = file.functions.iter().flat_map(|function| &function.lines);
        let (count, hit) = file_blocks.fold((0, 0), |(all, hit), line| {
            (all + 1, hit + usize::from(line.count != 0))
        });
        let _ = writeln!(
            output,
            "        -:    0:File:{} Functions:{} {:.2}%",
            file.path,
            file.functions.len(),
            percentage(hit, count)
        );
        let mut current = 1_u32;
        for function in &file.functions {
            while current < function.first_line && (current as usize) <= source.len() {
                let _ = write!(
                    output,
                    "        -:{current:5}:{}",
                    source[current as usize - 1]
                );
                current += 1;
            }
            let hit = function.lines.iter().filter(|line| line.count != 0).count();
            let _ = writeln!(
                output,
                "        -:    0:Function:{} {:.2}%",
                function.name,
                percentage(hit, function.lines.len())
            );
            let mut index = 0;
            while index < function.lines.len() {
                let first = function.lines[index].first;
                let mut last = function.lines[index].last;
                let mut count = function.lines[index].count;
                let mut has_zero = false;
                let mut same_line = first == last;
                index += 1;
                while index < function.lines.len() && function.lines[index].first == first {
                    let next = &function.lines[index];
                    if next.count == 0 {
                        has_zero = true;
                    } else {
                        count = count.max(next.count);
                    }
                    last = next.last;
                    same_line = next.first == next.last;
                    index += 1;
                }
                if same_line {
                    last += 1;
                }
                while current < first && (current as usize) <= source.len() {
                    let _ = write!(
                        output,
                        "        -:{current:5}:{}",
                        source[current as usize - 1]
                    );
                    current += 1;
                }
                while current < last && (current as usize) <= source.len() {
                    let marker = if count == 0 {
                        "    #####".to_owned()
                    } else if has_zero {
                        format!("{count:8}*")
                    } else {
                        format!("{count:9}")
                    };
                    let _ = write!(
                        output,
                        "{marker}:{current:5}:{}",
                        source[current as usize - 1]
                    );
                    current += 1;
                }
            }
        }
        while (current as usize) <= source.len() {
            let _ = write!(
                output,
                "        -:{current:5}:{}",
                source[current as usize - 1]
            );
            current += 1;
        }
    }
    output
}

/// Parse a section and update the report path embedded in it.
pub fn update_report(bytes: &[u8]) -> Result<PathBuf, Error> {
    let coverage = parse(bytes)?;
    let previous = match fs::read_to_string(&coverage.report_path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(Error::Io(error)),
    };
    let report = render(&coverage, previous.as_deref());
    fs::write(&coverage.report_path, report)?;
    Ok(coverage.report_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(source: &Path, report: &Path) -> Vec<u8> {
        let mut bytes = vec![0, 0, 0, 0];
        bytes.extend(source.to_string_lossy().as_bytes());
        bytes.push(0);
        bytes.extend(b"main\0");
        while bytes.len() % 8 != 0 {
            bytes.push(0);
        }
        bytes.extend(2_u64.to_le_bytes());
        let packed = (2_u64 << 36) | (2_u64 << 8) | 0xff;
        bytes.extend(packed.to_le_bytes());
        bytes.extend(3_u64.to_le_bytes());
        bytes.push(0);
        bytes.push(0);
        bytes.push(0);
        let report_offset = bytes.len() as u32;
        bytes.extend(report.to_string_lossy().as_bytes());
        bytes.push(0);
        bytes[..4].copy_from_slice(&report_offset.to_le_bytes());
        bytes
    }

    #[test]
    fn parses_sorts_and_renders_binary_coverage() {
        let directory = std::env::temp_dir().join(format!("tcov-rust-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("sample.c");
        let report = directory.join("sample.tcov");
        fs::write(&source, "int main(void) {\n  return 0;\n}\n").unwrap();
        let bytes = fixture(&source, &report);
        let parsed = parse(&bytes).unwrap();
        assert_eq!(parsed.files[0].functions[0].lines[0].count, 3);
        let text = render(&parsed, None);
        assert!(text.contains("0:Runs:1\n"));
        assert!(text.contains("0:Function:main 100.00%\n"));
        assert!(text.contains("        3:    2:  return 0;\n"));
    }

    #[test]
    fn rejects_truncated_sections() {
        assert!(matches!(
            parse(&[4, 0, 0, 0]),
            Err(Error::InvalidReportOffset(4))
        ));
    }

    #[test]
    fn merges_previous_counts() {
        let directory = std::env::temp_dir().join(format!("tcov-merge-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("sample.c");
        let report = directory.join("sample.tcov");
        fs::write(&source, "a\nb\n").unwrap();
        let parsed = parse(&fixture(&source, &report)).unwrap();
        let old = format!(
            "        -:    0:Runs:2\n        -:    0:File:{} Functions:1 100.00%\n        4:    2:b\n",
            source.display()
        );
        let rendered = render(&parsed, Some(&old));
        assert!(rendered.contains("0:Runs:3\n"));
        assert!(rendered.contains("        7:    2:b\n"));
    }
}
