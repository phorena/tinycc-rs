use crate::Error;

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    pub offset: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Ident(String),
    Number(i64),
    LongNumber(i64),
    UnsignedNumber(i64, bool),
    FloatNumber(f64, bool),
    StringLiteral(String),
    Character(i64),
    Int,
    CharType,
    Short,
    Long,
    Signed,
    Unsigned,
    Sizeof,
    Struct,
    Union,
    Extern,
    Static,
    Typedef,
    Typeof,
    Const,
    Volatile,
    Restrict,
    Enum,
    Goto,
    Float,
    Double,
    Void,
    Return,
    If,
    Else,
    While,
    For,
    Break,
    Continue,
    Do,
    Switch,
    Case,
    Default,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Comma,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Assign,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Question,
    Colon,
    Dot,
    Arrow,
    ShiftLeft,
    ShiftRight,
    PlusPlus,
    MinusMinus,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    PercentAssign,
    AmpAssign,
    PipeAssign,
    CaretAssign,
    ShiftLeftAssign,
    ShiftRightAssign,
    OrOr,
    Bang,
    Eof,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Error> {
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !bytes[i..].starts_with(b"*/") {
                i += 1;
            }
            if i + 1 == bytes.len() {
                return Err(Error::Syntax {
                    offset: start,
                    message: "unterminated comment".into(),
                });
            }
            i += 2;
            continue;
        }
        let start = i;
        let wide = bytes[i] == b'L' && matches!(bytes.get(i + 1), Some(b'"' | b'\''));
        if wide {
            i += 1;
        }
        if bytes[i].is_ascii_alphabetic() || matches!(bytes[i], b'_' | b'$') || bytes[i] >= 0x80 {
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric()
                    || matches!(bytes[i], b'_' | b'$')
                    || bytes[i] >= 0x80)
            {
                i += 1;
            }
            let word = &source[start..i];
            let kind = match word {
                "int" => Kind::Int,
                "char" => Kind::CharType,
                "short" => Kind::Short,
                "long" => Kind::Long,
                "signed" => Kind::Signed,
                "unsigned" => Kind::Unsigned,
                "sizeof" => Kind::Sizeof,
                "struct" => Kind::Struct,
                "union" => Kind::Union,
                "extern" => Kind::Extern,
                "static" => Kind::Static,
                "typedef" => Kind::Typedef,
                "typeof" | "__typeof" | "__typeof__" => Kind::Typeof,
                "const" => Kind::Const,
                "volatile" => Kind::Volatile,
                "restrict" | "__restrict" | "__restrict__" => Kind::Restrict,
                "enum" => Kind::Enum,
                "goto" => Kind::Goto,
                "float" => Kind::Float,
                "double" => Kind::Double,
                "void" => Kind::Void,
                "return" => Kind::Return,
                "if" => Kind::If,
                "else" => Kind::Else,
                "while" => Kind::While,
                "for" => Kind::For,
                "break" => Kind::Break,
                "continue" => Kind::Continue,
                "do" => Kind::Do,
                "switch" => Kind::Switch,
                "case" => Kind::Case,
                "default" => Kind::Default,
                _ => Kind::Ident(word.into()),
            };
            out.push(Token {
                kind,
                offset: start,
            });
            continue;
        }
        if bytes[i].is_ascii_digit()
            || (bytes[i] == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let prefixed_radix =
                if bytes[start..].starts_with(b"0x") || bytes[start..].starts_with(b"0X") {
                    Some(16_u32)
                } else if bytes[start..].starts_with(b"0b") || bytes[start..].starts_with(b"0B") {
                    Some(2_u32)
                } else {
                    None
                };
            if let Some(radix) = prefixed_radix {
                let mut end = start + 2;
                let mut saw_digit = false;
                while end < bytes.len()
                    && ((radix == 16 && bytes[end].is_ascii_hexdigit())
                        || (radix == 2 && matches!(bytes[end], b'0' | b'1'))
                        || bytes[end] == b'.')
                {
                    saw_digit |= bytes[end] != b'.';
                    end += 1;
                }
                if saw_digit && matches!(bytes.get(end), Some(b'p' | b'P')) {
                    end += 1;
                    if matches!(bytes.get(end), Some(b'+' | b'-')) {
                        end += 1;
                    }
                    let exponent_start = end;
                    while end < bytes.len() && bytes[end].is_ascii_digit() {
                        end += 1;
                    }
                    if end == exponent_start {
                        return Err(Error::Syntax {
                            offset: start,
                            message: "hexadecimal float exponent has no digits".into(),
                        });
                    }
                    let value = parse_radix_float(&source[start..end], radix).ok_or_else(|| {
                        Error::Syntax {
                            offset: start,
                            message: "invalid hexadecimal floating-point literal".into(),
                        }
                    })?;
                    i = end;
                    let single = matches!(bytes.get(i), Some(b'f' | b'F'));
                    if matches!(bytes.get(i), Some(b'f' | b'F' | b'l' | b'L')) {
                        i += 1;
                    }
                    out.push(Token {
                        kind: Kind::FloatNumber(value, single),
                        offset: start,
                    });
                    continue;
                }
            }
            let mut decimal_end = i;
            while decimal_end < bytes.len() && bytes[decimal_end].is_ascii_digit() {
                decimal_end += 1;
            }
            if bytes.get(decimal_end) == Some(&b'.')
                || matches!(bytes.get(decimal_end), Some(b'e' | b'E'))
            {
                decimal_end += usize::from(bytes.get(decimal_end) == Some(&b'.'));
                while decimal_end < bytes.len() && bytes[decimal_end].is_ascii_digit() {
                    decimal_end += 1;
                }
                if matches!(bytes.get(decimal_end), Some(b'e' | b'E')) {
                    decimal_end += 1;
                    if matches!(bytes.get(decimal_end), Some(b'+' | b'-')) {
                        decimal_end += 1;
                    }
                    while decimal_end < bytes.len() && bytes[decimal_end].is_ascii_digit() {
                        decimal_end += 1;
                    }
                }
                let value =
                    source[start..decimal_end]
                        .parse::<f64>()
                        .map_err(|_| Error::Syntax {
                            offset: start,
                            message: "invalid floating-point literal".into(),
                        })?;
                i = decimal_end;
                let single = matches!(bytes.get(i), Some(b'f' | b'F'));
                if matches!(bytes.get(i), Some(b'f' | b'F' | b'l' | b'L')) {
                    i += 1;
                }
                out.push(Token {
                    kind: Kind::FloatNumber(value, single),
                    offset: start,
                });
                continue;
            }
            let (radix, digits_start) = if bytes[i] == b'0'
                && bytes.get(i + 1).is_some_and(|v| *v == b'x' || *v == b'X')
            {
                i += 2;
                (16, i)
            } else if bytes[i] == b'0' && bytes.get(i + 1).is_some_and(|v| *v == b'b' || *v == b'B')
            {
                i += 2;
                (2, i)
            } else if bytes[i] == b'0' {
                i += 1;
                (8, start)
            } else {
                (10, start)
            };
            while i < bytes.len()
                && bytes[i].is_ascii_alphanumeric()
                && match radix {
                    2 => matches!(bytes[i], b'0' | b'1'),
                    8 => bytes[i].is_ascii_digit() && bytes[i] < b'8',
                    10 => bytes[i].is_ascii_digit(),
                    _ => bytes[i].is_ascii_hexdigit(),
                }
            {
                i += 1;
            }
            if i == digits_start {
                return Err(Error::Syntax {
                    offset: start,
                    message: "integer literal has no digits".into(),
                });
            }
            let digit_end = i;
            let mut long_suffix = false;
            let mut unsigned_suffix = false;
            while i < bytes.len() && matches!(bytes[i], b'u' | b'U' | b'l' | b'L') {
                long_suffix |= matches!(bytes[i], b'l' | b'L');
                unsigned_suffix |= matches!(bytes[i], b'u' | b'U');
                i += 1;
            }
            let number =
                u64::from_str_radix(&source[digits_start..digit_end], radix).map_err(|_| {
                    Error::Syntax {
                        offset: start,
                        message: "integer literal overflow".into(),
                    }
                })? as i64;
            out.push(Token {
                kind: if unsigned_suffix {
                    Kind::UnsignedNumber(number, long_suffix)
                } else if long_suffix {
                    Kind::LongNumber(number)
                } else {
                    Kind::Number(number)
                },
                offset: start,
            });
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            let mut value = String::new();
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' {
                    i += 1;
                    if matches!(bytes.get(i), Some(b'u' | b'U')) {
                        value.push(parse_universal_character(bytes, &mut i, start)?);
                        continue;
                    }
                    let escaped = parse_escape(bytes, &mut i, start)?;
                    value.push(char::from_u32(escaped).ok_or_else(|| Error::Syntax {
                        offset: start,
                        message: "invalid escaped character value".into(),
                    })?);
                    continue;
                } else if bytes[i] >= 0x80 {
                    let character = source[i..].chars().next().expect("valid UTF-8 source");
                    value.push(character);
                    i += character.len_utf8();
                    continue;
                } else {
                    value.push(bytes[i] as char);
                }
                i += 1;
            }
            if i >= bytes.len() {
                return Err(Error::Syntax {
                    offset: start,
                    message: "unterminated string literal".into(),
                });
            }
            i += 1;
            out.push(Token {
                kind: Kind::StringLiteral(value),
                offset: start,
            });
            continue;
        }
        if bytes[i] == b'\'' {
            i += 1;
            if i >= bytes.len() {
                return Err(Error::Syntax {
                    offset: start,
                    message: "unterminated character literal".into(),
                });
            }
            let value = if bytes[i] == b'\\' {
                i += 1;
                parse_escape(bytes, &mut i, start)?
            } else {
                let value = u32::from(bytes[i]);
                i += 1;
                value
            };
            if bytes.get(i) != Some(&b'\'') {
                return Err(Error::Syntax {
                    offset: start,
                    message: "invalid character literal".into(),
                });
            }
            i += 1;
            out.push(Token {
                kind: Kind::Character(i64::from(if wide { value } else { value as u8 as u32 })),
                offset: start,
            });
            continue;
        }
        let (kind, size) = if bytes[start..].starts_with(b"<<=") {
            (Kind::ShiftLeftAssign, 3)
        } else if bytes[start..].starts_with(b">>=") {
            (Kind::ShiftRightAssign, 3)
        } else if bytes[start..].starts_with(b"==") {
            (Kind::Eq, 2)
        } else if bytes[start..].starts_with(b"!=") {
            (Kind::Ne, 2)
        } else if bytes[start..].starts_with(b"<=") {
            (Kind::Le, 2)
        } else if bytes[start..].starts_with(b">=") {
            (Kind::Ge, 2)
        } else if bytes[start..].starts_with(b"&&") {
            (Kind::AndAnd, 2)
        } else if bytes[start..].starts_with(b"||") {
            (Kind::OrOr, 2)
        } else if bytes[start..].starts_with(b"<<") {
            (Kind::ShiftLeft, 2)
        } else if bytes[start..].starts_with(b">>") {
            (Kind::ShiftRight, 2)
        } else if bytes[start..].starts_with(b"++") {
            (Kind::PlusPlus, 2)
        } else if bytes[start..].starts_with(b"--") {
            (Kind::MinusMinus, 2)
        } else if bytes[start..].starts_with(b"->") {
            (Kind::Arrow, 2)
        } else if bytes[start..].starts_with(b"+=") {
            (Kind::PlusAssign, 2)
        } else if bytes[start..].starts_with(b"-=") {
            (Kind::MinusAssign, 2)
        } else if bytes[start..].starts_with(b"*=") {
            (Kind::StarAssign, 2)
        } else if bytes[start..].starts_with(b"/=") {
            (Kind::SlashAssign, 2)
        } else if bytes[start..].starts_with(b"%=") {
            (Kind::PercentAssign, 2)
        } else if bytes[start..].starts_with(b"&=") {
            (Kind::AmpAssign, 2)
        } else if bytes[start..].starts_with(b"|=") {
            (Kind::PipeAssign, 2)
        } else if bytes[start..].starts_with(b"^=") {
            (Kind::CaretAssign, 2)
        } else {
            (
                match bytes[i] {
                    b'(' => Kind::LParen,
                    b')' => Kind::RParen,
                    b'{' => Kind::LBrace,
                    b'}' => Kind::RBrace,
                    b'[' => Kind::LBracket,
                    b']' => Kind::RBracket,
                    b';' => Kind::Semicolon,
                    b',' => Kind::Comma,
                    b'+' => Kind::Plus,
                    b'-' => Kind::Minus,
                    b'*' => Kind::Star,
                    b'/' => Kind::Slash,
                    b'%' => Kind::Percent,
                    b'=' => Kind::Assign,
                    b'<' => Kind::Lt,
                    b'>' => Kind::Gt,
                    b'!' => Kind::Bang,
                    b'&' => Kind::Amp,
                    b'|' => Kind::Pipe,
                    b'^' => Kind::Caret,
                    b'~' => Kind::Tilde,
                    b'?' => Kind::Question,
                    b':' => Kind::Colon,
                    b'.' => Kind::Dot,
                    _ => {
                        return Err(Error::Syntax {
                            offset: i,
                            message: "invalid character".into(),
                        });
                    }
                },
                1,
            )
        };
        out.push(Token {
            kind,
            offset: start,
        });
        i += size;
    }
    out.push(Token {
        kind: Kind::Eof,
        offset: source.len(),
    });
    Ok(out)
}

