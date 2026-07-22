use crate::{
    Error,
    codegen::{Image, Symbol},
};
use std::collections::BTreeSet;
use std::path::Path;
const BASE: u64 = 0x400000;
const PAGE: usize = 0x1000;
/// Upper bounds for sizes and alignments read from untrusted objects, so a
/// malformed file cannot drive `Vec::resize` into an allocation abort.
const MAX_LINK_IMAGE: usize = 1 << 30;
const MAX_LINK_ALIGNMENT: usize = 1 << 20;
fn put16(v: &mut [u8], o: usize, n: u16) {
    v[o..o + 2].copy_from_slice(&n.to_le_bytes());
}
fn put32(v: &mut [u8], o: usize, n: u32) {
    v[o..o + 4].copy_from_slice(&n.to_le_bytes());
}
fn put64(v: &mut [u8], o: usize, n: u64) {
    v[o..o + 8].copy_from_slice(&n.to_le_bytes());
}
fn get16(value: &[u8], offset: usize) -> Result<u16, Error> {
    value
        .get(offset..offset + 2)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u16::from_le_bytes)
        .ok_or_else(|| Error::Unsupported("truncated ELF object".into()))
}
fn get32(value: &[u8], offset: usize) -> Result<u32, Error> {
    value
        .get(offset..offset + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or_else(|| Error::Unsupported("truncated ELF object".into()))
}
fn get64(value: &[u8], offset: usize) -> Result<u64, Error> {
    value
        .get(offset..offset + 8)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u64::from_le_bytes)
        .ok_or_else(|| Error::Unsupported("truncated ELF object".into()))
}
fn string_at(strings: &[u8], offset: usize) -> Result<String, Error> {
    let tail = strings
        .get(offset..)
        .ok_or_else(|| Error::Unsupported("invalid ELF string offset".into()))?;
    let length = tail
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(tail.len());
    String::from_utf8(tail[..length].to_vec())
        .map_err(|_| Error::Unsupported("non-UTF-8 ELF symbol".into()))
}

struct ObjectSymbol {
    name: String,
    value: Option<usize>,
    function: bool,
    weak: bool,
    local: bool,
    absolute: bool,
    common: bool,
    size: usize,
}

struct ObjectRelocation {
    at: usize,
    kind: u32,
    symbol: usize,
    addend: i64,
}

struct ObjectUnit {
    image: Vec<u8>,
    symbols: Vec<ObjectSymbol>,
    relocations: Vec<ObjectRelocation>,
    preinit_arrays: Vec<(std::ops::Range<usize>, usize)>,
    init_arrays: Vec<(std::ops::Range<usize>, usize)>,
    fini_arrays: Vec<(std::ops::Range<usize>, usize)>,
}

fn parse_relocatable_object(object: &[u8]) -> Result<ObjectUnit, Error> {
    if object.get(..4) != Some(b"\x7fELF")
        || object.get(4) != Some(&2)
        || get16(object, 16)? != 1
        || get16(object, 18)? != 62
    {
        return Err(Error::Unsupported(
            "expected x86-64 ELF relocatable object".into(),
        ));
    }
    let section_headers = get64(object, 40)? as usize;
    let section_size = get16(object, 58)? as usize;
    let section_count = get16(object, 60)? as usize;
    let section = |index: usize| -> Result<usize, Error> {
        let offset = section_headers + index * section_size;
        object
            .get(offset..offset + section_size)
            .map(|_| offset)
            .ok_or_else(|| Error::Unsupported("truncated ELF section table".into()))
    };
    let section_data = |index: usize| -> Result<&[u8], Error> {
        let header = section(index)?;
        let offset = get64(object, header + 24)? as usize;
        let size = get64(object, header + 32)? as usize;
        object
            .get(offset..offset + size)
            .ok_or_else(|| Error::Unsupported("truncated ELF section".into()))
    };
    let section_names = section_data(get16(object, 62)? as usize)?;
    let mut section_bases = vec![None; section_count];
    let mut image = Vec::new();
    let mut symbol_index = None;
    let mut preinit_arrays = Vec::new();
    let mut init_arrays = Vec::new();
    let mut fini_arrays = Vec::new();
    for (index, section_base) in section_bases.iter_mut().enumerate().skip(1) {
        let header = section(index)?;
        let section_type = get32(object, header + 4)?;
        let flags = get64(object, header + 8)?;
        let section_name = string_at(section_names, get32(object, header)? as usize)?;
        if section_type == 2 {
            symbol_index = Some(index);
        }
        if flags & 2 != 0 && matches!(section_type, 1 | 8 | 14 | 15 | 16) {
            let alignment = usize::try_from(get64(object, header + 48)?)
                .unwrap_or(1)
                .clamp(1, MAX_LINK_ALIGNMENT);
            let base = align(image.len(), alignment);
            image.resize(base, 0);
            *section_base = Some(base);
            let size = get64(object, header + 32)? as usize;
            if section_type == 8 {
                // NOBITS sizes occupy no file bytes, so nothing bounds them;
                // cap them before handing an untrusted value to `resize`.
                if size > MAX_LINK_IMAGE {
                    return Err(Error::Unsupported("unreasonably large ELF section".into()));
                }
                image.resize(base + size, 0);
            } else {
                image.extend(section_data(index)?);
            }
            if section_type == 16 {
                preinit_arrays.push((
                    base..base + size,
                    lifecycle_priority(&section_name, ".preinit_array"),
                ));
            } else if section_type == 14 {
                init_arrays.push((
                    base..base + size,
                    lifecycle_priority(&section_name, ".init_array"),
                ));
            } else if section_type == 15 {
                fini_arrays.push((
                    base..base + size,
                    lifecycle_priority(&section_name, ".fini_array"),
                ));
            } else if section_type == 1 && legacy_lifecycle_section(&section_name, ".ctors") {
                init_arrays.push((
                    base..base + size,
                    legacy_lifecycle_priority(&section_name, ".ctors"),
                ));
            } else if section_type == 1 && legacy_lifecycle_section(&section_name, ".dtors") {
                fini_arrays.push((
                    base..base + size,
                    legacy_lifecycle_priority(&section_name, ".dtors"),
                ));
            }
        }
    }
    let symbol_index =
        symbol_index.ok_or_else(|| Error::Unsupported("ELF object has no .symtab".into()))?;
    let symbol_header = section(symbol_index)?;
    let strings = section_data(get32(object, symbol_header + 40)? as usize)?;
    let symbols_data = section_data(symbol_index)?;
    let mut symbols = Vec::new();
    for entry in symbols_data.chunks_exact(24) {
        let name = string_at(strings, get32(entry, 0)? as usize)?;
        let section_index = get16(entry, 6)?;
        let value = get64(entry, 8)? as usize;
        let absolute = section_index == 0xfff1;
        let common = section_index == 0xfff2;
        let size = get64(entry, 16)? as usize;
        let symbol_value = if absolute {
            Some(value)
        } else if common {
            if size > MAX_LINK_IMAGE {
                return Err(Error::Unsupported(
                    "unreasonably large common symbol".into(),
                ));
            }
            let base = align(image.len(), value.clamp(1, MAX_LINK_ALIGNMENT));
            image.resize(base + size, 0);
            Some(base)
        } else {
            section_bases
                .get(section_index as usize)
                .copied()
                .flatten()
                .map(|base| base + value)
        };
        symbols.push(ObjectSymbol {
            name,
            value: symbol_value,
            function: entry[4] & 0xf == 2,
            weak: entry[4] >> 4 == 2,
            local: entry[4] >> 4 == 0,
            absolute,
            common,
            size,
        });
    }
    let mut relocations = Vec::new();
    for index in 1..section_count {
        let header = section(index)?;
        let section_type = get32(object, header + 4)?;
        if !matches!(section_type, 4 | 9) {
            continue;
        }
        let target_section = get32(object, header + 44)? as usize;
        let Some(target_base) = section_bases.get(target_section).copied().flatten() else {
            continue;
        };
        let entry_size = if section_type == 4 { 24 } else { 16 };
        for entry in section_data(index)?.chunks_exact(entry_size) {
            let info = get64(entry, 8)?;
            let at = target_base + get64(entry, 0)? as usize;
            let kind = info as u32;
            relocations.push(ObjectRelocation {
                at,
                kind,
                symbol: (info >> 32) as usize,
                addend: if section_type == 4 {
                    get64(entry, 16)? as i64
                } else {
                    implicit_rel_addend(&image, at, kind)?
                },
            });
        }
    }
    Ok(ObjectUnit {
        image,
        symbols,
        relocations,
        preinit_arrays,
        init_arrays,
        fini_arrays,
    })
}

fn implicit_rel_addend(image: &[u8], at: usize, kind: u32) -> Result<i64, Error> {
    let error = || Error::Unsupported("ELF REL relocation offset".into());
    match kind {
        0 => Ok(0),
        1 | 24 | 33 => image
            .get(at..at + 8)
            .and_then(|bytes| bytes.try_into().ok())
            .map(i64::from_le_bytes)
            .ok_or_else(error),
        2 | 4 | 9 | 10 | 11 | 32 | 41 | 42 => image
            .get(at..at + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .map(i32::from_le_bytes)
            .map(i64::from)
            .ok_or_else(error),
        12 => image
            .get(at..at + 2)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u16::from_le_bytes)
            .map(i64::from)
            .ok_or_else(error),
        13 => image
            .get(at..at + 2)
            .and_then(|bytes| bytes.try_into().ok())
            .map(i16::from_le_bytes)
            .map(i64::from)
            .ok_or_else(error),
        14 => image.get(at).copied().map(i64::from).ok_or_else(error),
        15 => image
            .get(at)
            .copied()
            .map(|value| i64::from(value as i8))
            .ok_or_else(error),
        _ => Err(Error::Unsupported(format!(
            "ELF REL relocation type {kind}"
        ))),
    }
}

/// Extract ELF object members from a Unix `ar` archive.
pub fn archive_objects(archive: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    if archive.get(..8) != Some(b"!<arch>\n") {
        return Err(Error::Unsupported("invalid archive magic".into()));
    }
    let mut offset = 8_usize;
    let mut objects = Vec::new();
    while offset < archive.len() {
        let header = archive
            .get(offset..offset + 60)
            .ok_or_else(|| Error::Unsupported("truncated archive member header".into()))?;
        if &header[58..60] != b"`\n" {
            return Err(Error::Unsupported("invalid archive member header".into()));
        }
        let size = std::str::from_utf8(&header[48..58])
            .map_err(|_| Error::Unsupported("invalid archive member size".into()))?
            .trim()
            .parse::<usize>()
            .map_err(|_| Error::Unsupported("invalid archive member size".into()))?;
        let start = offset + 60;
        let member = archive
            .get(start..start + size)
            .ok_or_else(|| Error::Unsupported("truncated archive member".into()))?;
        let name = std::str::from_utf8(&header[..16])
            .map_err(|_| Error::Unsupported("invalid archive member name".into()))?
            .trim();
        let member = if let Some(length) = name.strip_prefix("#1/") {
            let length = length
                .parse::<usize>()
                .map_err(|_| Error::Unsupported("invalid BSD archive member name".into()))?;
            member
                .get(length..)
                .ok_or_else(|| Error::Unsupported("truncated BSD archive member name".into()))?
        } else {
            member
        };
        if member.starts_with(b"\x7fELF") {
            objects.push(member.to_vec());
        }
        offset = start + size + (size & 1);
    }
    Ok(objects)
}

/// Load object members from a regular or GNU thin archive.
pub fn archive_objects_from_path(path: &Path) -> Result<Vec<Vec<u8>>, Error> {
    let archive = std::fs::read(path)?;
    if !archive.starts_with(b"!<thin>\n") {
        return archive_objects(&archive);
    }
    let mut offset = 8_usize;
    let mut names = Vec::new();
    let mut objects = Vec::new();
    while offset < archive.len() {
        let header = archive
            .get(offset..offset + 60)
            .ok_or_else(|| Error::Unsupported("truncated thin archive header".into()))?;
        if &header[58..60] != b"`\n" {
            return Err(Error::Unsupported("invalid thin archive header".into()));
        }
        let size = std::str::from_utf8(&header[48..58])
            .map_err(|_| Error::Unsupported("invalid thin archive member size".into()))?
            .trim()
            .parse::<usize>()
            .map_err(|_| Error::Unsupported("invalid thin archive member size".into()))?;
        let raw_name = std::str::from_utf8(&header[..16])
            .map_err(|_| Error::Unsupported("invalid thin archive member name".into()))?
            .trim();
        let start = offset + 60;
        if matches!(raw_name, "/" | "/SYM64/") {
            offset = start + size + (size & 1);
            continue;
        }
        if raw_name == "//" {
            names = archive
                .get(start..start + size)
                .ok_or_else(|| Error::Unsupported("truncated thin archive name table".into()))?
                .to_vec();
            offset = start + size + (size & 1);
            continue;
        }
        let name = if let Some(index) = raw_name.strip_prefix('/') {
            let index = index
                .parse::<usize>()
                .map_err(|_| Error::Unsupported("invalid thin archive name offset".into()))?;
            let tail = names
                .get(index..)
                .ok_or_else(|| Error::Unsupported("thin archive name offset".into()))?;
            let end = tail
                .windows(2)
                .position(|bytes| bytes == b"/\n")
                .unwrap_or(tail.len());
            std::str::from_utf8(&tail[..end])
                .map_err(|_| Error::Unsupported("non-UTF-8 thin archive name".into()))?
        } else {
            raw_name.trim_end_matches('/')
        };
        let member_path = Path::new(name);
        let member_path = if member_path.is_absolute() {
            member_path.to_path_buf()
        } else {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(member_path)
        };
        let member = std::fs::read(member_path)?;
        if member.starts_with(b"\x7fELF") {
            objects.push(member);
        }
        offset = start;
    }
    Ok(objects)
}

/// Select archive members using traditional static-linker unresolved-symbol semantics.
#[cfg_attr(not(test), allow(dead_code))]
pub fn needed_archive_objects(
    linked_objects: &[Vec<u8>],
    archive: &[u8],
) -> Result<Vec<Vec<u8>>, Error> {
    let members = archive_objects(archive)?;
    needed_archive_members(linked_objects, members)
}

pub fn needed_archive_objects_from_path(
    linked_objects: &[Vec<u8>],
    path: &Path,
) -> Result<Vec<Vec<u8>>, Error> {
    needed_archive_members(linked_objects, archive_objects_from_path(path)?)
}