fn parse_radix_float(value: &str, radix: u32) -> Option<f64> {
    let body = value.get(2..)?;
    let exponent_at = body.find(['p', 'P'])?;
    let (mantissa, exponent) = body.split_at(exponent_at);
    let exponent = exponent.get(1..)?.parse::<i32>().ok()?;
    let mut number = 0.0_f64;
    let mut fractional = false;
    let mut scale = 1.0_f64;
    for byte in mantissa.bytes() {
        if byte == b'.' {
            if fractional {
                return None;
            }
            fractional = true;
            continue;
        }
        let digit = char::from(byte).to_digit(radix)? as f64;
        if fractional {
            scale /= f64::from(radix);
            number += digit * scale;
        } else {
            number = number * f64::from(radix) + digit;
        }
    }
    Some(number * 2.0_f64.powi(exponent))
}

fn parse_universal_character(bytes: &[u8], index: &mut usize, start: usize) -> Result<char, Error> {
    let digits = if bytes[*index] == b'u' { 4 } else { 8 };
    *index += 1;
    if *index + digits > bytes.len()
        || !bytes[*index..*index + digits]
            .iter()
            .all(u8::is_ascii_hexdigit)
    {
        return Err(Error::Syntax {
            offset: start,
            message: "invalid universal character name".into(),
        });
    }
    let mut value = 0_u32;
    for byte in &bytes[*index..*index + digits] {
        value = value * 16 + char::from(*byte).to_digit(16).expect("validated hex digit");
    }
    *index += digits;
    char::from_u32(value).ok_or_else(|| Error::Syntax {
        offset: start,
        message: "invalid universal character value".into(),
    })
}

fn parse_escape(bytes: &[u8], index: &mut usize, start: usize) -> Result<u32, Error> {
    if *index >= bytes.len() {
        return Err(Error::Syntax {
            offset: start,
            message: "unterminated escape".into(),
        });
    }
    if bytes[*index] == b'x' {
        *index += 1;
        let digit_start = *index;
        let mut value = 0_u32;
        while *index < bytes.len() && bytes[*index].is_ascii_hexdigit() {
            value = value * 16
                + u32::from(match bytes[*index] {
                    b'0'..=b'9' => bytes[*index] - b'0',
                    b'a'..=b'f' => bytes[*index] - b'a' + 10,
                    byte => byte - b'A' + 10,
                });
            *index += 1;
        }
        if *index == digit_start {
            return Err(Error::Syntax {
                offset: start,
                message: "hex escape has no digits".into(),
            });
        }
        return Ok(value);
    }
    if matches!(bytes[*index], b'0'..=b'7') {
        let mut value = 0_u32;
        let mut count = 0;
        while *index < bytes.len() && count < 3 && matches!(bytes[*index], b'0'..=b'7') {
            value = value * 8 + u32::from(bytes[*index] - b'0');
            *index += 1;
            count += 1;
        }
        return Ok(value);
    }
    let value = match bytes[*index] {
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'\\' => b'\\',
        b'\'' => b'\'',
        b'"' => b'"',
        other => other,
    };
    *index += 1;
    Ok(u32::from(value))
}