fn needed_archive_members(
    linked_objects: &[Vec<u8>],
    members: Vec<Vec<u8>>,
) -> Result<Vec<Vec<u8>>, Error> {
    let mut linked_units = linked_objects
        .iter()
        .map(|object| parse_relocatable_object(object))
        .collect::<Result<Vec<_>, _>>()?;
    let member_units = members
        .iter()
        .map(|object| parse_relocatable_object(object))
        .collect::<Result<Vec<_>, _>>()?;
    let mut selected = vec![false; members.len()];
    loop {
        let definitions = linked_units
            .iter()
            .flat_map(|unit| &unit.symbols)
            .filter(|symbol| symbol.value.is_some() && !symbol.local && !symbol.name.is_empty())
            .map(|symbol| symbol.name.as_str())
            .collect::<BTreeSet<_>>();
        let mut unresolved = BTreeSet::from(["main"]);
        for unit in &linked_units {
            for relocation in &unit.relocations {
                if let Some(symbol) = unit.symbols.get(relocation.symbol)
                    && symbol.value.is_none()
                    && !symbol.weak
                    && !symbol.name.is_empty()
                {
                    unresolved.insert(symbol.name.as_str());
                }
            }
        }
        unresolved.retain(|name| !definitions.contains(name));
        let Some(index) = member_units.iter().enumerate().find_map(|(index, unit)| {
            (!selected[index]
                && unit.symbols.iter().any(|symbol| {
                    symbol.value.is_some() && unresolved.contains(symbol.name.as_str())
                }))
            .then_some(index)
        }) else {
            break;
        };
        selected[index] = true;
        linked_units.push(parse_relocatable_object(&members[index])?);
    }
    Ok(members
        .into_iter()
        .zip(selected)
        .filter_map(|(member, selected)| selected.then_some(member))
        .collect())
}

/// Link one ELF64 relocatable object emitted by this crate into a Linux executable.
#[cfg_attr(not(test), allow(dead_code))]
pub fn link_relocatable_object(object: &[u8]) -> Result<Vec<u8>, Error> {
    link_relocatable_objects(&[object])
}

/// Link x86-64 ELF relocatable objects, resolving Rust-emitted absolute and PC-relative calls.
pub fn link_relocatable_objects(objects: &[&[u8]]) -> Result<Vec<u8>, Error> {
    if objects.is_empty() {
        return Err(Error::Unsupported("no ELF objects to link".into()));
    }
    let units = objects
        .iter()
        .map(|object| parse_relocatable_object(object))
        .collect::<Result<Vec<_>, _>>()?;
    let mut bases = Vec::with_capacity(units.len());
    let mut code = Vec::new();
    for unit in &units {
        let base = align(code.len(), 16);
        code.resize(base, 0);
        bases.push(base);
        code.extend(&unit.image);
    }
    let mut definitions = std::collections::BTreeMap::new();
    let mut image_symbols = Vec::new();
    for (unit, base) in units.iter().zip(&bases) {
        for symbol in &unit.symbols {
            if let Some(value) = symbol.value {
                let value = if symbol.absolute { value } else { base + value };
                if !symbol.local {
                    match definitions.entry(symbol.name.clone()) {
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            entry.insert((
                                value,
                                symbol.weak,
                                symbol.absolute,
                                symbol.common,
                                symbol.size,
                            ));
                        }
                        std::collections::btree_map::Entry::Occupied(mut entry) => {
                            let existing = *entry.get();
                            let existing_rank =
                                usize::from(!existing.1) * 2 + usize::from(!existing.3);
                            let new_rank =
                                usize::from(!symbol.weak) * 2 + usize::from(!symbol.common);
                            if new_rank > existing_rank
                                || (symbol.common && existing.3 && symbol.size > existing.4)
                            {
                                entry.insert((
                                    value,
                                    symbol.weak,
                                    symbol.absolute,
                                    symbol.common,
                                    symbol.size,
                                ));
                            } else if new_rank == existing_rank
                                && !symbol.weak
                                && !symbol.common
                                && !symbol.name.is_empty()
                            {
                                return Err(Error::Unsupported(format!(
                                    "multiple definition of {}",
                                    symbol.name
                                )));
                            }
                        }
                    }
                }
                if !symbol.name.is_empty() && !symbol.absolute {
                    image_symbols.push(Symbol {
                        name: symbol.name.clone(),
                        value,
                        function: symbol.function,
                        local: symbol.local,
                        weak: symbol.weak,
                        common: false,
                        size: 0,
                    });
                }
            }
        }
    }
    let main = definitions
        .get("main")
        .map(|definition| definition.0)
        .ok_or_else(|| Error::Unsupported("linked objects have no main function".into()))?;
    let mut preinitializers = Vec::new();
    for (unit, base) in units.iter().zip(&bases) {
        for relocation in &unit.relocations {
            if relocation.kind != 1
                || !unit
                    .preinit_arrays
                    .iter()
                    .any(|(range, _)| range.contains(&relocation.at))
            {
                continue;
            }
            let symbol = unit
                .symbols
                .get(relocation.symbol)
                .ok_or_else(|| Error::Unsupported("ELF preinitializer symbol index".into()))?;
            let target = (!symbol.local)
                .then(|| definitions.get(&symbol.name))
                .flatten()
                .map(|definition| definition.0)
                .or_else(|| {
                    symbol
                        .value
                        .map(|value| if symbol.absolute { value } else { base + value })
                })
                .ok_or_else(|| {
                    Error::Unsupported(format!("undefined preinitializer symbol {}", symbol.name))
                })?;
            let priority = unit
                .preinit_arrays
                .iter()
                .find(|(range, _)| range.contains(&relocation.at))
                .map_or(usize::MAX, |(_, priority)| *priority);
            preinitializers.push((
                priority,
                target.wrapping_add_signed(relocation.addend as isize),
            ));
        }
    }
    preinitializers.sort_by_key(|(priority, _)| *priority);
    let mut constructors = Vec::new();
    for (unit, base) in units.iter().zip(&bases) {
        for relocation in &unit.relocations {
            if relocation.kind != 1
                || !unit
                    .init_arrays
                    .iter()
                    .any(|(range, _)| range.contains(&relocation.at))
            {
                continue;
            }
            let symbol = unit
                .symbols
                .get(relocation.symbol)
                .ok_or_else(|| Error::Unsupported("ELF constructor symbol index".into()))?;
            let target = (!symbol.local)
                .then(|| definitions.get(&symbol.name))
                .flatten()
                .map(|definition| definition.0)
                .or_else(|| {
                    symbol
                        .value
                        .map(|value| if symbol.absolute { value } else { base + value })
                })
                .ok_or_else(|| {
                    Error::Unsupported(format!("undefined constructor symbol {}", symbol.name))
                })?;
            let priority = unit
                .init_arrays
                .iter()
                .find(|(range, _)| range.contains(&relocation.at))
                .map_or(usize::MAX, |(_, priority)| *priority);
            constructors.push((
                priority,
                target.wrapping_add_signed(relocation.addend as isize),
            ));
        }
    }
    constructors.sort_by_key(|(priority, _)| *priority);
    let mut destructors = Vec::new();
    for (unit, base) in units.iter().zip(&bases) {
        for relocation in &unit.relocations {
            if relocation.kind != 1
                || !unit
                    .fini_arrays
                    .iter()
                    .any(|(range, _)| range.contains(&relocation.at))
            {
                continue;
            }
            let symbol = unit
                .symbols
                .get(relocation.symbol)
                .ok_or_else(|| Error::Unsupported("ELF destructor symbol index".into()))?;
            let target = (!symbol.local)
                .then(|| definitions.get(&symbol.name))
                .flatten()
                .map(|definition| definition.0)
                .or_else(|| {
                    symbol
                        .value
                        .map(|value| if symbol.absolute { value } else { base + value })
                })
                .ok_or_else(|| {
                    Error::Unsupported(format!("undefined destructor symbol {}", symbol.name))
                })?;
            let priority = unit
                .fini_arrays
                .iter()
                .find(|(range, _)| range.contains(&relocation.at))
                .map_or(usize::MAX, |(_, priority)| *priority);
            destructors.push((
                priority,
                target.wrapping_add_signed(relocation.addend as isize),
            ));
        }
    }
    destructors.sort_by_key(|(priority, _)| *priority);
    let exit = definitions.get("exit").map(|definition| definition.0);
    let initializer_count = preinitializers.len() + constructors.len();
    let start_size = 34 + initializer_count * 18 + destructors.len() * 5;
    let mut absolute_relocations = Vec::new();
    for (unit, base) in units.iter().zip(&bases) {
        for relocation in &unit.relocations {
            if relocation.kind == 0 {
                continue;
            }
            let symbol = unit
                .symbols
                .get(relocation.symbol)
                .ok_or_else(|| Error::Unsupported("ELF relocation symbol index".into()))?;
            let target = (!symbol.local)
                .then(|| definitions.get(&symbol.name))
                .flatten()
                .map(|definition| (definition.0, definition.2))
                .or_else(|| {
                    symbol.value.map(|value| {
                        (
                            if symbol.absolute { value } else { base + value },
                            symbol.absolute,
                        )
                    })
                })
                .or_else(|| symbol.weak.then_some((0, true)));
            let target_size = if symbol.local {
                symbol.size
            } else {
                definitions
                    .get(&symbol.name)
                    .map_or(symbol.size, |definition| definition.4)
            };
            let at = base + relocation.at;
            let (target, target_absolute) = target
                .ok_or_else(|| Error::Unsupported(format!("undefined symbol {}", symbol.name)))?;
            match relocation.kind {
                1 if target_absolute => {
                    let value = target.wrapping_add_signed(relocation.addend as isize) as u64;
                    code.get_mut(at..at + 8)
                        .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                        .copy_from_slice(&value.to_le_bytes());
                }
                1 => {
                    // The write happens later in `executable`, so validate the
                    // untrusted offset here where we can still return an error.
                    if code.get(at..at + 8).is_none() {
                        return Err(Error::Unsupported("ELF relocation offset".into()));
                    }
                    absolute_relocations.push((at, target, relocation.addend));
                }
                2 | 4 | 9 | 41 | 42 => {
                    if matches!(relocation.kind, 9 | 41 | 42) {
                        let opcode = at.checked_sub(2).ok_or_else(|| {
                            Error::Unsupported("GOTPCREL relocation offset".into())
                        })?;
                        let instruction = code.get_mut(opcode).ok_or_else(|| {
                            Error::Unsupported("GOTPCREL relocation offset".into())
                        })?;
                        if *instruction != 0x8b {
                            return Err(Error::Unsupported(
                                "GOTPCREL relocation cannot be relaxed".into(),
                            ));
                        }
                        *instruction = 0x8d;
                    }
                    let place = if target_absolute {
                        BASE as i64 + PAGE as i64 + start_size as i64 + at as i64
                    } else {
                        at as i64
                    };
                    let value =
                        i32::try_from(target as i128 + relocation.addend as i128 - place as i128)
                            .map_err(|_| {
                            Error::Unsupported(format!(
                                "R_X86_64_{} relocation overflow",
                                match relocation.kind {
                                    2 => "PC32",
                                    4 => "PLT32",
                                    _ => "GOTPCREL",
                                }
                            ))
                        })?;
                    code.get_mut(at..at + 4)
                        .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                        .copy_from_slice(&value.to_le_bytes());
                }
                10 | 11 => {
                    let value = if target_absolute {
                        target as i64 + relocation.addend
                    } else {
                        BASE as i64
                            + PAGE as i64
                            + start_size as i64
                            + target as i64
                            + relocation.addend
                    };
                    let value = if relocation.kind == 10 {
                        u32::try_from(value).map_err(|_| {
                            Error::Unsupported("R_X86_64_32 relocation overflow".into())
                        })?
                    } else {
                        i32::try_from(value).map_err(|_| {
                            Error::Unsupported("R_X86_64_32S relocation overflow".into())
                        })? as u32
                    };
                    code.get_mut(at..at + 4)
                        .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                        .copy_from_slice(&value.to_le_bytes());
                }
                12 | 14 => {
                    let value = if target_absolute {
                        target as i128 + relocation.addend as i128
                    } else {
                        BASE as i128
                            + PAGE as i128
                            + start_size as i128
                            + target as i128
                            + relocation.addend as i128
                    };
                    if relocation.kind == 12 {
                        let value = u16::try_from(value)
                            .map_err(|_| Error::Unsupported("R_X86_64_16 overflow".into()))?;
                        code.get_mut(at..at + 2)
                            .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                            .copy_from_slice(&value.to_le_bytes());
                    } else {
                        let value = u8::try_from(value)
                            .map_err(|_| Error::Unsupported("R_X86_64_8 overflow".into()))?;
                        *code
                            .get_mut(at)
                            .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))? =
                            value;
                    }
                }
                13 | 15 => {
                    let place = if target_absolute {
                        BASE as i64 + PAGE as i64 + start_size as i64 + at as i64
                    } else {
                        at as i64
                    };
                    let value = target as i64 + relocation.addend - place;
                    if relocation.kind == 13 {
                        let value = i16::try_from(value)
                            .map_err(|_| Error::Unsupported("R_X86_64_PC16 overflow".into()))?;
                        code.get_mut(at..at + 2)
                            .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                            .copy_from_slice(&value.to_le_bytes());
                    } else {
                        let value = i8::try_from(value)
                            .map_err(|_| Error::Unsupported("R_X86_64_PC8 overflow".into()))?;
                        *code
                            .get_mut(at)
                            .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))? =
                            value as u8;
                    }
                }
                24 => {
                    let place = if target_absolute {
                        BASE as i64 + PAGE as i64 + start_size as i64 + at as i64
                    } else {
                        at as i64
                    };
                    let value = target as i64 + relocation.addend - place;
                    code.get_mut(at..at + 8)
                        .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                        .copy_from_slice(&value.to_le_bytes());
                }
                32 => {
                    let value = u32::try_from((target_size as i128) + (relocation.addend as i128))
                        .map_err(|_| Error::Unsupported("R_X86_64_SIZE32 overflow".into()))?;
                    code.get_mut(at..at + 4)
                        .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                        .copy_from_slice(&value.to_le_bytes());
                }
                33 => {
                    let value = (target_size as u64).wrapping_add_signed(relocation.addend);
                    code.get_mut(at..at + 8)
                        .ok_or_else(|| Error::Unsupported("ELF relocation offset".into()))?
                        .copy_from_slice(&value.to_le_bytes());
                }
                kind => {
                    return Err(Error::Unsupported(format!("ELF relocation type {kind}")));
                }
            }
        }
    }
    let mut executable_code = Vec::with_capacity(start_size + code.len());
    executable_code.extend([0x49, 0x89, 0xe5]); // mov %rsp, %r13
    for (_, target) in preinitializers {
        emit_start_arguments(&mut executable_code);
        executable_code.push(0xe8);
        let next = executable_code.len() + 4;
        let relative = (target + start_size) as i64 - next as i64;
        executable_code.extend((relative as i32).to_le_bytes());
    }
    for (_, target) in constructors {
        emit_start_arguments(&mut executable_code);
        executable_code.push(0xe8);
        let next = executable_code.len() + 4;
        let relative = (target + start_size) as i64 - next as i64;
        executable_code.extend((relative as i32).to_le_bytes());
    }
    emit_start_arguments(&mut executable_code);
    executable_code.push(0xe8);
    let next = executable_code.len() + 4;
    let relative = (main + start_size) as i64 - next as i64;
    executable_code.extend((relative as i32).to_le_bytes());
    executable_code.extend([0x41, 0x89, 0xc4]);
    for (_, target) in destructors.into_iter().rev() {
        executable_code.push(0xe8);
        let next = executable_code.len() + 4;
        let relative = (target + start_size) as i64 - next as i64;
        executable_code.extend((relative as i32).to_le_bytes());
    }
    executable_code.extend([0x44, 0x89, 0xe7]);
    if let Some(target) = exit {
        executable_code.push(0xe8);
        let next = executable_code.len() + 4;
        let relative = (target + start_size) as i64 - next as i64;
        executable_code.extend((relative as i32).to_le_bytes());
        executable_code.extend([0x0f, 0x0b]);
    } else {
        executable_code.extend([0xb8, 60, 0, 0, 0, 0x0f, 0x05]);
    }
    debug_assert_eq!(executable_code.len(), start_size);
    executable_code.extend(code);
    for symbol in &mut image_symbols {
        symbol.value += start_size;
    }
    for (at, target, _) in absolute_relocations.iter_mut() {
        *at += start_size;
        *target += start_size;
    }
    image_symbols.push(Symbol {
        name: "_start".into(),
        value: 0,
        function: true,
        local: false,
        weak: false,
        common: false,
        size: 0,
    });
    executable(&Image {
        code: executable_code,
        entry: 0,
        symbols: image_symbols,
        absolute_relocations,
        external_calls: Vec::new(),
        external_addresses: Vec::new(),
        external_data: Vec::new(),
    })
}

pub fn executable(image: &Image) -> Result<Vec<u8>, Error> {
    let mut out = vec![0; PAGE];
    out.extend(&image.code);
    for (at, target, addend) in &image.absolute_relocations {
        put64(
            &mut out,
            PAGE + *at,
            (BASE + PAGE as u64 + *target as u64).wrapping_add_signed(*addend),
        );
    }
    out[0..4].copy_from_slice(b"\x7fELF");
    out[4] = 2;
    out[5] = 1;
    out[6] = 1;
    put16(&mut out, 16, 2);
    put16(&mut out, 18, 62);
    put32(&mut out, 20, 1);
    put64(&mut out, 24, BASE + PAGE as u64 + image.entry as u64);
    put64(&mut out, 32, 64);
    put16(&mut out, 52, 64);
    put16(&mut out, 54, 56);
    put16(&mut out, 56, 2);
    let p = 64;
    put32(&mut out, p, 1);
    put32(&mut out, p + 4, 7); // temporary combined text/data segment: R|W|X
    put64(&mut out, p + 8, 0);
    put64(&mut out, p + 16, BASE);
    put64(&mut out, p + 24, BASE);
    let len = out.len() as u64;
    put64(&mut out, p + 32, len);
    put64(&mut out, p + 40, len);
    put64(&mut out, p + 48, PAGE as u64);
    let stack = p + 56;
    put32(&mut out, stack, 0x6474_e551); // PT_GNU_STACK
    put32(&mut out, stack + 4, 6); // PF_R | PF_W
    put64(&mut out, stack + 48, 16);
    Ok(out)
}

fn align(value: usize, alignment: usize) -> usize {
    value.div_ceil(alignment) * alignment
}

fn emit_start_arguments(code: &mut Vec<u8>) {
    code.extend([
        0x49, 0x8b, 0x7d, 0x00, 0x49, 0x8d, 0x75, 0x08, 0x48, 0x8d, 0x54, 0xfe, 0x08,
    ]);
}

fn lifecycle_priority(section: &str, prefix: &str) -> usize {
    section
        .strip_prefix(prefix)
        .and_then(|suffix| suffix.strip_prefix('.'))
        .and_then(|priority| priority.parse().ok())
        .unwrap_or(usize::MAX)
}

fn legacy_lifecycle_section(section: &str, prefix: &str) -> bool {
    section == prefix
        || section
            .strip_prefix(prefix)
            .is_some_and(|suffix| suffix.starts_with('.'))
}

fn legacy_lifecycle_priority(section: &str, prefix: &str) -> usize {
    section
        .strip_prefix(prefix)
        .and_then(|suffix| suffix.strip_prefix('.'))
        .and_then(|priority| priority.parse::<usize>().ok())
        .map_or(usize::MAX, |priority| 65_535_usize.saturating_sub(priority))
}

/// Construct an ELF64 ET_REL object containing `.text` and standard metadata tables.
pub fn relocatable(image: &Image) -> Result<Vec<u8>, Error> {
    const HEADER: usize = 64;
    const SECTION_HEADER: usize = 64;
    const SECTION_COUNT: usize = 11;
    let mut symbols = image
        .symbols
        .iter()
        .filter(|symbol| symbol.local)
        .cloned()
        .collect::<Vec<_>>();
    for (_, target, _) in &image.absolute_relocations {
        if !symbols.iter().any(|symbol| symbol.value == *target)
            && !image
                .symbols
                .iter()
                .any(|symbol| !symbol.common && symbol.value == *target)
        {
            symbols.push(Symbol {
                name: format!(".Ltinycc.reloc.{}", symbols.len()),
                value: *target,
                function: false,
                local: true,
                weak: false,
                common: false,
                size: 0,
            });
        }
    }
    let local_symbol_count = symbols.len();
    symbols.extend(image.symbols.iter().filter(|symbol| !symbol.local).cloned());
    let constructors = symbols
        .iter()
        .enumerate()
        .filter(|(_, symbol)| symbol.name.starts_with("__tinycc_ctor."))
        .map(|(index, _)| index + 1)
        .collect::<Vec<_>>();
    let destructors = symbols
        .iter()
        .enumerate()
        .filter(|(_, symbol)| symbol.name.starts_with("__tinycc_dtor."))
        .map(|(index, _)| index + 1)
        .collect::<Vec<_>>();
    let text_offset = HEADER;
    let relocation_offset = align(text_offset + image.code.len(), 8);
    let external_names = image
        .external_calls
        .iter()
        .map(|(_, name)| name.clone())
        .chain(image.external_data.iter().map(|(_, name, _)| name.clone()))
        .chain(
            image
                .external_addresses
                .iter()
                .map(|(_, name, _, _)| name.clone()),
        )
        .filter(|name| !symbols.iter().any(|symbol| &symbol.name == name))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let relocation_size = (image.absolute_relocations.len()
        + image.external_calls.len()
        + image.external_data.len()
        + image.external_addresses.len())
        * 24;
    let init_offset = relocation_offset + relocation_size;
    let init_relocation_offset = init_offset + constructors.len() * 8;
    let fini_offset = init_relocation_offset + constructors.len() * 24;
    let fini_relocation_offset = fini_offset + destructors.len() * 8;
    let symbol_offset = fini_relocation_offset + destructors.len() * 24;
    let symbol_size = 24 * (symbols.len() + external_names.len() + 1);
    let string_offset = symbol_offset + symbol_size;
    let mut strings = vec![0];
    let mut symbol_names = Vec::new();
    for symbol in &symbols {
        symbol_names.push(strings.len() as u32);
        strings.extend(symbol.name.as_bytes());
        strings.push(0);
    }
    for name in &external_names {
        symbol_names.push(strings.len() as u32);
        strings.extend(name.as_bytes());
        strings.push(0);
    }
    let section_names = b"\0.text\0.rela.text\0.init_array\0.rela.init_array\0.fini_array\0.rela.fini_array\0.symtab\0.strtab\0.shstrtab\0.note.GNU-stack\0";
    let section_name_offset = string_offset + strings.len();
    let section_headers = align(section_name_offset + section_names.len(), 8);
    let mut output = vec![0; section_headers + SECTION_COUNT * SECTION_HEADER];
    output[text_offset..text_offset + image.code.len()].copy_from_slice(&image.code);
    output[string_offset..string_offset + strings.len()].copy_from_slice(&strings);
    output[section_name_offset..section_name_offset + section_names.len()]
        .copy_from_slice(section_names);
    for (index, (entry, name_offset)) in
        symbols.iter().zip(symbol_names.iter().copied()).enumerate()
    {
        let symbol = symbol_offset + (index + 1) * 24;
        put32(&mut output, symbol, name_offset);
        output[symbol + 4] = match (entry.local, entry.weak, entry.function) {
            (true, _, true) => 0x02,
            (true, _, false) => 0x01,
            (false, true, true) => 0x22,
            (false, true, false) => 0x21,
            (false, false, true) => 0x12,
            (false, false, false) => 0x11,
        };
        if entry.common {
            put16(&mut output, symbol + 6, 0xfff2); // SHN_COMMON
            put64(&mut output, symbol + 8, entry.size.clamp(1, 8) as u64);
            put64(&mut output, symbol + 16, entry.size as u64);
        } else {
            put16(&mut output, symbol + 6, 1); // .text
            put64(&mut output, symbol + 8, entry.value as u64);
        }
    }
    for (index, name_offset) in symbol_names.iter().copied().skip(symbols.len()).enumerate() {
        let symbol = symbol_offset + (symbols.len() + index + 1) * 24;
        put32(&mut output, symbol, name_offset);
        let name = &external_names[index];
        let data = image
            .external_data
            .iter()
            .any(|(_, external, _)| external == name);
        let weak = image
            .external_addresses
            .iter()
            .any(|(_, external, weak, _)| *weak && external == name)
            || image
                .external_data
                .iter()
                .any(|(_, external, weak)| *weak && external == name);
        output[symbol + 4] = match (weak, data) {
            (true, true) => 0x21,
            (true, false) => 0x22,
            (false, true) => 0x11,
            (false, false) => 0x12,
        };
    }
    for (index, (at, target, addend)) in image.absolute_relocations.iter().enumerate() {
        let relocation = relocation_offset + index * 24;
        put64(&mut output, relocation, *at as u64);
        let symbol = symbols
            .iter()
            .position(|symbol| symbol.value == *target)
            .map(|index| index + 1)
            .ok_or_else(|| Error::Unsupported("relocation target has no symbol".into()))?;
        put64(&mut output, relocation + 8, ((symbol as u64) << 32) | 1);
        put64(&mut output, relocation + 16, *addend as u64);
    }
    for (index, (at, name)) in image.external_calls.iter().enumerate() {
        let relocation = relocation_offset + (image.absolute_relocations.len() + index) * 24;
        put64(&mut output, relocation, *at as u64);
        let symbol = symbols
            .iter()
            .position(|symbol| symbol.name == *name)
            .map(|index| index + 1)
            .or_else(|| {
                external_names
                    .iter()
                    .position(|external| external == name)
                    .map(|index| symbols.len() + index + 1)
            })
            .ok_or_else(|| Error::Unsupported(format!("missing external symbol {name}")))?;
        put64(&mut output, relocation + 8, ((symbol as u64) << 32) | 4);
        put64(&mut output, relocation + 16, (-4_i64) as u64);
    }
    for (index, (at, name, _)) in image.external_data.iter().enumerate() {
        let relocation = relocation_offset
            + (image.absolute_relocations.len() + image.external_calls.len() + index) * 24;
        put64(&mut output, relocation, *at as u64);
        let symbol = symbols
            .iter()
            .position(|symbol| symbol.name == *name)
            .map(|index| index + 1)
            .or_else(|| {
                external_names
                    .iter()
                    .position(|external| external == name)
                    .map(|index| symbols.len() + index + 1)
            })
            .ok_or_else(|| Error::Unsupported(format!("missing external symbol {name}")))?;
        put64(&mut output, relocation + 8, ((symbol as u64) << 32) | 2);
        put64(&mut output, relocation + 16, (-4_i64) as u64);
    }
    for (index, (at, name, _, addend)) in image.external_addresses.iter().enumerate() {
        let relocation = relocation_offset
            + (image.absolute_relocations.len()
                + image.external_calls.len()
                + image.external_data.len()
                + index)
                * 24;
        put64(&mut output, relocation, *at as u64);
        let symbol = external_names
            .iter()
            .position(|external| external == name)
            .map(|index| symbols.len() + index + 1)
            .ok_or_else(|| Error::Unsupported(format!("missing external symbol {name}")))?;
        put64(&mut output, relocation + 8, ((symbol as u64) << 32) | 1);
        put64(&mut output, relocation + 16, *addend as u64);
    }
    for (index, symbol) in constructors.iter().copied().enumerate() {
        let relocation = init_relocation_offset + index * 24;
        put64(&mut output, relocation, (index * 8) as u64);
        put64(&mut output, relocation + 8, ((symbol as u64) << 32) | 1);
    }
    for (index, symbol) in destructors.iter().copied().enumerate() {
        let relocation = fini_relocation_offset + index * 24;
        put64(&mut output, relocation, (index * 8) as u64);
        put64(&mut output, relocation + 8, ((symbol as u64) << 32) | 1);
    }

    output[0..4].copy_from_slice(b"\x7fELF");
    output[4] = 2;
    output[5] = 1;
    output[6] = 1;
    put16(&mut output, 16, 1); // ET_REL
    put16(&mut output, 18, 62); // EM_X86_64
    put32(&mut output, 20, 1);
    put64(&mut output, 40, section_headers as u64);
    put16(&mut output, 52, HEADER as u16);
    put16(&mut output, 58, SECTION_HEADER as u16);
    put16(&mut output, 60, SECTION_COUNT as u16);
    put16(&mut output, 62, 9); // shstrtab index

    let text = section_headers + SECTION_HEADER;
    put32(&mut output, text, 1); // .text name
    put32(&mut output, text + 4, 1); // SHT_PROGBITS
    put64(&mut output, text + 8, 0x7); // WRITE|ALLOC|EXECINSTR
    put64(&mut output, text + 24, text_offset as u64);
    put64(&mut output, text + 32, image.code.len() as u64);
    put64(&mut output, text + 48, 16);

    let rela = section_headers + SECTION_HEADER * 2;
    put32(&mut output, rela, 7); // .rela.text
    put32(&mut output, rela + 4, 4); // SHT_RELA
    put64(&mut output, rela + 24, relocation_offset as u64);
    put64(&mut output, rela + 32, relocation_size as u64);
    put32(&mut output, rela + 40, 7); // linked .symtab
    put32(&mut output, rela + 44, 1); // relocates .text
    put64(&mut output, rela + 48, 8);
    put64(&mut output, rela + 56, 24);

    let init = section_headers + SECTION_HEADER * 3;
    put32(&mut output, init, 18); // .init_array
    put32(&mut output, init + 4, 14); // SHT_INIT_ARRAY
    put64(&mut output, init + 8, 3); // WRITE|ALLOC
    put64(&mut output, init + 24, init_offset as u64);
    put64(&mut output, init + 32, (constructors.len() * 8) as u64);
    put64(&mut output, init + 48, 8);
    put64(&mut output, init + 56, 8);

    let rela_init = section_headers + SECTION_HEADER * 4;
    put32(&mut output, rela_init, 30); // .rela.init_array
    put32(&mut output, rela_init + 4, 4);
    put64(&mut output, rela_init + 24, init_relocation_offset as u64);
    put64(
        &mut output,
        rela_init + 32,
        (constructors.len() * 24) as u64,
    );
    put32(&mut output, rela_init + 40, 7);
    put32(&mut output, rela_init + 44, 3);
    put64(&mut output, rela_init + 48, 8);
    put64(&mut output, rela_init + 56, 24);

    let fini = section_headers + SECTION_HEADER * 5;
    put32(&mut output, fini, 47); // .fini_array
    put32(&mut output, fini + 4, 15); // SHT_FINI_ARRAY
    put64(&mut output, fini + 8, 3);
    put64(&mut output, fini + 24, fini_offset as u64);
    put64(&mut output, fini + 32, (destructors.len() * 8) as u64);
    put64(&mut output, fini + 48, 8);
    put64(&mut output, fini + 56, 8);

    let rela_fini = section_headers + SECTION_HEADER * 6;
    put32(&mut output, rela_fini, 59); // .rela.fini_array
    put32(&mut output, rela_fini + 4, 4);
    put64(&mut output, rela_fini + 24, fini_relocation_offset as u64);
    put64(&mut output, rela_fini + 32, (destructors.len() * 24) as u64);
    put32(&mut output, rela_fini + 40, 7);
    put32(&mut output, rela_fini + 44, 5);
    put64(&mut output, rela_fini + 48, 8);
    put64(&mut output, rela_fini + 56, 24);

    let symtab = section_headers + SECTION_HEADER * 7;
    put32(&mut output, symtab, 76); // .symtab
    put32(&mut output, symtab + 4, 2); // SHT_SYMTAB
    put64(&mut output, symtab + 24, symbol_offset as u64);
    put64(&mut output, symtab + 32, symbol_size as u64);
    put32(&mut output, symtab + 40, 8); // linked .strtab
    put32(&mut output, symtab + 44, (local_symbol_count + 1) as u32);
    put64(&mut output, symtab + 48, 8);
    put64(&mut output, symtab + 56, 24);

    let strtab = section_headers + SECTION_HEADER * 8;
    put32(&mut output, strtab, 84); // .strtab
    put32(&mut output, strtab + 4, 3); // SHT_STRTAB
    put64(&mut output, strtab + 24, string_offset as u64);
    put64(&mut output, strtab + 32, strings.len() as u64);
    put64(&mut output, strtab + 48, 1);

    let shstrtab = section_headers + SECTION_HEADER * 9;
    put32(&mut output, shstrtab, 92); // .shstrtab
    put32(&mut output, shstrtab + 4, 3);
    put64(&mut output, shstrtab + 24, section_name_offset as u64);
    put64(&mut output, shstrtab + 32, section_names.len() as u64);
    put64(&mut output, shstrtab + 48, 1);

    let stack_note = section_headers + SECTION_HEADER * 10;
    put32(&mut output, stack_note, 102); // .note.GNU-stack
    put32(&mut output, stack_note + 4, 1); // SHT_PROGBITS
    put64(&mut output, stack_note + 24, section_name_offset as u64);
    put64(&mut output, stack_note + 48, 1);
    Ok(output)
}

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests {
    use super::*;
    use crate::test_support::CommandRetryExt;
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    fn object_with_separate_data_section(relocation_kind: u32) -> Vec<u8> {
        const SECTIONS: usize = 7;
        let text = if matches!(relocation_kind, 9 | 42) {
            // mov value@GOTPCREL(%rip), %rax; mov (%rax), %eax; ret
            vec![0x48, 0x8b, 0x05, 0, 0, 0, 0, 0x8b, 0x00, 0xc3]
        } else {
            vec![0x8b, 0x05, 0, 0, 0, 0, 0xc3]
        };
        let strings = b"\0main\0value\0";
        let section_names = b"\0.text\0.data\0.rela.text\0.symtab\0.strtab\0.shstrtab\0";
        let text_offset = 64;
        let data_offset = align(text_offset + text.len(), 4);
        let relocation_offset = align(data_offset + 4, 8);
        let symbol_offset = relocation_offset + 24;
        let string_offset = symbol_offset + 72;
        let section_name_offset = string_offset + strings.len();
        let section_headers = align(section_name_offset + section_names.len(), 8);
        let mut object = vec![0; section_headers + SECTIONS * 64];
        object[text_offset..text_offset + text.len()].copy_from_slice(&text);
        put32(&mut object, data_offset, 37);
        object[string_offset..string_offset + strings.len()].copy_from_slice(strings);
        object[section_name_offset..section_name_offset + section_names.len()]
            .copy_from_slice(section_names);

        object[0..4].copy_from_slice(b"\x7fELF");
        object[4..7].copy_from_slice(&[2, 1, 1]);
        put16(&mut object, 16, 1);
        put16(&mut object, 18, 62);
        put32(&mut object, 20, 1);
        put64(&mut object, 40, section_headers as u64);
        put16(&mut object, 52, 64);
        put16(&mut object, 58, 64);
        put16(&mut object, 60, SECTIONS as u16);
        put16(&mut object, 62, 6);

        let text_header = section_headers + 64;
        put32(&mut object, text_header, 1);
        put32(&mut object, text_header + 4, 1);
        put64(&mut object, text_header + 8, 6);
        put64(&mut object, text_header + 24, text_offset as u64);
        put64(&mut object, text_header + 32, text.len() as u64);
        put64(&mut object, text_header + 48, 16);

        let data_header = section_headers + 128;
        put32(&mut object, data_header, 7);
        put32(&mut object, data_header + 4, 1);
        put64(&mut object, data_header + 8, 3);
        put64(&mut object, data_header + 24, data_offset as u64);
        put64(&mut object, data_header + 32, 4);
        put64(&mut object, data_header + 48, 4);

        let relocation_header = section_headers + 192;
        put32(&mut object, relocation_header, 13);
        put32(&mut object, relocation_header + 4, 4);
        put64(
            &mut object,
            relocation_header + 24,
            relocation_offset as u64,
        );
        put64(&mut object, relocation_header + 32, 24);
        put32(&mut object, relocation_header + 40, 4);
        put32(&mut object, relocation_header + 44, 1);
        put64(&mut object, relocation_header + 48, 8);
        put64(&mut object, relocation_header + 56, 24);

        let symbol_header = section_headers + 256;
        put32(&mut object, symbol_header, 24);
        put32(&mut object, symbol_header + 4, 2);
        put64(&mut object, symbol_header + 24, symbol_offset as u64);
        put64(&mut object, symbol_header + 32, 72);
        put32(&mut object, symbol_header + 40, 5);
        put32(&mut object, symbol_header + 44, 1);
        put64(&mut object, symbol_header + 48, 8);
        put64(&mut object, symbol_header + 56, 24);

        let string_header = section_headers + 320;
        put32(&mut object, string_header, 32);
        put32(&mut object, string_header + 4, 3);
        put64(&mut object, string_header + 24, string_offset as u64);
        put64(&mut object, string_header + 32, strings.len() as u64);
        put64(&mut object, string_header + 48, 1);

        let names_header = section_headers + 384;
        put32(&mut object, names_header, 40);
        put32(&mut object, names_header + 4, 3);
        put64(&mut object, names_header + 24, section_name_offset as u64);
        put64(&mut object, names_header + 32, section_names.len() as u64);
        put64(&mut object, names_header + 48, 1);

        put64(
            &mut object,
            relocation_offset,
            if matches!(relocation_kind, 9 | 42) {
                3
            } else {
                2
            },
        );
        put64(
            &mut object,
            relocation_offset + 8,
            (2_u64 << 32) | u64::from(relocation_kind),
        );
        put64(&mut object, relocation_offset + 16, (-4_i64) as u64);

        put32(&mut object, symbol_offset + 24, 1);
        object[symbol_offset + 28] = 0x12;
        put16(&mut object, symbol_offset + 30, 1);
        put32(&mut object, symbol_offset + 48, 6);
        object[symbol_offset + 52] = 0x11;
        put16(&mut object, symbol_offset + 54, 2);
        object
    }

    #[test]
    fn links_external_style_text_and_data_sections() {
        let executable = link_relocatable_object(&object_with_separate_data_section(2)).unwrap();
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-external-data-object-{}",
            std::process::id()
        ));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn relaxes_external_gotpcrelx_global_addresses() {
        let executable = link_relocatable_object(&object_with_separate_data_section(42)).unwrap();
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-external-gotpcrelx-object-{}",
            std::process::id()
        ));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn relaxes_external_gotpcrel_global_addresses() {
        let executable = link_relocatable_object(&object_with_separate_data_section(9)).unwrap();
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-external-gotpcrel-object-{}",
            std::process::id()
        ));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn resolves_external_absolute_symbols_without_image_rebasing() {
        let mut object = object_with_separate_data_section(2);
        object[64..71].copy_from_slice(&[0xb8, 0, 0, 0, 0, 0xc3, 0x90]);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let relocation_offset = get64(&object, section_headers + 192 + 24).unwrap() as usize;
        put64(&mut object, relocation_offset, 1);
        put64(&mut object, relocation_offset + 8, (2_u64 << 32) | 10);
        put64(&mut object, relocation_offset + 16, 0);
        let symbol_offset = get64(&object, section_headers + 256 + 24).unwrap() as usize;
        put16(&mut object, symbol_offset + 48 + 6, 0xfff1);
        put64(&mut object, symbol_offset + 48 + 8, 37);

        let executable = link_relocatable_object(&object).unwrap();
        let path = std::env::temp_dir().join(format!(
            "tinycc-rs-external-absolute-object-{}",
            std::process::id()
        ));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Command::new(&path).status_retry().unwrap().code(), Some(37));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn rejects_out_of_range_absolute_relocation_offsets() {
        let mut object = object_with_separate_data_section(1);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let relocation_offset = get64(&object, section_headers + 192 + 24).unwrap() as usize;
        // Point the R_X86_64_64 entry far past the end of .text.
        put64(&mut object, relocation_offset, 1 << 20);
        assert!(link_relocatable_object(&object).is_err());
    }

    #[test]
    fn rejects_unreasonable_nobits_section_sizes() {
        let mut object = object_with_separate_data_section(2);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let data_header = section_headers + 128;
        put32(&mut object, data_header + 4, 8); // SHT_NOBITS
        put64(&mut object, data_header + 32, 1 << 62);
        assert!(link_relocatable_object(&object).is_err());
    }

    #[test]
    fn rejects_unreasonable_common_symbol_sizes() {
        let mut object = object_with_separate_data_section(2);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let symbol_offset = get64(&object, section_headers + 256 + 24).unwrap() as usize;
        put16(&mut object, symbol_offset + 48 + 6, 0xfff2); // SHN_COMMON
        put64(&mut object, symbol_offset + 48 + 16, 1 << 62);
        assert!(link_relocatable_object(&object).is_err());
    }

    fn executable_exit_code(executable: Vec<u8>, label: &str) -> i32 {
        let path = std::env::temp_dir().join(format!("tinycc-rs-{label}-{}", std::process::id()));
        fs::write(&path, executable).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let code = Command::new(&path).status_retry().unwrap().code().unwrap();
        let _ = fs::remove_file(path);
        code
    }

    fn narrow_relocation_object(kind: u32, addend: i64, absolute: bool) -> Vec<u8> {
        let mut object = object_with_separate_data_section(kind);
        object[64..71].copy_from_slice(&[0xb8, 0, 0, 0, 0, 0xc3, 0x90]);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let relocation_offset = get64(&object, section_headers + 192 + 24).unwrap() as usize;
        put64(&mut object, relocation_offset, 1);
        put64(
            &mut object,
            relocation_offset + 8,
            (2_u64 << 32) | u64::from(kind),
        );
        put64(&mut object, relocation_offset + 16, addend as u64);
        if absolute {
            let symbol_offset = get64(&object, section_headers + 256 + 24).unwrap() as usize;
            put16(&mut object, symbol_offset + 48 + 6, 0xfff1);
            put64(&mut object, symbol_offset + 48 + 8, 37);
        }
        object
    }

    #[test]
    fn links_external_narrow_absolute_relocations() {
        for kind in [12, 14] {
            let executable =
                link_relocatable_object(&narrow_relocation_object(kind, 0, true)).unwrap();
            assert_eq!(executable_exit_code(executable, "narrow-absolute"), 37);
        }
    }

    #[test]
    fn links_external_narrow_pc_relative_relocations() {
        for kind in [13, 15] {
            let executable =
                link_relocatable_object(&narrow_relocation_object(kind, 30, false)).unwrap();
            assert_eq!(executable_exit_code(executable, "narrow-relative"), 37);
        }
    }

    #[test]
    fn ignores_r_x86_64_none_without_resolving_its_symbol() {
        let mut object = object_with_separate_data_section(0);
        object[64..71].copy_from_slice(&[0xb8, 37, 0, 0, 0, 0xc3, 0x90]);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let relocation_offset = get64(&object, section_headers + 192 + 24).unwrap() as usize;
        put64(&mut object, relocation_offset, 10_000);
        put64(&mut object, relocation_offset + 8, 0);
        let executable = link_relocatable_object(&object).unwrap();
        assert_eq!(executable_exit_code(executable, "none-relocation"), 37);
    }

    #[test]
    fn links_sht_rel_objects_with_implicit_addends() {
        let mut object = narrow_relocation_object(15, 0, false);
        object[65] = 30;
        let section_headers = get64(&object, 40).unwrap() as usize;
        let relocation_header = section_headers + 192;
        put32(&mut object, relocation_header + 4, 9);
        put64(&mut object, relocation_header + 32, 16);
        put64(&mut object, relocation_header + 56, 16);
        let executable = link_relocatable_object(&object).unwrap();
        assert_eq!(executable_exit_code(executable, "sht-rel"), 37);
    }

    #[test]
    fn rejects_overflowing_pc32_relocations() {
        let mut object = object_with_separate_data_section(2);
        let section_headers = get64(&object, 40).unwrap() as usize;
        let symbol_offset = get64(&object, section_headers + 256 + 24).unwrap() as usize;
        put16(&mut object, symbol_offset + 48 + 6, 0xfff1);
        put64(&mut object, symbol_offset + 48 + 8, 1_u64 << 40);
        let error = link_relocatable_object(&object).unwrap_err();
        assert!(error.to_string().contains("PC32 relocation overflow"));
    }
}
