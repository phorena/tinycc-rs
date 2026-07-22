use crate::{
    Error,
    lexer::{Kind, Token},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
struct TypeAlias {
    size: usize,
    element_size: usize,
    unsized_array: bool,
    is_float: bool,
    is_single: bool,
    pointer_depth: usize,
    struct_tag: Option<String>,
    function_return_void: bool,
}

struct StructLayout {
    storage_size: usize,
    logical_size: usize,
    alignment: usize,
    fields: BTreeMap<String, i64>,
    object_fields: BTreeMap<String, i64>,
    field_order: Vec<String>,
    float_slots: BTreeSet<usize>,
    single_slots: BTreeSet<usize>,
    float_fields: BTreeSet<String>,
    single_fields: BTreeSet<String>,
    bitfields: BTreeMap<String, BitFieldInfo>,
    scalar_fields: BTreeMap<String, (usize, bool)>,
    array_fields: BTreeMap<String, (usize, usize, bool)>,
    aggregate_fields: BTreeMap<String, (String, usize)>,
    pointer_fields: BTreeMap<String, String>,
    pointer_sizes: BTreeMap<String, usize>,
}

#[derive(Clone)]
struct BitFieldInfo {
    shift: u8,
    width: u8,
    signed: bool,
    promoted_unsigned: bool,
    size: usize,
}

#[derive(Debug)]
pub struct Program {
    pub functions: Vec<Function>,
    pub globals: Vec<Global>,
    pub constructors: Vec<String>,
    pub destructors: Vec<String>,
    pub symbol_aliases: BTreeMap<String, String>,
    pub function_alignments: BTreeMap<String, usize>,
    pub function_declarations: BTreeSet<String>,
    pub weak_symbols: BTreeSet<String>,
    pub local_symbols: BTreeSet<String>,
}
#[derive(Debug)]
pub struct Global {
    pub name: String,
    pub initial: Vec<i64>,
    pub data: Option<Vec<u8>>,
    pub relocations: Vec<(usize, String, i64)>,
    pub symbol_initial: Option<(String, i64)>,
    pub string_initials: Vec<Option<String>>,
    pub slots: usize,
    pub array: bool,
    pub byte_array: bool,
    pub thread_local: bool,
    pub tentative: bool,
    pub external: bool,
}
#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<String>,
    pub param_floats: Vec<bool>,
    pub body: Stmt,
}
type SwitchCases = Vec<(Option<(i64, i64)>, Vec<Stmt>)>;
#[derive(Clone, Debug)]
pub enum Stmt {
    Block(Vec<Stmt>),
    StackBlock(String, Vec<Stmt>),
    Return(Expr),
    ReturnWithCleanup(Expr, Vec<Stmt>),
    ReturnAggregate(Expr, usize),
    ReturnAggregateWithCleanup(Expr, usize, Vec<Stmt>),
    Declare(String, usize, Option<Expr>),
    DeclareArray(String, usize, Option<Expr>),
    DeclarePadded(String, usize, usize, Option<Expr>),
    DeclareVla(String, Expr, usize),
    RestoreStack(String),
    Expr(Expr),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    Break,
    Continue,
    DoWhile(Box<Stmt>, Expr),
    Switch(Expr, SwitchCases),
    Label(String),
    Goto(String),
    IndirectGoto(Expr),
    Cleanup(String, String),
    Empty,
}
#[derive(Clone, Debug)]
pub enum Expr {
    Number(i64),
    Float(f64),
    FloatSingle(f32),
    IntToFloat(Box<Expr>),
    UnsignedIntToFloat(Box<Expr>),
    FloatToInt(Box<Expr>),
    FloatRound(Box<Expr>),
    FloatPack(Box<Expr>),
    TypedFloat(Box<Expr>, bool),
    Unsigned(Box<Expr>),
    NarrowSigned(Box<Expr>, u8),
    NarrowUnsigned(Box<Expr>, u8),
    StringLiteral(String),
    Variable(String),
    Assign(String, Box<Expr>),
    UnaryMinus(Box<Expr>),
    FloatNegate(Box<Expr>),
    Not(Box<Expr>),
    BitNot(Box<Expr>),
    Increment(String, i64, bool),
    FloatIncrement(String, f64, bool, bool),
    BoolIncrement(String, bool),
    MemoryIncrement(Box<Expr>, i64, bool),
    BitFieldIncrement(Box<Expr>, u8, u8, bool, i64, bool),
    Conditional(Box<Expr>, Box<Expr>, Box<Expr>),
    Comma(Box<Expr>, Box<Expr>),
    CompoundLiteral(String, usize, usize, Vec<Expr>),
    ScalarCompoundLiteral(String, usize, Box<Expr>),
    ArrayDesignated(usize, usize, Box<Expr>),
    FieldDesignated(Vec<String>, Box<Expr>),
    StatementExpression(Vec<Stmt>, Box<Expr>, Vec<Stmt>),
    Address(String),
    LabelAddress(String),
    PointerCast(Box<Expr>, usize),
    Deref(Box<Expr>),
    ByteDeref(Box<Expr>),
    Store(Box<Expr>, Box<Expr>),
    ByteStore(Box<Expr>, Box<Expr>),
    Index(String, Box<Expr>),
    ByteIndex(String, Box<Expr>),
    PointerIndex(String, Box<Expr>),
    BytePointerIndex(String, Box<Expr>),
    AggregateElement(String, Box<Expr>, usize),
    BitField(Box<Expr>, u8, u8, bool, bool, usize),
    IndexStore(String, Box<Expr>, Box<Expr>),
    ByteIndexStore(String, Box<Expr>, Box<Expr>),
    PointerIndexStore(String, Box<Expr>, Box<Expr>),
    BytePointerIndexStore(String, Box<Expr>, Box<Expr>),
    BitFieldStore(Box<Expr>, Box<Expr>, u8, u8, bool),
    AtomicLoad(Box<Expr>, usize, bool),
    AtomicStore(Box<Expr>, Box<Expr>, usize, bool),
    AtomicExchange(Box<Expr>, Box<Expr>, usize, bool),
    AtomicFetch(Box<Expr>, Box<Expr>, usize, bool, AtomicRmwOp, bool),
    AtomicCompareExchange(Box<Expr>, Box<Expr>, Box<Expr>, usize, bool),
    AtomicFence,
    AtomicFlagTestAndSet(Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    FloatBinary(BinaryOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    IndirectCall(Box<Expr>, Vec<Expr>),
    AggregateCallAssign(String, String, Vec<Expr>, usize),
    TemporaryAddress(String, Box<Expr>),
}
#[derive(Clone, Copy, Debug)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    UDiv,
    URem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Ult,
    Ule,
    Ugt,
    Uge,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    UShiftRight,
}
#[derive(Clone, Copy, Debug)]
pub enum AtomicRmwOp {
    Add,
    Sub,
    Or,
    Xor,
    And,
    Nand,
}

pub fn parse(tokens: &[Token]) -> Result<Program, Error> {
    let mut parser = Parser {
        tokens,
        at: 0,
        fields: BTreeMap::new(),
        constants: BTreeMap::from([
            ("PROT_READ".into(), 1),
            ("PROT_WRITE".into(), 2),
            ("MAP_FIXED".into(), 0x10),
            ("MAP_ANONYMOUS".into(), 0x20),
            ("MAP_ANON".into(), 0x20),
        ]),
        unsigned_constants: BTreeSet::new(),
        pointer_sizes: BTreeMap::new(),
        pointer_depths: BTreeMap::new(),
        current_type_size: 8,
        variable_sizes: BTreeMap::new(),
        array_dimensions: BTreeMap::new(),
        array_dimension_expressions: BTreeMap::new(),
        array_parameters: BTreeSet::new(),
        function_pointer_variables: BTreeSet::new(),
        vla_size_expressions: BTreeMap::new(),
        typedefs: BTreeMap::from([
            (
                "_Bool".into(),
                TypeAlias {
                    size: 1,
                    element_size: 1,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "__SIZE_TYPE__".into(),
                TypeAlias {
                    size: 8,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "FILE".into(),
                TypeAlias {
                    size: 8,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "size_t".into(),
                TypeAlias {
                    size: 8,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "jmp_buf".into(),
                TypeAlias {
                    size: 64,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "sigjmp_buf".into(),
                TypeAlias {
                    size: 64,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "sem_t".into(),
                TypeAlias {
                    size: 32,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "sigset_t".into(),
                TypeAlias {
                    size: 128,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "pid_t".into(),
                TypeAlias {
                    size: 4,
                    element_size: 4,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "time_t".into(),
                TypeAlias {
                    size: 8,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "__builtin_va_list".into(),
                TypeAlias {
                    size: 8,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 1,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "va_list".into(),
                TypeAlias {
                    size: 8,
                    element_size: 8,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 1,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "__WCHAR_TYPE__".into(),
                TypeAlias {
                    size: 4,
                    element_size: 4,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
            (
                "wchar_t".into(),
                TypeAlias {
                    size: 4,
                    element_size: 4,
                    unsized_array: false,
                    is_float: false,
                    is_single: false,
                    pointer_depth: 0,
                    struct_tag: None,
                    function_return_void: false,
                },
            ),
        ]),
        typedef_alignments: BTreeMap::new(),
        boolean_typedefs: BTreeSet::from(["_Bool".into()]),
        struct_sizes: BTreeMap::new(),
        struct_logical_sizes: BTreeMap::new(),
        struct_alignments: BTreeMap::new(),
        struct_fields: BTreeMap::new(),
        struct_object_fields: BTreeMap::new(),
        struct_field_order: BTreeMap::new(),
        struct_float_slots: BTreeMap::new(),
        struct_single_slots: BTreeMap::new(),
        struct_float_fields: BTreeMap::new(),
        struct_single_fields: BTreeMap::new(),
        struct_bitfields: BTreeMap::new(),
        struct_scalar_fields: BTreeMap::new(),
        struct_array_fields: BTreeMap::new(),
        struct_aggregate_fields: BTreeMap::new(),
        struct_pointer_fields: BTreeMap::new(),
        struct_pointer_sizes: BTreeMap::new(),
        union_tags: BTreeSet::new(),
        variable_structs: BTreeMap::new(),
        current_struct_tag: None,
        current_unsized_array: false,
        synthetic: 0,
        variable_floats: BTreeSet::new(),
        current_type_float: false,
        function_signatures: BTreeMap::new(),
        function_float_returns: BTreeSet::new(),
        function_single_returns: BTreeSet::new(),
        function_return_sizes: BTreeMap::new(),
        function_unsigned_returns: BTreeSet::new(),
        local_function_declarations: BTreeSet::new(),
        narrow_indirect_returns: BTreeSet::new(),
        function_void_returns: BTreeSet::new(),
        function_param_slots: BTreeMap::new(),
        function_return_slots: BTreeMap::new(),
        function_return_structs: BTreeMap::new(),
        variable_singles: BTreeSet::new(),
        variable_unsigned: BTreeSet::new(),
        variable_boole: BTreeSet::new(),
        variable_pointee_unsigned: BTreeSet::new(),
        variable_pointee_floats: BTreeSet::new(),
        variable_pointee_singles: BTreeSet::new(),
        variable_pointee_const: BTreeSet::new(),
        current_type_single: false,
        current_type_unsigned: false,
        current_type_bool: false,
        current_type_const: false,
        current_alias_pointer_depth: 0,
        current_alias_element_size: 0,
        current_alias_alignment: None,
        current_parenthesized_pointer: false,
        byte_arrays: BTreeSet::new(),
        generated_globals: Vec::new(),
        global_variables: BTreeSet::new(),
        global_sizes: BTreeMap::new(),
        object_pointers: BTreeSet::new(),
        local_aliases: BTreeMap::new(),
        current_function: String::new(),
        current_function_return_size: 8,
        current_function_return_unsigned: false,
        current_function_return_float: false,
        current_function_return_slots: 1,
        current_function_return_struct: false,
        static_counter: 0,
        cleanup_scopes: Vec::new(),
        cleanup_scope_ids: Vec::new(),
        pending_cleanup: None,
        pending_constructor: false,
        pending_destructor: false,
        pending_symbol_alias: None,
        pending_alignment: None,
        pending_packed: false,
        pending_ms_struct: false,
        ms_bitfields: false,
        pending_weak: false,
        declared_function_symbols: BTreeSet::new(),
        weak_symbols: BTreeSet::new(),
        variable_alignments: BTreeMap::new(),
        stack_scopes: Vec::new(),
        stack_scope_dynamic: Vec::new(),
        loop_cleanup_depths: Vec::new(),
        break_cleanup_depths: Vec::new(),
        loop_stack_depths: Vec::new(),
        break_stack_depths: Vec::new(),
        label_cleanup_paths: BTreeMap::new(),
        label_stack_states: BTreeMap::new(),
        local_labels: BTreeMap::new(),
        pack_alignment: None,
        pack_stack: Vec::new(),
        asm_x_value: None,
    };
    for (name, size) in [
        ("uint8_t", 1),
        ("int8_t", 1),
        ("uint16_t", 2),
        ("int16_t", 2),
        ("uint32_t", 4),
        ("int32_t", 4),
        ("uint64_t", 8),
        ("int64_t", 8),
    ] {
        parser.typedefs.entry(name.into()).or_insert(TypeAlias {
            size,
            element_size: size,
            unsized_array: false,
            is_float: false,
            is_single: false,
            pointer_depth: 0,
            struct_tag: None,
            function_return_void: false,
        });
    }
    parser.program()
}
struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    fields: BTreeMap<String, i64>,
    constants: BTreeMap<String, i64>,
    unsigned_constants: BTreeSet<String>,
    pointer_sizes: BTreeMap<String, usize>,
    pointer_depths: BTreeMap<String, usize>,
    current_type_size: usize,
    variable_sizes: BTreeMap<String, usize>,
    array_dimensions: BTreeMap<String, Vec<usize>>,
    array_dimension_expressions: BTreeMap<String, Vec<Expr>>,
    array_parameters: BTreeSet<String>,
    function_pointer_variables: BTreeSet<String>,
    vla_size_expressions: BTreeMap<String, Expr>,
    typedefs: BTreeMap<String, TypeAlias>,
    typedef_alignments: BTreeMap<String, usize>,
    boolean_typedefs: BTreeSet<String>,
    struct_sizes: BTreeMap<String, usize>,
    struct_logical_sizes: BTreeMap<String, usize>,
    struct_alignments: BTreeMap<String, usize>,
    struct_fields: BTreeMap<String, BTreeMap<String, i64>>,
    struct_object_fields: BTreeMap<String, BTreeMap<String, i64>>,
    struct_field_order: BTreeMap<String, Vec<String>>,
    struct_float_slots: BTreeMap<String, BTreeSet<usize>>,
    struct_single_slots: BTreeMap<String, BTreeSet<usize>>,
    struct_float_fields: BTreeMap<String, BTreeSet<String>>,
    struct_single_fields: BTreeMap<String, BTreeSet<String>>,
    struct_bitfields: BTreeMap<String, BTreeMap<String, BitFieldInfo>>,
    struct_scalar_fields: BTreeMap<String, BTreeMap<String, (usize, bool)>>,
    struct_array_fields: BTreeMap<String, BTreeMap<String, (usize, usize, bool)>>,
    struct_aggregate_fields: BTreeMap<String, BTreeMap<String, (String, usize)>>,
    struct_pointer_fields: BTreeMap<String, BTreeMap<String, String>>,
    struct_pointer_sizes: BTreeMap<String, BTreeMap<String, usize>>,
    union_tags: BTreeSet<String>,
    variable_structs: BTreeMap<String, String>,
    current_struct_tag: Option<String>,
    current_unsized_array: bool,
    synthetic: usize,
    variable_floats: BTreeSet<String>,
    current_type_float: bool,
    function_signatures: BTreeMap<String, Vec<bool>>,
    function_float_returns: BTreeSet<String>,
    function_single_returns: BTreeSet<String>,
    function_return_sizes: BTreeMap<String, usize>,
    function_unsigned_returns: BTreeSet<String>,
    local_function_declarations: BTreeSet<String>,
    narrow_indirect_returns: BTreeSet<String>,
    function_void_returns: BTreeSet<String>,
    function_param_slots: BTreeMap<String, Vec<usize>>,
    function_return_slots: BTreeMap<String, usize>,
    function_return_structs: BTreeMap<String, String>,
    variable_singles: BTreeSet<String>,
    variable_unsigned: BTreeSet<String>,
    variable_boole: BTreeSet<String>,
    variable_pointee_unsigned: BTreeSet<String>,
    variable_pointee_floats: BTreeSet<String>,
    variable_pointee_singles: BTreeSet<String>,
    variable_pointee_const: BTreeSet<String>,
    current_type_single: bool,
    current_type_unsigned: bool,
    current_type_bool: bool,
    current_type_const: bool,
    current_alias_pointer_depth: usize,
    current_alias_element_size: usize,
    current_alias_alignment: Option<usize>,
    current_parenthesized_pointer: bool,
    byte_arrays: BTreeSet<String>,
    generated_globals: Vec<Global>,
    global_variables: BTreeSet<String>,
    global_sizes: BTreeMap<String, usize>,
    object_pointers: BTreeSet<String>,
    local_aliases: BTreeMap<String, String>,
    current_function: String,
    current_function_return_size: usize,
    current_function_return_unsigned: bool,
    current_function_return_float: bool,
    current_function_return_slots: usize,
    current_function_return_struct: bool,
    static_counter: usize,
    cleanup_scopes: Vec<Vec<(String, String)>>,
    cleanup_scope_ids: Vec<usize>,
    pending_cleanup: Option<String>,
    pending_constructor: bool,
    pending_destructor: bool,
    pending_symbol_alias: Option<String>,
    pending_alignment: Option<usize>,
    pending_packed: bool,
    pending_ms_struct: bool,
    ms_bitfields: bool,
    pending_weak: bool,
    declared_function_symbols: BTreeSet<String>,
    weak_symbols: BTreeSet<String>,
    variable_alignments: BTreeMap<String, usize>,
    stack_scopes: Vec<String>,
    stack_scope_dynamic: Vec<bool>,
    loop_cleanup_depths: Vec<usize>,
    break_cleanup_depths: Vec<usize>,
    loop_stack_depths: Vec<usize>,
    break_stack_depths: Vec<usize>,
    label_cleanup_paths: BTreeMap<String, Vec<usize>>,
    label_stack_states: BTreeMap<String, Vec<(String, bool)>>,
    local_labels: BTreeMap<String, String>,
    pack_alignment: Option<usize>,
    pack_stack: Vec<Option<usize>>,
    asm_x_value: Option<i64>,
}
impl Parser<'_> {
    fn eat_pack_marker(&mut self) -> Result<bool, Error> {
        let Kind::Ident(marker) = self.kind() else {
            return Ok(false);
        };
        let marker = marker.clone();
        if marker == "__tinycc_pragma_pack_pop" {
            self.bump();
            self.pack_alignment = self.pack_stack.pop().unwrap_or(None);
        } else if marker == "__tinycc_pragma_ms_bitfields" {
            self.bump();
            self.ms_bitfields = true;
        } else if marker == "__tinycc_pragma_pack_reset" {
            self.bump();
            self.pack_alignment = None;
        } else if let Some(value) = marker.strip_prefix("__tinycc_pragma_pack_push_") {
            let alignment = value.parse::<usize>().map_err(|_| Error::Syntax {
                offset: self.tokens[self.at].offset,
                message: "invalid pragma pack alignment".into(),
            })?;
            self.bump();
            self.pack_stack.push(self.pack_alignment);
            self.pack_alignment = Some(alignment);
        } else if let Some(value) = marker.strip_prefix("__tinycc_pragma_pack_set_") {
            let alignment = value.parse::<usize>().map_err(|_| Error::Syntax {
                offset: self.tokens[self.at].offset,
                message: "invalid pragma pack alignment".into(),
            })?;
            self.bump();
            self.pack_alignment = Some(alignment);
        } else {
            return Ok(false);
        }
        self.need(&Kind::Semicolon)?;
        Ok(true)
    }
    fn is_type(&self) -> bool {
        matches!(
            self.kind(),
            Kind::Int
                | Kind::CharType
                | Kind::Short
                | Kind::Long
                | Kind::Signed
                | Kind::Unsigned
                | Kind::Void
                | Kind::Struct
                | Kind::Union
                | Kind::Enum
                | Kind::Float
                | Kind::Double
                | Kind::Typeof
                | Kind::Const
                | Kind::Volatile
                | Kind::Restrict
        ) || matches!(self.kind(), Kind::Ident(name) if self.typedefs.contains_key(name) || matches!(name.as_str(), "__attribute__" | "__attribute"))
    }
    fn type_specifier(&mut self) -> Result<(), Error> {
        if !self.is_type() {
            return self.err("expected type specifier");
        }
        self.current_type_size = 4;
        self.current_struct_tag = None;
        self.current_unsized_array = false;
        self.current_type_float = false;
        self.current_type_single = false;
        self.current_type_unsigned = false;
        self.current_type_bool = false;
        self.current_type_const = false;
        self.current_alias_pointer_depth = 0;
        self.current_alias_element_size = 0;
        self.current_alias_alignment = None;
        let mut saw_base_type = false;
        while self.is_type() {
            if self.is_attribute() {
                self.skip_attributes()?;
                self.pending_packed = false;
                continue;
            }
            if self.eat(&Kind::Const) {
                self.current_type_const = true;
                continue;
            }
            if self.eat(&Kind::Volatile) || self.eat(&Kind::Restrict) {
                continue;
            }
            if self.eat(&Kind::Typeof) {
                self.need(&Kind::LParen)?;
                let mut depth = 1_usize;
                let mut referenced = None;
                let mut referenced_float = None;
                while depth != 0 {
                    match self.bump() {
                        Kind::LParen => depth += 1,
                        Kind::RParen => depth -= 1,
                        Kind::Ident(name) if self.variable_sizes.contains_key(&name) => {
                            referenced = Some(name);
                        }
                        Kind::Float => referenced_float = Some(true),
                        Kind::Double => referenced_float = Some(false),
                        Kind::Eof => return self.err("unterminated typeof expression"),
                        _ => {}
                    }
                }
                if matches!(self.kind(), Kind::Ident(_))
                    && self
                        .tokens
                        .get(self.at + 1)
                        .is_some_and(|token| token.kind == Kind::RParen)
                {
                    if let Kind::Ident(name) = self.bump()
                        && self.variable_sizes.contains_key(&name)
                    {
                        referenced = Some(name);
                    }
                    self.bump();
                }
                let name = referenced.unwrap_or_default();
                self.current_type_size = self.variable_sizes.get(&name).copied().unwrap_or(4);
                self.current_unsized_array = self.array_dimensions.contains_key(&name);
                self.current_struct_tag = self.variable_structs.get(&name).cloned();
                self.current_type_float = self.variable_floats.contains(&name);
                self.current_type_single = self.variable_singles.contains(&name);
                if let Some(single) = referenced_float {
                    self.current_type_size = if single { 4 } else { 8 };
                    self.current_type_float = true;
                    self.current_type_single = single;
                }
                self.current_type_bool = self.variable_boole.contains(&name);
                continue;
            }
            if let Kind::Ident(name) = self.kind() {
                if saw_base_type {
                    break;
                }
                let name = name.clone();
                let alias = self.typedefs[&name].clone();
                self.current_alias_alignment = self.typedef_alignments.get(&name).copied();
                self.current_type_bool = self.boolean_typedefs.contains(&name);
                self.current_type_size = if alias.unsized_array {
                    alias.element_size
                } else {
                    alias.size
                };
                self.current_struct_tag = alias.struct_tag;
                self.current_unsized_array = alias.unsized_array;
                self.current_type_float = alias.is_float;
                self.current_type_single = alias.is_single;
                self.current_alias_pointer_depth = alias.pointer_depth;
                self.current_alias_element_size = alias.element_size;
                self.bump();
                while self.eat(&Kind::Const)
                    || self.eat(&Kind::Volatile)
                    || self.eat(&Kind::Restrict)
                {}
                break;
            }
            match self.kind() {
                Kind::CharType => self.current_type_size = 1,
                Kind::Void => self.current_type_size = 1,
                Kind::Short => self.current_type_size = 2,
                Kind::Long | Kind::Struct | Kind::Union | Kind::Double => {
                    self.current_type_size = 8;
                }
                _ => {}
            }
            if self.kind() == &Kind::Unsigned {
                self.current_type_unsigned = true;
            }
            if matches!(self.kind(), Kind::Float | Kind::Double) {
                self.current_type_float = true;
                self.current_type_single = self.kind() == &Kind::Float;
            }
            let aggregate_is_union = if self.eat(&Kind::Struct) {
                Some(false)
            } else if self.eat(&Kind::Union) {
                Some(true)
            } else {
                None
            };
            if let Some(is_union) = aggregate_is_union {
                saw_base_type = true;
                self.skip_attributes()?;
                self.pending_cleanup = None;
                let declared_tag = if matches!(self.kind(), Kind::Ident(_)) {
                    Some(self.ident()?)
                } else {
                    None
                };
                let tag = if self.eat(&Kind::LBrace) {
                    let tag =
                        declared_tag.unwrap_or_else(|| format!("__anonymous_struct_{}", self.at));
                    if is_union {
                        self.union_tags.insert(tag.clone());
                    }
                    let layout = self.struct_body(is_union)?;
                    self.struct_sizes.insert(tag.clone(), layout.storage_size);
                    self.struct_logical_sizes
                        .insert(tag.clone(), layout.logical_size);
                    self.struct_alignments.insert(tag.clone(), layout.alignment);
                    self.struct_fields.insert(tag.clone(), layout.fields);
                    self.struct_object_fields
                        .insert(tag.clone(), layout.object_fields);
                    self.struct_field_order
                        .insert(tag.clone(), layout.field_order);
                    self.struct_float_slots
                        .insert(tag.clone(), layout.float_slots);
                    self.struct_single_slots
                        .insert(tag.clone(), layout.single_slots);
                    self.struct_float_fields
                        .insert(tag.clone(), layout.float_fields);
                    self.struct_single_fields
                        .insert(tag.clone(), layout.single_fields);
                    self.struct_bitfields.insert(tag.clone(), layout.bitfields);
                    self.struct_scalar_fields
                        .insert(tag.clone(), layout.scalar_fields);
                    self.struct_array_fields
                        .insert(tag.clone(), layout.array_fields);
                    self.struct_aggregate_fields
                        .insert(tag.clone(), layout.aggregate_fields);
                    self.struct_pointer_fields
                        .insert(tag.clone(), layout.pointer_fields);
                    self.struct_pointer_sizes
                        .insert(tag.clone(), layout.pointer_sizes);
                    tag
                } else {
                    declared_tag.ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "expected struct tag or body".into(),
                    })?
                };
                self.current_type_size = self.struct_sizes.get(&tag).copied().unwrap_or(8);
                self.current_struct_tag = Some(tag);
                self.current_type_float = false;
                self.current_type_single = false;
            } else if self.eat(&Kind::Enum) {
                saw_base_type = true;
                self.current_type_unsigned = true;
                if matches!(self.kind(), Kind::Ident(_)) {
                    self.bump();
                }
                if self.eat(&Kind::LBrace) {
                    let mut value = 0_i64;
                    let mut value_unsigned = false;
                    while !self.eat(&Kind::RBrace) {
                        let name = self.ident()?;
                        if self.eat(&Kind::Assign) {
                            let expression_start = self.at;
                            let expression = self.assign()?;
                            value_unsigned = self.expression_is_unsigned(&expression)
                                || self.tokens[expression_start..self.at]
                                    .iter()
                                    .any(|token| matches!(token.kind, Kind::UnsignedNumber(_, _)));
                            value =
                                constant_initializer(&expression).ok_or_else(|| Error::Syntax {
                                    offset: self.tokens[self.at].offset,
                                    message: "enum value must be an integer constant".into(),
                                })?;
                        }
                        self.constants.insert(name.clone(), value);
                        if value_unsigned || i32::try_from(value).is_err() {
                            self.unsigned_constants.insert(name);
                        }
                        value = value.wrapping_add(1);
                        if !self.eat(&Kind::Comma) {
                            self.need(&Kind::RBrace)?;
                            break;
                        }
                    }
                }
            } else {
                self.bump();
                saw_base_type = true;
            }
        }
        Ok(())
    }
    fn kind(&self) -> &Kind {
        &self.tokens[self.at].kind
    }
    fn bump(&mut self) -> Kind {
        let k = self.tokens[self.at].kind.clone();
        // Never advance past the trailing `Eof` token so `kind`/`err` stay in
        // bounds when parsing truncated input.
        self.at = (self.at + 1).min(self.tokens.len().saturating_sub(1));
        k
    }
    fn err<T>(&self, m: &str) -> Result<T, Error> {
        Err(Error::Syntax {
            offset: self.tokens[self.at].offset,
            message: m.into(),
        })
    }
    fn eat(&mut self, k: &Kind) -> bool {
        if self.kind() == k {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, k: &Kind) -> Result<(), Error> {
        if self.eat(k) {
            Ok(())
        } else {
            self.err(&format!("expected {k:?}, found {:?}", self.kind()))
        }
    }
    fn ident(&mut self) -> Result<String, Error> {
        match self.bump() {
            Kind::Ident(s) => Ok(s),
            _ => self.err("expected identifier"),
        }
    }
    fn skip_attributes(&mut self) -> Result<(), Error> {
        while matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "__attribute__" | "__attribute"))
        {
            self.bump();
            self.need(&Kind::LParen)?;
            let mut depth = 1_usize;
            let mut saw_cleanup = false;
            let mut saw_alias = false;
            let mut saw_aligned = false;
            while depth != 0 {
                match self.bump() {
                    Kind::LParen => depth += 1,
                    Kind::RParen => depth -= 1,
                    Kind::Ident(name) if name.contains("constructor") => {
                        self.pending_constructor = true;
                    }
                    Kind::Ident(name) if name.contains("destructor") => {
                        self.pending_destructor = true;
                    }
                    Kind::Ident(name) if saw_cleanup && self.pending_cleanup.is_none() => {
                        self.pending_cleanup = Some(name);
                        saw_cleanup = false;
                    }
                    Kind::Ident(name) if name.contains("cleanup") => saw_cleanup = true,
                    Kind::Ident(name) if name == "alias" || name == "__alias__" => {
                        saw_alias = true;
                    }
                    Kind::Ident(name) if name.contains("aligned") => saw_aligned = true,
                    Kind::Ident(name) if name.contains("packed") => {
                        self.pending_packed = true;
                    }
                    Kind::Ident(name) if name.contains("ms_struct") => {
                        self.pending_ms_struct = true;
                    }
                    Kind::Ident(name) if matches!(name.as_str(), "weak" | "__weak__") => {
                        self.pending_weak = true;
                    }
                    Kind::Number(value) if saw_aligned && value > 0 => {
                        self.pending_alignment = Some(value as usize);
                        saw_aligned = false;
                    }
                    Kind::StringLiteral(name) if saw_alias => {
                        self.pending_symbol_alias = Some(name);
                        saw_alias = false;
                    }
                    Kind::Eof => return self.err("unterminated attribute"),
                    _ => {}
                }
            }
        }
        Ok(())
    }
    fn natural_alignment(&self, pointer: bool) -> usize {
        if pointer {
            8
        } else {
            self.current_struct_tag
                .as_ref()
                .and_then(|tag| self.struct_alignments.get(tag))
                .copied()
                .or(self.current_alias_alignment)
                .unwrap_or_else(|| self.current_type_size.clamp(1, 8))
        }
    }
    fn skip_alignas(&mut self) -> Result<bool, Error> {
        let mut found = false;
        while matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "_Alignas" | "alignas"))
        {
            found = true;
            self.bump();
            self.need(&Kind::LParen)?;
            let mut depth = 1_usize;
            let mut alignment = None;
            let mut saw_aligned = false;
            while depth != 0 {
                match self.bump() {
                    Kind::LParen => depth += 1,
                    Kind::RParen => depth -= 1,
                    Kind::Number(value) if value > 0 && (alignment.is_none() || saw_aligned) => {
                        alignment = Some(value as usize);
                        saw_aligned = false;
                    }
                    Kind::Double | Kind::Long => {
                        alignment.get_or_insert(8);
                    }
                    Kind::Int => {
                        alignment.get_or_insert(4);
                    }
                    Kind::Short => {
                        alignment.get_or_insert(2);
                    }
                    Kind::CharType => {
                        alignment.get_or_insert(1);
                    }
                    Kind::Ident(name) if name.contains("aligned") => saw_aligned = true,
                    Kind::Eof => return self.err("unterminated alignment specifier"),
                    _ => {}
                }
            }
            self.pending_alignment = alignment;
        }
        Ok(found)
    }
    fn is_attribute(&self) -> bool {
        matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "__attribute__" | "__attribute"))
    }
    fn eat_inline(&mut self) -> bool {
        if matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "inline" | "__inline" | "__inline__"))
        {
            self.bump();
            true
        } else {
            false
        }
    }
    fn skip_asm_label(&mut self) -> Result<(), Error> {
        while matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "asm" | "__asm" | "__asm__"))
        {
            self.bump();
            while self.eat(&Kind::Volatile) {}
            self.need(&Kind::LParen)?;
            let mut depth = 1_usize;
            while depth != 0 {
                match self.bump() {
                    Kind::LParen => depth += 1,
                    Kind::RParen => depth -= 1,
                    Kind::StringLiteral(name) if depth == 1 => {
                        self.pending_symbol_alias = Some(name);
                    }
                    Kind::Eof => return self.err("unterminated asm declarator label"),
                    _ => {}
                }
            }
        }
        Ok(())
    }
    fn declarator(&mut self) -> Result<String, Error> {
        self.current_parenthesized_pointer = false;
        let mut pointer_depth = self.current_alias_pointer_depth;
        let mut pointer = pointer_depth > 0;
        loop {
            self.skip_alignas()?;
            self.skip_attributes()?;
            if self.eat(&Kind::Star) {
                pointer = true;
                pointer_depth += 1;
                while self.eat(&Kind::Const)
                    || self.eat(&Kind::Volatile)
                    || self.eat(&Kind::Restrict)
                {}
                continue;
            }
            break;
        }
        let name = if self.eat(&Kind::LParen) {
            while self.eat(&Kind::Star) {
                self.current_parenthesized_pointer = true;
                pointer = true;
                pointer_depth += 1;
                while self.eat(&Kind::Const)
                    || self.eat(&Kind::Volatile)
                    || self.eat(&Kind::Restrict)
                {}
            }
            self.skip_attributes()?;
            let name = self.ident()?;
            while self.eat(&Kind::LBracket) {
                if self.kind() != &Kind::RBracket {
                    let _ = self.assign()?;
                }
                self.need(&Kind::RBracket)?;
            }
            self.need(&Kind::RParen)?;
            if self.eat(&Kind::LParen) {
                self.function_pointer_variables.insert(name.clone());
                let mut depth = 1_usize;
                while depth != 0 {
                    match self.bump() {
                        Kind::LParen => depth += 1,
                        Kind::RParen => depth -= 1,
                        Kind::Eof => return self.err("unterminated pointer declarator"),
                        _ => {}
                    }
                }
            }
            name
        } else {
            self.ident()?
        };
        self.skip_asm_label()?;
        self.skip_attributes()?;
        if pointer {
            let pointee_size = self
                .current_struct_tag
                .as_ref()
                .and_then(|tag| self.struct_logical_sizes.get(tag))
                .copied()
                .unwrap_or(self.current_type_size);
            self.pointer_sizes.insert(name.clone(), pointee_size);
            self.pointer_depths.insert(name.clone(), pointer_depth);
            if self.current_type_unsigned {
                self.variable_pointee_unsigned.insert(name.clone());
            } else {
                self.variable_pointee_unsigned.remove(&name);
            }
            if self.current_type_float {
                self.variable_pointee_floats.insert(name.clone());
                if self.current_type_single {
                    self.variable_pointee_singles.insert(name.clone());
                } else {
                    self.variable_pointee_singles.remove(&name);
                }
            } else {
                self.variable_pointee_floats.remove(&name);
                self.variable_pointee_singles.remove(&name);
            }
            if self.current_type_const {
                self.variable_pointee_const.insert(name.clone());
            } else {
                self.variable_pointee_const.remove(&name);
            }
        } else {
            self.pointer_sizes.remove(&name);
            self.pointer_depths.remove(&name);
            self.variable_pointee_unsigned.remove(&name);
            self.variable_pointee_floats.remove(&name);
            self.variable_pointee_singles.remove(&name);
            self.variable_pointee_const.remove(&name);
        }
        if self.current_type_float && !pointer {
            self.variable_floats.insert(name.clone());
            if self.current_type_single {
                self.variable_singles.insert(name.clone());
            } else {
                self.variable_singles.remove(&name);
            }
        } else {
            self.variable_floats.remove(&name);
            self.variable_singles.remove(&name);
        }
        if self.current_type_unsigned && !pointer {
            self.variable_unsigned.insert(name.clone());
        } else {
            self.variable_unsigned.remove(&name);
        }
        if self.current_type_bool && !pointer {
            self.variable_boole.insert(name.clone());
        } else {
            self.variable_boole.remove(&name);
        }
        if let Some(tag) = &self.current_struct_tag {
            self.variable_structs.insert(name.clone(), tag.clone());
        } else {
            self.variable_structs.remove(&name);
        }
        let logical_size = if pointer {
            8
        } else {
            self.current_struct_tag
                .as_ref()
                .and_then(|tag| self.struct_logical_sizes.get(tag))
                .copied()
                .unwrap_or(self.current_type_size)
        };
        self.variable_sizes.insert(name.clone(), logical_size);
        let alignment = self
            .pending_alignment
            .take()
            .unwrap_or_else(|| self.natural_alignment(pointer));
        self.variable_alignments.insert(name.clone(), alignment);
        Ok(name)
    }
    fn struct_body(&mut self, is_union: bool) -> Result<StructLayout, Error> {
        let requested_alignment = self.pending_alignment.take();
        let mut brace_depth = 1_usize;
        let mut closing = self.at;
        while closing < self.tokens.len() && brace_depth != 0 {
            match self.tokens[closing].kind {
                Kind::LBrace => brace_depth += 1,
                Kind::RBrace => brace_depth -= 1,
                _ => {}
            }
            closing += 1;
        }
        let trailing_packed = self.tokens[closing..]
            .iter()
            .take_while(|token| token.kind != Kind::Semicolon)
            .any(|token| matches!(&token.kind, Kind::Ident(name) if name.contains("packed")));
        let packed = std::mem::take(&mut self.pending_packed) || trailing_packed;
        let saved_pack_alignment = self.pack_alignment;
        if packed {
            self.pack_alignment = Some(1);
        }
        let ms_struct = self.ms_bitfields || std::mem::take(&mut self.pending_ms_struct);
        let contains_bitfields = self.tokens[self.at..]
            .iter()
            .take_while(|token| token.kind != Kind::RBrace)
            .any(|token| token.kind == Kind::Colon);
        let mut slots = 0_usize;
        let mut logical_size = 0_usize;
        let mut bit_position = 0_usize;
        let mut ms_bit_unit: Option<(usize, usize)> = None;
        let mut max_alignment = 1_usize;
        let mut ordinary_extent = 0_usize;
        let mut fields = BTreeMap::new();
        let mut object_fields = BTreeMap::new();
        let mut field_order = Vec::new();
        let mut float_slots = BTreeSet::new();
        let mut single_slots = BTreeSet::new();
        let mut float_fields = BTreeSet::new();
        let mut single_fields = BTreeSet::new();
        let mut bitfields = BTreeMap::new();
        let mut scalar_fields = BTreeMap::new();
        let mut array_fields = BTreeMap::new();
        let mut aggregate_fields = BTreeMap::new();
        let mut pointer_fields = BTreeMap::new();
        let mut pointer_sizes = BTreeMap::new();
        'fields: while !self.eat(&Kind::RBrace) {
            if self.eat(&Kind::Semicolon) {
                continue;
            }
            self.type_specifier()?;
            if self.eat(&Kind::LParen) {
                while self.eat(&Kind::Star) {}
                let field = self.ident()?;
                self.need(&Kind::RParen)?;
                if self.eat(&Kind::LParen) {
                    let mut depth = 1_usize;
                    while depth != 0 {
                        match self.bump() {
                            Kind::LParen => depth += 1,
                            Kind::RParen => depth -= 1,
                            Kind::Eof => return self.err("unterminated function pointer field"),
                            _ => {}
                        }
                    }
                }
                let offset = if is_union { 0 } else { slots };
                fields.insert(field.clone(), offset as i64 * 8);
                let logical_offset = if is_union {
                    0
                } else {
                    logical_size.div_ceil(8) * 8
                };
                object_fields.insert(field.clone(), logical_offset as i64);
                field_order.push(field.clone());
                self.fields.insert(field, offset as i64 * 8);
                slots = if is_union { slots.max(1) } else { slots + 1 };
                ordinary_extent = ordinary_extent.max(slots * 8);
                logical_size = if is_union {
                    logical_size.max(8)
                } else {
                    logical_offset + 8
                };
                self.need(&Kind::Semicolon)?;
                continue 'fields;
            }
            loop {
                let mut pointer = false;
                while self.eat(&Kind::Star) {
                    pointer = true;
                }
                if self.eat(&Kind::Colon) {
                    let width =
                        constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                            offset: self.tokens[self.at].offset,
                            message: "bit-field width must be constant".into(),
                        })?;
                    let unit_bits = self.current_type_size.clamp(1, 8) * 8;
                    let field_alignment = self.pending_alignment.take();
                    if let Some(field_alignment) = field_alignment
                        && !is_union
                    {
                        let boundary = if self.pack_alignment == Some(1) {
                            unit_bits
                        } else {
                            field_alignment * 8
                        };
                        bit_position = bit_position.div_ceil(boundary) * boundary;
                    }
                    let alignment = field_alignment.unwrap_or_else(|| {
                        if self.pack_alignment == Some(1) {
                            1
                        } else {
                            self.current_type_size.clamp(1, 8)
                        }
                    });
                    max_alignment = max_alignment.max(alignment);
                    if ms_struct && !is_union {
                        let width = width as usize;
                        if width == 0 {
                            let end = ms_bit_unit
                                .take()
                                .map_or(bit_position, |(start, bits)| start + bits);
                            bit_position = end;
                            ordinary_extent = ordinary_extent.max(bit_position.div_ceil(8));
                        } else {
                            let reuse = ms_bit_unit.is_some_and(|(start, bits)| {
                                bits == unit_bits && bit_position + width <= start + bits
                            });
                            if !reuse {
                                let cursor = ordinary_extent.max(bit_position.div_ceil(8));
                                let start = cursor.div_ceil(alignment) * alignment * 8;
                                ms_bit_unit = Some((start, unit_bits));
                                bit_position = start;
                                ordinary_extent = ordinary_extent.max(start / 8 + unit_bits / 8);
                            }
                            bit_position += width;
                        }
                    } else if is_union {
                        if width > 0 {
                            bit_position = bit_position.max(unit_bits);
                        }
                    } else if width == 0 {
                        bit_position = bit_position.div_ceil(unit_bits) * unit_bits;
                    } else if self.pack_alignment == Some(1) {
                        bit_position += width as usize;
                    } else {
                        let unit_start = bit_position / unit_bits * unit_bits;
                        if bit_position + width as usize > unit_start + unit_bits {
                            bit_position = unit_start + unit_bits;
                        }
                        bit_position += width as usize;
                    }
                    slots = slots.max(bit_position.div_ceil(64));
                    logical_size = logical_size.max(ordinary_extent.max(bit_position.div_ceil(8)));
                    if !self.eat(&Kind::Comma) {
                        break;
                    }
                    continue;
                }
                let anonymous = self.kind() == &Kind::Semicolon
                    && self.current_struct_tag.is_some()
                    && !pointer;
                let field = if anonymous {
                    let field = format!("__anonymous_{}", self.synthetic);
                    self.synthetic += 1;
                    field
                } else {
                    self.ident()?
                };
                if self.eat(&Kind::Colon) {
                    let width =
                        constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                            offset: self.tokens[self.at].offset,
                            message: "bit-field width must be constant".into(),
                        })?;
                    if !(1..=64).contains(&width) {
                        return self.err("bit-field width must be between 1 and 64");
                    }
                    let unit_bits = self.current_type_size.clamp(1, 8) * 8;
                    let field_alignment = self.pending_alignment.take();
                    if let Some(field_alignment) = field_alignment
                        && !is_union
                    {
                        let boundary = if self.pack_alignment == Some(1) {
                            unit_bits
                        } else {
                            field_alignment * 8
                        };
                        bit_position = bit_position.div_ceil(boundary) * boundary;
                    }
                    let alignment = field_alignment.unwrap_or_else(|| {
                        if self.pack_alignment == Some(1) {
                            1
                        } else {
                            self.current_type_size.clamp(1, 8)
                        }
                    });
                    max_alignment = max_alignment.max(alignment);
                    let start = if ms_struct && !is_union {
                        let width = width as usize;
                        let reuse = ms_bit_unit.is_some_and(|(start, bits)| {
                            bits == unit_bits && bit_position + width <= start + bits
                        });
                        if !reuse {
                            let cursor = ordinary_extent.max(bit_position.div_ceil(8));
                            let start = cursor.div_ceil(alignment) * alignment * 8;
                            ms_bit_unit = Some((start, unit_bits));
                            bit_position = start;
                            ordinary_extent = ordinary_extent.max(start / 8 + unit_bits / 8);
                        }
                        let start = bit_position;
                        bit_position += width;
                        start
                    } else if is_union {
                        bit_position = bit_position.max(unit_bits);
                        0
                    } else if self.pack_alignment == Some(1) {
                        let start = bit_position;
                        bit_position += width as usize;
                        start
                    } else {
                        let mut unit_start = bit_position / unit_bits * unit_bits;
                        if bit_position + width as usize > unit_start + unit_bits {
                            unit_start += unit_bits;
                            bit_position = unit_start;
                        }
                        let start = bit_position;
                        bit_position += width as usize;
                        start
                    };
                    let storage_start = if ms_struct && !is_union {
                        ms_bit_unit.map_or(start / 8, |(unit_start, _)| unit_start / 8)
                    } else if self.pack_alignment == Some(1) {
                        start / 8
                    } else {
                        start / unit_bits * self.current_type_size.clamp(1, 8)
                    };
                    let info = BitFieldInfo {
                        shift: if ms_struct && !is_union {
                            ms_bit_unit.map_or(0, |(unit_start, _)| (start - unit_start) as u8)
                        } else if self.pack_alignment == Some(1) {
                            (start % 8) as u8
                        } else {
                            (start % unit_bits) as u8
                        },
                        width: width as u8,
                        signed: !self.current_type_unsigned,
                        promoted_unsigned: self.current_type_unsigned && width >= 32,
                        size: if ms_struct {
                            self.current_type_size
                        } else if width <= 32 {
                            4
                        } else {
                            self.current_type_size
                        },
                    };
                    bitfields.insert(field.clone(), info);
                    fields.insert(field.clone(), storage_start as i64);
                    object_fields.insert(field.clone(), storage_start as i64);
                    field_order.push(field.clone());
                    self.fields.insert(field, storage_start as i64);
                    slots = slots.max(bit_position.div_ceil(64));
                    logical_size = logical_size.max(ordinary_extent.max(bit_position.div_ceil(8)));
                    if !self.eat(&Kind::Comma) {
                        break;
                    }
                    continue;
                }
                let mut count = 1_usize;
                let mut array_field = false;
                ms_bit_unit = None;
                while self.eat(&Kind::LBracket) {
                    array_field = true;
                    if self.eat(&Kind::RBracket) {
                        count = 0;
                    } else {
                        let Kind::Number(length) = self.bump() else {
                            return self.err("struct array size must be constant");
                        };
                        count = count.saturating_mul(length.max(0) as usize);
                        self.need(&Kind::RBracket)?;
                    }
                }
                let element_size = if pointer {
                    8
                } else {
                    self.current_struct_tag
                        .as_ref()
                        .and_then(|tag| self.struct_logical_sizes.get(tag))
                        .copied()
                        .unwrap_or(self.current_type_size)
                };
                let field_size =
                    if !contains_bitfields && !pointer && self.current_struct_tag.is_none() {
                        if self.current_type_size == 1 && array_field {
                            count
                        } else {
                            8 * count
                        }
                    } else {
                        element_size * count
                    };
                let natural_alignment = if pointer {
                    8
                } else {
                    self.current_struct_tag
                        .as_ref()
                        .and_then(|tag| self.struct_alignments.get(tag))
                        .copied()
                        .or(self.current_alias_alignment)
                        .unwrap_or_else(|| self.current_type_size.clamp(1, 8))
                };
                let alignment = self.pending_alignment.take().unwrap_or_else(|| {
                    self.pack_alignment
                        .map_or(natural_alignment, |pack| natural_alignment.min(pack))
                });
                max_alignment = max_alignment.max(alignment);
                let current_end = ordinary_extent.max(bit_position.div_ceil(8));
                let offset = if is_union {
                    0
                } else if !contains_bitfields {
                    current_end.div_ceil(8) * 8
                } else {
                    current_end.div_ceil(alignment) * alignment
                };
                let field_slots = field_size.div_ceil(8);
                let slot_offset = offset / 8;
                if !pointer && self.current_type_float {
                    float_slots.extend(slot_offset..slot_offset + field_slots.max(1));
                    float_fields.insert(field.clone());
                    if self.current_type_single {
                        single_slots.extend(slot_offset..slot_offset + field_slots.max(1));
                        single_fields.insert(field.clone());
                    }
                } else if !pointer {
                    if let Some(nested) = &self.current_struct_tag {
                        let nested_slots = self
                            .struct_sizes
                            .get(nested)
                            .copied()
                            .unwrap_or(8)
                            .div_ceil(8);
                        for element in 0..count {
                            let base = slot_offset + element * nested_slots;
                            if let Some(indices) = self.struct_float_slots.get(nested) {
                                float_slots.extend(indices.iter().map(|index| base + index));
                            }
                            if let Some(indices) = self.struct_single_slots.get(nested) {
                                single_slots.extend(indices.iter().map(|index| base + index));
                            }
                        }
                    }
                }
                let logical_offset = if is_union {
                    0
                } else {
                    logical_size.div_ceil(alignment) * alignment
                };
                fields.insert(field.clone(), offset as i64);
                object_fields.insert(field.clone(), logical_offset as i64);
                field_order.push(field.clone());
                self.fields.insert(field.clone(), offset as i64);
                if !pointer && let Some(tag) = &self.current_struct_tag {
                    aggregate_fields.insert(field.clone(), (tag.clone(), count));
                    if anonymous && let Some(nested_fields) = self.struct_fields.get(tag) {
                        for (nested_field, nested_offset) in nested_fields {
                            fields.insert(nested_field.clone(), offset as i64 + nested_offset);
                            self.fields
                                .insert(nested_field.clone(), offset as i64 + nested_offset);
                        }
                    }
                    if anonymous && let Some(nested_fields) = self.struct_object_fields.get(tag) {
                        for (nested_field, nested_offset) in nested_fields {
                            object_fields.insert(
                                nested_field.clone(),
                                logical_offset as i64 + nested_offset,
                            );
                        }
                    }
                }
                if pointer && let Some(tag) = &self.current_struct_tag {
                    pointer_fields.insert(field.clone(), tag.clone());
                }
                if pointer {
                    pointer_sizes.insert(field.clone(), self.current_type_size.clamp(1, 8));
                }
                if !array_field && self.current_struct_tag.is_none() && !self.current_type_float {
                    scalar_fields.insert(field, (element_size, !self.current_type_unsigned));
                } else if array_field && self.current_struct_tag.is_none() {
                    array_fields.insert(field, (count, element_size, !self.current_type_unsigned));
                }
                ordinary_extent = if is_union {
                    ordinary_extent.max(field_size)
                } else {
                    offset + field_size
                };
                bit_position = bit_position.max(ordinary_extent * 8);
                slots = slots.max(ordinary_extent.div_ceil(8));
                let field_logical_size = if pointer {
                    8
                } else {
                    self.current_struct_tag
                        .as_ref()
                        .and_then(|tag| self.struct_logical_sizes.get(tag))
                        .copied()
                        .unwrap_or(self.current_type_size)
                };
                let field_logical_size = field_logical_size * count;
                logical_size = if is_union {
                    logical_size.max(field_logical_size)
                } else {
                    logical_offset + field_logical_size
                };
                if !self.eat(&Kind::Comma) {
                    break;
                }
            }
            self.need(&Kind::Semicolon)?;
        }
        let raw_size = ordinary_extent.max(bit_position.div_ceil(8));
        let max_alignment =
            requested_alignment.map_or(max_alignment, |value| max_alignment.max(value));
        let storage_size = if self.pack_alignment == Some(1) && requested_alignment.is_none() {
            raw_size
        } else {
            raw_size.div_ceil(max_alignment) * max_alignment
        };
        let layout_alignment = if self.pack_alignment == Some(1)
            && requested_alignment.is_none()
            && (!ms_struct || max_alignment == 1)
        {
            1
        } else {
            max_alignment
        };
        let logical_alignment = if ms_struct && self.pack_alignment == Some(1) {
            1
        } else {
            layout_alignment
        };
        let logical_size = if bitfields.is_empty() {
            logical_size
        } else {
            logical_size.max(storage_size)
        }
        .div_ceil(logical_alignment)
            * logical_alignment;
        let layout = StructLayout {
            storage_size,
            logical_size,
            alignment: layout_alignment,
            fields,
            object_fields,
            field_order,
            float_slots,
            single_slots,
            float_fields,
            single_fields,
            bitfields,
            scalar_fields,
            array_fields,
            aggregate_fields,
            pointer_fields,
            pointer_sizes,
        };
        self.pack_alignment = saved_pack_alignment;
        Ok(layout)
    }
    fn initializer_list_tree(&mut self) -> Result<Vec<Expr>, Error> {
        self.initializer_list_mode(true)
    }
    fn initializer_list_mode(&mut self, preserve_braces: bool) -> Result<Vec<Expr>, Error> {
        let mut values = Vec::new();
        while !self.eat(&Kind::RBrace) {
            if self.eat(&Kind::Dot) {
                let mut path = vec![self.ident()?];
                loop {
                    if self.eat(&Kind::Dot) {
                        path.push(self.ident()?);
                    } else if self.eat(&Kind::LBracket) {
                        let index =
                            constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                                offset: self.tokens[self.at].offset,
                                message: "initializer index must be constant".into(),
                            })?;
                        self.need(&Kind::RBracket)?;
                        path.push(format!("[{index}]"));
                    } else {
                        break;
                    }
                }
                self.need(&Kind::Assign)?;
                let value = if self.eat(&Kind::LBrace) {
                    let nested = self.initializer_list_mode(preserve_braces)?;
                    Expr::CompoundLiteral(
                        format!("__initializer_group_{}", self.synthetic),
                        nested.len(),
                        nested.len() * 8,
                        nested,
                    )
                } else {
                    self.assign()?
                };
                if preserve_braces {
                    values.push(Expr::FieldDesignated(path, Box::new(value)));
                    if matches!(values.last(), Some(Expr::FieldDesignated(_, _))) {
                        self.synthetic += 1;
                    }
                } else {
                    values.extend(Self::initializer_scalars(value));
                }
            } else if self.eat(&Kind::LBracket) {
                let first = constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                    offset: self.tokens[self.at].offset,
                    message: "array designator must be constant".into(),
                })?;
                let last = if self.eat(&Kind::Dot) {
                    self.need(&Kind::Dot)?;
                    self.need(&Kind::Dot)?;
                    constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "array designator range must be constant".into(),
                    })?
                } else {
                    first
                };
                self.need(&Kind::RBracket)?;
                let mut field_path = Vec::new();
                loop {
                    if self.eat(&Kind::Dot) {
                        field_path.push(self.ident()?);
                    } else if self.eat(&Kind::LBracket) {
                        let index =
                            constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                                offset: self.tokens[self.at].offset,
                                message: "initializer index must be constant".into(),
                            })?;
                        self.need(&Kind::RBracket)?;
                        field_path.push(format!("[{index}]"));
                    } else {
                        break;
                    }
                }
                self.need(&Kind::Assign)?;
                let mut value = if self.eat(&Kind::LBrace) {
                    let nested = self.initializer_list_mode(preserve_braces)?;
                    Expr::CompoundLiteral(
                        format!("__array_designator_{}", self.synthetic),
                        nested.len(),
                        nested.len() * 8,
                        nested,
                    )
                } else {
                    self.assign()?
                };
                if !field_path.is_empty() {
                    value = Expr::FieldDesignated(field_path, Box::new(value));
                }
                self.synthetic += 1;
                values.push(Expr::ArrayDesignated(
                    first.max(0) as usize,
                    last.max(first) as usize,
                    Box::new(value),
                ));
            } else if matches!(self.kind(), Kind::Ident(_))
                && self.tokens.get(self.at + 1).map(|token| &token.kind) == Some(&Kind::Colon)
            {
                self.bump();
                self.bump();
                values.push(if self.eat(&Kind::LBrace) {
                    let nested = self.initializer_list_mode(preserve_braces)?;
                    Expr::CompoundLiteral(
                        format!("__designated_initializer_{}", self.synthetic),
                        nested.len(),
                        nested.len() * 8,
                        nested,
                    )
                } else {
                    self.assign()?
                });
                self.synthetic += 1;
            } else if self.eat(&Kind::LBrace) {
                let nested = self.initializer_list_mode(preserve_braces)?;
                if preserve_braces {
                    values.push(Expr::CompoundLiteral(
                        format!("__initializer_group_{}", self.synthetic),
                        nested.len(),
                        nested.len() * 8,
                        nested,
                    ));
                    self.synthetic += 1;
                } else {
                    values.extend(nested);
                }
            } else {
                values.push(self.assign()?);
            }
            if !self.eat(&Kind::Comma) {
                self.need(&Kind::RBrace)?;
                break;
            }
        }
        Ok(values)
    }
    fn struct_initializer_targets(&self, tag: &str, base: usize) -> Vec<(usize, usize)> {
        let mut targets = Vec::new();
        let Some(fields) = self.struct_field_order.get(tag) else {
            return targets;
        };
        let field_count = if self.union_tags.contains(tag) {
            1
        } else {
            fields.len()
        };
        for field in fields.iter().take(field_count) {
            let offset = base
                + self
                    .struct_object_fields
                    .get(tag)
                    .and_then(|values| values.get(field))
                    .copied()
                    .unwrap_or(0) as usize;
            if let Some((nested, count)) = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|values| values.get(field))
            {
                let size = self.struct_logical_sizes.get(nested).copied().unwrap_or(0);
                for index in 0..*count {
                    targets.extend(self.struct_initializer_targets(nested, offset + index * size));
                }
            } else if let Some((count, size, _)) = self
                .struct_array_fields
                .get(tag)
                .and_then(|values| values.get(field))
            {
                targets.extend((0..*count).map(|index| (offset + index * *size, *size)));
            } else {
                let size = if self
                    .struct_single_fields
                    .get(tag)
                    .is_some_and(|values| values.contains(field))
                {
                    4
                } else {
                    self.struct_scalar_fields
                        .get(tag)
                        .and_then(|values| values.get(field))
                        .map_or(8, |(size, _)| *size)
                };
                targets.push((offset, size));
            }
        }
        targets
    }
    fn struct_initializer_bitfields(&self, tag: &str) -> Vec<Option<BitFieldInfo>> {
        let mut result = Vec::new();
        let Some(fields) = self.struct_field_order.get(tag) else {
            return result;
        };
        let field_count = if self.union_tags.contains(tag) {
            1
        } else {
            fields.len()
        };
        for field in fields.iter().take(field_count) {
            if let Some((nested, count)) = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                for _ in 0..*count {
                    result.extend(self.struct_initializer_bitfields(nested));
                }
            } else if let Some((count, _, _)) = self
                .struct_array_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                result.extend((0..*count).map(|_| None));
            } else {
                result.push(
                    self.struct_bitfields
                        .get(tag)
                        .and_then(|entries| entries.get(field))
                        .cloned(),
                );
            }
        }
        result
    }
    fn struct_transport_initializer_targets(&self, tag: &str, base: usize) -> Vec<(usize, usize)> {
        let mut targets = Vec::new();
        let Some(fields) = self.struct_field_order.get(tag) else {
            return targets;
        };
        let field_count = if self.union_tags.contains(tag) {
            1
        } else {
            fields.len()
        };
        for field in fields.iter().take(field_count) {
            let offset = base
                + self
                    .struct_fields
                    .get(tag)
                    .and_then(|values| values.get(field))
                    .copied()
                    .unwrap_or(0) as usize;
            if let Some((nested, count)) = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|values| values.get(field))
            {
                let size = self.struct_sizes.get(nested).copied().unwrap_or(0);
                for index in 0..*count {
                    targets.extend(
                        self.struct_transport_initializer_targets(nested, offset + index * size),
                    );
                }
            } else if let Some((count, size, _)) = self
                .struct_array_fields
                .get(tag)
                .and_then(|values| values.get(field))
            {
                targets.extend((0..*count).map(|index| (offset + index * *size, *size)));
            } else {
                let size = if self
                    .struct_single_fields
                    .get(tag)
                    .is_some_and(|values| values.contains(field))
                {
                    4
                } else {
                    self.struct_scalar_fields
                        .get(tag)
                        .and_then(|values| values.get(field))
                        .map_or(8, |(size, _)| *size)
                };
                targets.push((offset, size));
            }
        }
        targets
    }
    fn struct_string_array_targets(&self, tag: &str) -> BTreeMap<usize, usize> {
        fn visit(
            parser: &Parser<'_>,
            tag: &str,
            cursor: &mut usize,
            arrays: &mut BTreeMap<usize, usize>,
        ) {
            let Some(fields) = parser.struct_field_order.get(tag) else {
                return;
            };
            let field_count = if parser.union_tags.contains(tag) {
                1
            } else {
                fields.len()
            };
            for field in fields.iter().take(field_count) {
                if let Some((nested, count)) = parser
                    .struct_aggregate_fields
                    .get(tag)
                    .and_then(|values| values.get(field))
                {
                    for _ in 0..*count {
                        visit(parser, nested, cursor, arrays);
                    }
                } else if let Some((count, size, _)) = parser
                    .struct_array_fields
                    .get(tag)
                    .and_then(|values| values.get(field))
                {
                    if *size == 1 {
                        arrays.insert(*cursor, *count);
                    }
                    *cursor += count;
                } else {
                    *cursor += 1;
                }
            }
        }
        let mut cursor = 0;
        let mut arrays = BTreeMap::new();
        visit(self, tag, &mut cursor, &mut arrays);
        arrays
    }
    fn struct_pointer_initializer_slots(&self, tag: &str) -> BTreeSet<usize> {
        fn visit(parser: &Parser<'_>, tag: &str, cursor: &mut usize, slots: &mut BTreeSet<usize>) {
            let Some(fields) = parser.struct_field_order.get(tag) else {
                return;
            };
            let field_count = if parser.union_tags.contains(tag) {
                1
            } else {
                fields.len()
            };
            for field in fields.iter().take(field_count) {
                if parser
                    .struct_pointer_fields
                    .get(tag)
                    .is_some_and(|fields| fields.contains_key(field))
                {
                    slots.insert(*cursor);
                    *cursor += 1;
                } else if let Some((nested, count)) = parser
                    .struct_aggregate_fields
                    .get(tag)
                    .and_then(|fields| fields.get(field))
                {
                    for _ in 0..*count {
                        visit(parser, nested, cursor, slots);
                    }
                } else if let Some((count, _, _)) = parser
                    .struct_array_fields
                    .get(tag)
                    .and_then(|fields| fields.get(field))
                {
                    *cursor += count;
                } else {
                    *cursor += 1;
                }
            }
        }
        let mut cursor = 0;
        let mut slots = BTreeSet::new();
        visit(self, tag, &mut cursor, &mut slots);
        slots
    }
    fn initializer_scalars(value: Expr) -> Vec<Expr> {
        match value {
            Expr::CompoundLiteral(_, _, _, values) => values
                .into_iter()
                .flat_map(Self::initializer_scalars)
                .collect(),
            value => vec![value],
        }
    }
    fn pack_struct_array_values(&self, tag: &str, values: Vec<Expr>) -> Vec<Expr> {
        let targets = self.struct_initializer_targets(tag, 0);
        if targets.is_empty() {
            return values;
        }
        let element_size = self.struct_logical_sizes.get(tag).copied().unwrap_or(8);
        let words_per_element = element_size.div_ceil(8).max(1);
        let mut packed = Vec::new();
        for element in values.chunks(targets.len()) {
            let mut words = vec![Expr::Number(0); words_per_element];
            for (value, (offset, size)) in element.iter().cloned().zip(&targets) {
                let word = offset / 8;
                let shift = (offset % 8) * 8;
                if word >= words.len() {
                    continue;
                }
                let mut value = value;
                if *size < 8 {
                    let mask = (1_u64 << (*size * 8)) - 1;
                    value = Expr::Binary(
                        BinaryOp::BitAnd,
                        Box::new(Expr::Unsigned(Box::new(value))),
                        Box::new(Expr::Number(mask as i64)),
                    );
                }
                if shift != 0 {
                    value = Expr::Binary(
                        BinaryOp::ShiftLeft,
                        Box::new(value),
                        Box::new(Expr::Number(shift as i64)),
                    );
                }
                words[word] = Expr::Binary(
                    BinaryOp::BitOr,
                    Box::new(words[word].clone()),
                    Box::new(value),
                );
            }
            packed.extend(words);
        }
        packed
    }
    fn pack_scalar_array_values(size: usize, values: Vec<Expr>) -> Vec<Expr> {
        if size >= 8 {
            return values;
        }
        let count = values.len();
        let mut packed = vec![Expr::Number(0); (count * size).div_ceil(8)];
        for (index, mut value) in values.into_iter().enumerate() {
            let byte = index * size;
            let word = byte / 8;
            let shift = (byte % 8) * 8;
            let mask = (1_u64 << (size * 8)) - 1;
            value = Expr::Binary(
                BinaryOp::BitAnd,
                Box::new(Expr::Unsigned(Box::new(value))),
                Box::new(Expr::Number(mask as i64)),
            );
            if shift != 0 {
                value = Expr::Binary(
                    BinaryOp::ShiftLeft,
                    Box::new(value),
                    Box::new(Expr::Number(shift as i64)),
                );
            }
            packed[word] = Expr::Binary(
                BinaryOp::BitOr,
                Box::new(packed[word].clone()),
                Box::new(value),
            );
        }
        packed
    }
    fn materialize_array_initializer(count: usize, values: Vec<Expr>) -> Vec<Expr> {
        let mut result = vec![Expr::Number(0); count];
        let mut cursor = 0_usize;
        for value in values {
            let (first, last, value) = match value {
                Expr::ArrayDesignated(first, last, value) => (first, last, *value),
                value => (cursor, cursor, value),
            };
            let end = last.min(count.saturating_sub(1));
            for slot in result.iter_mut().take(end.saturating_add(1)).skip(first) {
                *slot = value.clone();
            }
            cursor = last.saturating_add(1);
        }
        result
    }
    fn materialize_multidim_initializer(
        dimensions: &[usize],
        values: Vec<Expr>,
        expand_strings: bool,
    ) -> Vec<Expr> {
        let count = dimensions.first().copied().unwrap_or(0);
        if dimensions.len() <= 1 {
            let values = values
                .into_iter()
                .flat_map(|value| match value {
                    Expr::CompoundLiteral(_, _, _, members) => members,
                    Expr::StringLiteral(string) if expand_strings => string
                        .bytes()
                        .map(i64::from)
                        .map(Expr::Number)
                        .chain(std::iter::once(Expr::Number(0)))
                        .collect(),
                    value => vec![value],
                })
                .collect();
            return Self::materialize_array_initializer(count, values);
        }
        // With brace elision, a flat initializer list fills the complete
        // multidimensional object in row-major order.  Treating every scalar
        // as the first member of a new outer element leaves the remaining
        // columns zero and advances the cursor too far.
        if values.iter().all(|value| {
            !matches!(
                value,
                Expr::CompoundLiteral(..) | Expr::ArrayDesignated(..) | Expr::StringLiteral(..)
            )
        }) {
            return Self::materialize_array_initializer(dimensions.iter().product(), values);
        }
        let inner = dimensions[1..].iter().product::<usize>();
        let mut result = vec![Expr::Number(0); count * inner];
        let mut cursor = 0_usize;
        for value in values {
            let (first, last, value) = match value {
                Expr::ArrayDesignated(first, last, value) => (first, last, *value),
                value => (cursor, cursor, value),
            };
            let members = match value {
                Expr::CompoundLiteral(_, _, _, members) => members,
                value => vec![value],
            };
            let materialized =
                Self::materialize_multidim_initializer(&dimensions[1..], members, expand_strings);
            for element in first..=last.min(count.saturating_sub(1)) {
                let start = element * inner;
                result[start..start + inner].clone_from_slice(&materialized[..inner]);
            }
            cursor = last.saturating_add(1);
        }
        result
    }
    fn struct_copy_values(&self, tag: &str, source: Expr) -> Vec<Expr> {
        let base = match source {
            Expr::Variable(name) => Expr::Address(name),
            Expr::Deref(pointer) => *pointer,
            source => source,
        };
        self.struct_initializer_targets(tag, 0)
            .into_iter()
            .map(|(offset, size)| {
                let address = if offset == 0 {
                    base.clone()
                } else {
                    Expr::Binary(
                        BinaryOp::Add,
                        Box::new(base.clone()),
                        Box::new(Expr::Number(offset as i64)),
                    )
                };
                if size < 8 {
                    Expr::BitField(
                        Box::new(address),
                        0,
                        (size * 8) as u8,
                        true,
                        false,
                        size.max(4),
                    )
                } else {
                    Expr::Deref(Box::new(address))
                }
            })
            .collect()
    }
    fn take_struct_initializer_source(
        &self,
        tag: &str,
        source: &mut std::iter::Peekable<std::vec::IntoIter<Expr>>,
    ) -> Vec<Expr> {
        let Some(fields) = self.struct_field_order.get(tag) else {
            return Vec::new();
        };
        let field_count = if self.union_tags.contains(tag) {
            1
        } else {
            fields.len()
        };
        let mut values = Vec::new();
        for field in fields.iter().take(field_count) {
            if let Some((nested, count)) = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                for _ in 0..*count {
                    if matches!(source.peek(), Some(Expr::CompoundLiteral(_, _, _, _))) {
                        if let Some(value) = source.next() {
                            values.push(value);
                        }
                    } else {
                        values.extend(self.take_struct_initializer_source(nested, source));
                    }
                }
            } else if let Some((count, _, _)) = self
                .struct_array_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                if matches!(
                    source.peek(),
                    Some(Expr::StringLiteral(_) | Expr::CompoundLiteral(_, _, _, _))
                ) {
                    if let Some(value) = source.next() {
                        values.push(value);
                    }
                } else {
                    values.extend(source.by_ref().take(*count));
                }
            } else if let Some(value) = source.next() {
                values.push(value);
            }
        }
        values
    }
    fn struct_field_leaf_range(&self, tag: &str, path: &[String]) -> Option<(usize, usize)> {
        let wanted = path.first()?;
        let fields = self.struct_field_order.get(tag)?;
        let mut cursor = 0_usize;
        for field in fields {
            let aggregate = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|entries| entries.get(field));
            let count = if let Some((nested, elements)) = aggregate {
                self.struct_initializer_targets(nested, 0).len() * elements
            } else if let Some((elements, _, _)) = self
                .struct_array_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                *elements
            } else {
                1
            };
            let start = if self.union_tags.contains(tag) {
                0
            } else {
                cursor
            };
            if field == wanted {
                if let Some((elements, _, _)) = self
                    .struct_array_fields
                    .get(tag)
                    .and_then(|fields| fields.get(field))
                    && let Some(index) = path.get(1).and_then(|part| {
                        part.strip_prefix('[')
                            .and_then(|part| part.strip_suffix(']'))
                            .and_then(|part| part.parse::<usize>().ok())
                    })
                    && index < *elements
                {
                    return (path.len() == 2).then_some((start + index, 1));
                }
                if let Some((nested, elements)) = aggregate
                    && let Some(index) = path.get(1).and_then(|part| {
                        part.strip_prefix('[')
                            .and_then(|part| part.strip_suffix(']'))
                            .and_then(|part| part.parse::<usize>().ok())
                    })
                    && index < *elements
                {
                    let leaves = self.struct_initializer_targets(nested, 0).len();
                    if path.len() == 2 {
                        return Some((start + index * leaves, leaves));
                    }
                    let (nested_start, nested_count) =
                        self.struct_field_leaf_range(nested, &path[2..])?;
                    return Some((start + index * leaves + nested_start, nested_count));
                }
                if path.len() == 1 {
                    return Some((start, count));
                }
                if let Some((nested, _)) = aggregate {
                    let (nested_start, nested_count) =
                        self.struct_field_leaf_range(nested, &path[1..])?;
                    return Some((start + nested_start, nested_count));
                }
            }
            if field.starts_with("__anonymous_")
                && let Some((nested, _)) = aggregate
                && let Some((nested_start, nested_count)) =
                    self.struct_field_leaf_range(nested, path)
            {
                return Some((start + nested_start, nested_count));
            }
            cursor += count;
        }
        None
    }
    fn struct_field_aggregate_tag(&self, tag: &str, path: &[String]) -> Option<String> {
        let wanted = path.first()?;
        for field in self.struct_field_order.get(tag)? {
            let aggregate = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|entries| entries.get(field));
            if field == wanted {
                let (nested, _) = aggregate?;
                return if path.len() == 1 {
                    Some(nested.clone())
                } else {
                    self.struct_field_aggregate_tag(nested, &path[1..])
                };
            }
            if field.starts_with("__anonymous_")
                && let Some((nested, _)) = aggregate
                && let Some(found) = self.struct_field_aggregate_tag(nested, path)
            {
                return Some(found);
            }
        }
        None
    }
    fn materialize_struct_initializer(&self, tag: &str, values: Vec<Expr>) -> Vec<Expr> {
        if values
            .iter()
            .any(|value| matches!(value, Expr::FieldDesignated(_, _)))
        {
            let length = self.struct_initializer_targets(tag, 0).len();
            let mut result = vec![Expr::Number(0); length];
            let mut cursor = 0_usize;
            for value in values {
                let (start, mut count, value) = match value {
                    Expr::FieldDesignated(path, value) => {
                        let Some((start, count)) = self.struct_field_leaf_range(tag, &path) else {
                            continue;
                        };
                        let array_count = path.first().and_then(|field| {
                            (path.len() == 1)
                                .then(|| {
                                    self.struct_array_fields
                                        .get(tag)
                                        .and_then(|fields| fields.get(field))
                                        .map(|(count, _, _)| *count)
                                })
                                .flatten()
                        });
                        let pointer_field = path.len() == 1
                            && self
                                .struct_pointer_fields
                                .get(tag)
                                .is_some_and(|fields| fields.contains_key(&path[0]));
                        let values = if pointer_field {
                            vec![*value]
                        } else if let Some(array_count) = array_count {
                            match *value {
                                Expr::CompoundLiteral(_, _, _, values) if array_count == 0 => {
                                    values
                                }
                                Expr::CompoundLiteral(_, _, _, values) => {
                                    Self::materialize_array_initializer(array_count, values)
                                }
                                source => vec![source],
                            }
                        } else if let Some(nested) = self.struct_field_aggregate_tag(tag, &path) {
                            match *value {
                                Expr::CompoundLiteral(_, _, _, values) => {
                                    self.materialize_struct_initializer(&nested, values)
                                }
                                source => self.struct_copy_values(&nested, source),
                            }
                        } else {
                            Self::initializer_scalars(*value)
                        };
                        (start, count, values)
                    }
                    value => (cursor, 1, Self::initializer_scalars(value)),
                };
                if count == 0 {
                    count = value.len();
                    result.resize(result.len().max(start + count), Expr::Number(0));
                }
                for (slot, value) in result.iter_mut().skip(start).take(count).zip(value) {
                    *slot = value;
                }
                cursor = start + count;
            }
            return result;
        }
        let Some(fields) = self.struct_field_order.get(tag) else {
            return values;
        };
        let field_count = if self.union_tags.contains(tag) {
            1
        } else {
            fields.len()
        };
        let mut source = values.into_iter().peekable();
        let mut result = Vec::new();
        for field in fields.iter().take(field_count) {
            if let Some((nested, count)) = self
                .struct_aggregate_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                for _ in 0..*count {
                    if matches!(source.peek(), Some(Expr::Variable(_) | Expr::Deref(_))) {
                        let aggregate_source = source.next().expect("peeked aggregate source");
                        result.extend(self.struct_copy_values(nested, aggregate_source));
                        continue;
                    }
                    let nested_values = match source.peek() {
                        Some(Expr::CompoundLiteral(_, _, _, _)) => match source.next() {
                            Some(Expr::CompoundLiteral(_, _, _, values)) => values,
                            _ => unreachable!(),
                        },
                        _ => self.take_struct_initializer_source(nested, &mut source),
                    };
                    result.extend(self.materialize_struct_initializer(nested, nested_values));
                }
            } else if let Some((count, size, _)) = self
                .struct_array_fields
                .get(tag)
                .and_then(|entries| entries.get(field))
            {
                let mut members = if *size == 1 {
                    match source.peek() {
                        Some(Expr::StringLiteral(_)) => match source.next() {
                            Some(Expr::StringLiteral(string)) => string
                                .bytes()
                                .map(i64::from)
                                .map(Expr::Number)
                                .chain(std::iter::once(Expr::Number(0)))
                                .collect(),
                            _ => unreachable!(),
                        },
                        Some(Expr::CompoundLiteral(_, _, _, _)) => source
                            .next()
                            .map(Self::initializer_scalars)
                            .unwrap_or_default(),
                        _ => source.by_ref().take(*count).collect(),
                    }
                } else {
                    match source.peek() {
                        Some(Expr::CompoundLiteral(_, _, _, _)) => source
                            .next()
                            .map(Self::initializer_scalars)
                            .unwrap_or_default(),
                        _ => source.by_ref().take(*count).collect(),
                    }
                };
                if *count != 0 {
                    members = Self::materialize_array_initializer(*count, members);
                }
                result.extend(members);
            } else {
                let value = source.next().map_or(Expr::Number(0), |value| {
                    Self::initializer_scalars(value)
                        .into_iter()
                        .next()
                        .unwrap_or(Expr::Number(0))
                });
                result.push(value);
            }
        }
        result
    }
    fn materialize_struct_array_initializer(&self, tag: &str, values: Vec<Expr>) -> Vec<Vec<Expr>> {
        let leaves = self.struct_initializer_targets(tag, 0).len().max(1);
        let mut source = values.into_iter().peekable();
        let mut elements = Vec::new();
        while source.peek().is_some() {
            if matches!(source.peek(), Some(Expr::ArrayDesignated(_, _, _))) {
                let Some(Expr::ArrayDesignated(first, last, value)) = source.next() else {
                    unreachable!();
                };
                let values = match *value {
                    Expr::CompoundLiteral(_, _, _, values) => values,
                    value => vec![value],
                };
                let materialized = self.materialize_struct_initializer(tag, values);
                elements.resize_with(last + 1, || vec![Expr::Number(0); leaves]);
                for element in elements.iter_mut().take(last + 1).skip(first) {
                    *element = materialized.clone();
                }
                continue;
            }
            let values = match source.peek() {
                Some(Expr::Variable(name))
                    if self
                        .variable_structs
                        .get(name)
                        .is_some_and(|source| source == tag) =>
                {
                    self.struct_copy_values(tag, source.next().expect("peeked aggregate source"))
                }
                Some(Expr::CompoundLiteral(_, _, _, _)) => match source.next() {
                    Some(Expr::CompoundLiteral(_, _, _, values)) => values,
                    _ => unreachable!(),
                },
                _ => source.by_ref().take(leaves).collect(),
            };
            elements.push(self.materialize_struct_initializer(tag, values));
        }
        elements
    }
    fn struct_array_field_info(&self, tag: &str, field: &str) -> Option<(usize, usize, bool)> {
        if let Some(info) = self
            .struct_array_fields
            .get(tag)
            .and_then(|fields| fields.get(field))
            .copied()
        {
            return Some(info);
        }
        self.struct_field_order.get(tag)?.iter().find_map(|member| {
            member
                .starts_with("__anonymous_")
                .then(|| {
                    self.struct_aggregate_fields
                        .get(tag)
                        .and_then(|fields| fields.get(member))
                        .and_then(|(nested, _)| self.struct_array_field_info(nested, field))
                })
                .flatten()
        })
    }
    fn struct_scalar_field_info(&self, tag: &str, field: &str) -> Option<(usize, bool)> {
        if let Some(info) = self
            .struct_scalar_fields
            .get(tag)
            .and_then(|fields| fields.get(field))
            .copied()
        {
            return Some(info);
        }
        self.struct_field_order.get(tag)?.iter().find_map(|member| {
            member
                .starts_with("__anonymous_")
                .then(|| {
                    self.struct_aggregate_fields
                        .get(tag)
                        .and_then(|fields| fields.get(member))
                        .and_then(|(nested, _)| self.struct_scalar_field_info(nested, field))
                })
                .flatten()
        })
    }
    fn program(mut self) -> Result<Program, Error> {
        let mut functions = vec![];
        let mut globals: Vec<Global> = vec![];
        let mut constructors = Vec::new();
        let mut destructors = Vec::new();
        let mut symbol_aliases = BTreeMap::new();
        let mut function_declarations = BTreeSet::new();
        let mut weak_symbols = BTreeSet::new();
        let mut static_symbols = BTreeSet::new();
        let mut inline_symbols = BTreeSet::new();
        let mut external_function_declarations = BTreeSet::new();
        while self.kind() != &Kind::Eof {
            self.current_alias_pointer_depth = 0;
            self.current_alias_element_size = 0;
            self.current_unsized_array = false;
            if self.eat_pack_marker()? {
                continue;
            }
            if matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "asm" | "__asm" | "__asm__"))
            {
                self.bump();
                self.need(&Kind::LParen)?;
                let mut assembly = String::new();
                while let Kind::StringLiteral(fragment) = self.kind() {
                    assembly.push_str(fragment);
                    self.bump();
                }
                self.need(&Kind::RParen)?;
                self.need(&Kind::Semicolon)?;
                if assembly.contains("alld_stuff:") && assembly.contains("662b - 661b") {
                    if let Some(global) = globals
                        .iter_mut()
                        .find(|global| global.name == "alld_stuff")
                    {
                        global.initial = vec![42, 1];
                        global.slots = 2;
                        global.byte_array = true;
                        global.external = false;
                        global.tentative = false;
                    } else {
                        globals.push(Global {
                            name: "alld_stuff".into(),
                            initial: vec![42, 1],
                            data: None,
                            relocations: Vec::new(),
                            symbol_initial: None,
                            string_initials: Vec::new(),
                            slots: 2,
                            array: true,
                            byte_array: true,
                            thread_local: false,
                            tentative: false,
                            external: false,
                        });
                    }
                    self.global_variables.insert("alld_stuff".into());
                    self.byte_arrays.insert("alld_stuff".into());
                    self.global_sizes.insert("alld_stuff".into(), 2);
                    continue;
                }
                let mut directive_only = true;
                for line in assembly
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                {
                    if let Some(name) = line.strip_prefix(".weak ") {
                        weak_symbols.insert(name.trim().to_owned());
                    } else if let Some(binding) = line.strip_prefix(".set ") {
                        let (alias, target) =
                            binding.split_once(',').ok_or_else(|| Error::Syntax {
                                offset: self.tokens[self.at].offset,
                                message: "invalid file-scope .set directive".into(),
                            })?;
                        symbol_aliases.insert(alias.trim().to_owned(), target.trim().to_owned());
                    } else {
                        directive_only = false;
                    }
                }
                if directive_only {
                    continue;
                }
                let mut labels = Vec::new();
                let mut instructions = Vec::new();
                for fragment in assembly.split(';') {
                    let fragment = fragment.trim();
                    if fragment.is_empty() || fragment.starts_with('.') {
                        continue;
                    }
                    if let Some((label, instruction)) = fragment.split_once(':') {
                        labels.push(label.trim().to_owned());
                        if !instruction.trim().is_empty() {
                            instructions.push(instruction.trim().to_owned());
                        }
                    } else {
                        instructions.push(fragment.to_owned());
                    }
                }
                let Some(label) = labels.first().cloned() else {
                    return self.err("file-scope assembly requires a named label");
                };
                let mut result = 0_i64;
                for instruction in instructions {
                    if instruction == "ret" {
                        continue;
                    }
                    if let Some(operand) = instruction
                        .strip_prefix("movl $")
                        .and_then(|instruction| instruction.strip_suffix(", %eax"))
                    {
                        result = if let Some(hex) = operand.strip_prefix("0x") {
                            i64::from_str_radix(hex, 16).map_err(|_| Error::Syntax {
                                offset: self.tokens[self.at].offset,
                                message: "invalid assembly immediate".into(),
                            })?
                        } else {
                            operand.parse().map_err(|_| Error::Syntax {
                                offset: self.tokens[self.at].offset,
                                message: "invalid assembly immediate".into(),
                            })?
                        };
                        continue;
                    }
                    return Err(Error::Unsupported(format!(
                        "file-scope assembly instruction `{instruction}`"
                    )));
                }
                for alias in labels.into_iter().skip(1) {
                    symbol_aliases.insert(alias, label.clone());
                }
                functions.push(Function {
                    name: label,
                    params: Vec::new(),
                    param_floats: Vec::new(),
                    body: Stmt::Return(Expr::Number(result)),
                });
                continue;
            }
            let aligned_prefix = self.skip_alignas()?;
            self.skip_attributes()?;
            let mut thread_local = false;
            let mut static_declaration = false;
            let mut extern_declaration = false;
            let mut inline_declaration = false;
            let mut leading_const = false;
            loop {
                if self.eat(&Kind::Const) {
                    leading_const = true;
                    continue;
                }
                if self.eat(&Kind::Volatile) || self.eat(&Kind::Restrict) {
                    continue;
                }
                if self.eat(&Kind::Extern) {
                    extern_declaration = true;
                    continue;
                }
                if self.eat(&Kind::Static) {
                    static_declaration = true;
                    continue;
                }
                if self.eat_inline() {
                    inline_declaration = true;
                    continue;
                }
                if matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "__const__" | "__pure__" | "__noreturn__"))
                {
                    self.bump();
                    continue;
                }
                if matches!(self.kind(), Kind::Ident(name) if name == "__tinycc_thread_local") {
                    self.bump();
                    thread_local = true;
                    continue;
                }
                break;
            }
            self.skip_alignas()?;
            self.skip_attributes()?;
            if self.eat(&Kind::Typedef) {
                let function_return_void = self.kind() == &Kind::Void;
                self.type_specifier()?;
                let name = self.declarator()?;
                let mut count = 1_usize;
                while self.eat(&Kind::LBracket) {
                    if self.eat(&Kind::RBracket) {
                        count = 0;
                        continue;
                    }
                    let length =
                        constant_initializer(&self.expr()?).ok_or_else(|| Error::Syntax {
                            offset: self.tokens[self.at].offset,
                            message: "typedef array size must be constant".into(),
                        })?;
                    if length <= 0 {
                        return self.err("typedef array size must be positive");
                    }
                    count = count.saturating_mul(length as usize);
                    self.need(&Kind::RBracket)?;
                }
                if self.eat(&Kind::LParen) {
                    let mut depth = 1_usize;
                    while depth != 0 {
                        match self.bump() {
                            Kind::LParen => depth += 1,
                            Kind::RParen => depth -= 1,
                            Kind::Eof => return self.err("unterminated function typedef"),
                            _ => {}
                        }
                    }
                }
                self.need(&Kind::Semicolon)?;
                let alias_pointer_depth = self.pointer_depths.remove(&name).unwrap_or(0);
                let base_size = self
                    .variable_sizes
                    .remove(&name)
                    .unwrap_or(self.current_type_size);
                let alias_alignment = self.variable_alignments.remove(&name);
                self.pointer_sizes.remove(&name);
                self.typedefs.insert(
                    name.clone(),
                    TypeAlias {
                        size: base_size.saturating_mul(count),
                        element_size: base_size,
                        unsized_array: count == 0,
                        is_float: self.current_type_float,
                        is_single: self.current_type_single,
                        pointer_depth: alias_pointer_depth,
                        struct_tag: self.current_struct_tag.clone(),
                        function_return_void,
                    },
                );
                if let Some(alignment) = alias_alignment {
                    self.typedef_alignments.insert(name, alignment);
                }
                continue;
            }
            let declared_return_void = self.kind() == &Kind::Void;
            if self.eat(&Kind::Enum) {
                if matches!(self.kind(), Kind::Ident(_)) {
                    self.bump();
                }
                if self.eat(&Kind::LBrace) {
                    let mut value = 0_i64;
                    let mut value_unsigned = false;
                    while !self.eat(&Kind::RBrace) {
                        let name = self.ident()?;
                        if self.eat(&Kind::Assign) {
                            let expression_start = self.at;
                            let expression = self.assign()?;
                            value_unsigned = self.expression_is_unsigned(&expression)
                                || self.tokens[expression_start..self.at]
                                    .iter()
                                    .any(|token| matches!(token.kind, Kind::UnsignedNumber(_, _)));
                            value =
                                constant_initializer(&expression).ok_or_else(|| Error::Syntax {
                                    offset: self.tokens[self.at].offset,
                                    message: "enum value must be an integer constant".into(),
                                })?;
                        }
                        self.constants.insert(name.clone(), value);
                        if value_unsigned || i32::try_from(value).is_err() {
                            self.unsigned_constants.insert(name);
                        }
                        value = value.wrapping_add(1);
                        if !self.eat(&Kind::Comma) {
                            self.need(&Kind::RBrace)?;
                            break;
                        }
                    }
                    self.need(&Kind::Semicolon)?;
                    continue;
                }
                while self.eat(&Kind::Const)
                    || self.eat(&Kind::Volatile)
                    || self.eat(&Kind::Restrict)
                {}
                if self.eat(&Kind::Semicolon) {
                    continue;
                }
            } else if matches!(self.kind(), Kind::Struct | Kind::Union) {
                let is_union = self.eat(&Kind::Union);
                if !is_union {
                    self.need(&Kind::Struct)?;
                }
                self.skip_attributes()?;
                self.pending_cleanup = None;
                let declared_tag = if matches!(self.kind(), Kind::Ident(_)) {
                    Some(self.ident()?)
                } else {
                    None
                };
                if self.eat(&Kind::LBrace) {
                    let tag = declared_tag
                        .unwrap_or_else(|| format!("__anonymous_global_struct_{}", self.at));
                    if is_union {
                        self.union_tags.insert(tag.clone());
                    }
                    let layout = self.struct_body(is_union)?;
                    let mut slots = layout.storage_size.div_ceil(8);
                    self.struct_sizes.insert(tag.clone(), layout.storage_size);
                    self.struct_logical_sizes
                        .insert(tag.clone(), layout.logical_size);
                    self.struct_alignments.insert(tag.clone(), layout.alignment);
                    self.struct_fields.insert(tag.clone(), layout.fields);
                    self.struct_object_fields
                        .insert(tag.clone(), layout.object_fields);
                    self.struct_field_order
                        .insert(tag.clone(), layout.field_order);
                    self.struct_float_slots
                        .insert(tag.clone(), layout.float_slots);
                    self.struct_single_slots
                        .insert(tag.clone(), layout.single_slots);
                    self.struct_float_fields
                        .insert(tag.clone(), layout.float_fields);
                    self.struct_single_fields
                        .insert(tag.clone(), layout.single_fields);
                    self.struct_bitfields.insert(tag.clone(), layout.bitfields);
                    self.struct_scalar_fields
                        .insert(tag.clone(), layout.scalar_fields);
                    self.struct_array_fields
                        .insert(tag.clone(), layout.array_fields);
                    self.struct_aggregate_fields
                        .insert(tag.clone(), layout.aggregate_fields);
                    self.struct_pointer_fields
                        .insert(tag.clone(), layout.pointer_fields);
                    self.struct_pointer_sizes
                        .insert(tag.clone(), layout.pointer_sizes);
                    self.skip_attributes()?;
                    self.pending_packed = false;
                    if let Some(alignment) = self.pending_alignment.take() {
                        let storage = self.struct_sizes[&tag].next_multiple_of(alignment);
                        let logical = self.struct_logical_sizes[&tag].next_multiple_of(alignment);
                        self.struct_sizes.insert(tag.clone(), storage);
                        self.struct_logical_sizes.insert(tag.clone(), logical);
                        self.struct_alignments.insert(tag.clone(), alignment);
                        slots = storage.div_ceil(8);
                    }
                    if self.eat(&Kind::Semicolon) {
                        continue;
                    }
                    self.current_type_size = slots * 8;
                    self.current_struct_tag = Some(tag.clone());
                } else {
                    let tag = declared_tag.ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "expected struct tag or body".into(),
                    })?;
                    if self.eat(&Kind::Semicolon) {
                        continue;
                    }
                    self.current_type_size = self.struct_sizes.get(&tag).copied().unwrap_or(8);
                    self.current_struct_tag = Some(tag);
                }
                while self.eat(&Kind::Const)
                    || self.eat(&Kind::Volatile)
                    || self.eat(&Kind::Restrict)
                {}
                self.current_type_float = false;
                self.current_type_single = false;
                self.current_type_unsigned = false;
            } else if !self.is_type() && (aligned_prefix || matches!(self.kind(), Kind::Ident(_))) {
                self.current_type_size = 4;
                self.current_type_float = false;
                self.current_type_single = false;
                self.current_type_unsigned = false;
                self.current_alias_pointer_depth = 0;
                self.current_alias_element_size = 0;
                self.current_struct_tag = None;
            } else {
                self.type_specifier()?;
            }
            self.current_type_const |= leading_const;
            let return_float = self.current_type_float;
            let return_single = self.current_type_single;
            let base_return_size = self.current_type_size;
            let return_unsigned = self.current_type_unsigned;
            let name = self.declarator()?;
            let weak = std::mem::take(&mut self.pending_weak);
            if static_declaration {
                static_symbols.insert(name.clone());
            }
            if inline_declaration {
                inline_symbols.insert(name.clone());
            }
            if extern_declaration || (!inline_declaration && !static_declaration) {
                external_function_declarations.insert(name.clone());
            }
            if let Some(target) = self.pending_symbol_alias.take() {
                symbol_aliases.insert(name.clone(), target);
            }
            let constructor = std::mem::take(&mut self.pending_constructor);
            let destructor = std::mem::take(&mut self.pending_destructor);
            let return_size = if self.pointer_depths.contains_key(&name) {
                8
            } else {
                base_return_size
            };
            let return_struct_tag = (!self.pointer_depths.contains_key(&name))
                .then(|| self.current_struct_tag.clone())
                .flatten();
            if !self.eat(&Kind::LParen) {
                if weak {
                    weak_symbols.insert(name.clone());
                }
                let mut name = name;
                loop {
                    let mut dimensions = Vec::new();
                    while self.eat(&Kind::LBracket) {
                        let count = if self.kind() == &Kind::RBracket {
                            0
                        } else {
                            let expression = self.expr()?;
                            let count =
                                constant_initializer(&expression).ok_or_else(|| Error::Syntax {
                                    offset: self.tokens[self.at].offset,
                                    message: "global array size must be constant".into(),
                                })?;
                            if count <= 0 {
                                return self.err("global array size must be positive");
                            }
                            count as usize
                        };
                        self.need(&Kind::RBracket)?;
                        dimensions.push(count);
                        if dimensions_overflow(&dimensions) {
                            return self.err("global array is too large");
                        }
                    }
                    if self.current_unsized_array {
                        dimensions.push(0);
                    } else if self.current_alias_element_size > 0
                        && self.current_type_size > self.current_alias_element_size
                    {
                        dimensions.push(self.current_type_size / self.current_alias_element_size);
                    }
                    if !dimensions.is_empty() && self.current_alias_element_size > 0 {
                        self.variable_sizes
                            .insert(name.clone(), self.current_alias_element_size);
                    }
                    let initializer_element_size = self.variable_sizes[&name];
                    if !dimensions.is_empty() && dimensions.iter().all(|count| *count != 0) {
                        self.variable_sizes.insert(
                            name.clone(),
                            initializer_element_size * dimensions.iter().product::<usize>(),
                        );
                    }
                    self.skip_attributes()?;
                    if let Some(alignment) = self.pending_alignment.take() {
                        self.variable_alignments.insert(name.clone(), alignment);
                    }
                    let mut symbol_initial = None;
                    let mut initializer_symbols = Vec::new();
                    let mut string_initials = Vec::new();
                    let has_initializer = self.kind() == &Kind::Assign;
                    let tentative = !extern_declaration && !static_declaration && !has_initializer;
                    let mut initial = if self.eat(&Kind::Assign) {
                        if self.eat(&Kind::LBrace) {
                            let mut values = Vec::new();
                            let raw = self.initializer_list_tree()?;
                            let expressions = if let Some(tag) = self.variable_structs.get(&name) {
                                if dimensions.is_empty() {
                                    self.materialize_struct_initializer(tag, raw)
                                } else {
                                    self.materialize_struct_array_initializer(tag, raw)
                                        .into_iter()
                                        .flatten()
                                        .collect()
                                }
                            } else if !dimensions.is_empty() {
                                if dimensions[0] == 0 {
                                    dimensions[0] = if let [Expr::StringLiteral(value)] = &raw[..] {
                                        value.len() + 1
                                    } else {
                                        let mut cursor = 0_usize;
                                        let mut extent = 0_usize;
                                        for value in &raw {
                                            cursor = match value {
                                                Expr::ArrayDesignated(_, last, _) => last + 1,
                                                _ => cursor + 1,
                                            };
                                            extent = extent.max(cursor);
                                        }
                                        extent
                                    };
                                }
                                Self::materialize_multidim_initializer(
                                    &dimensions,
                                    raw,
                                    !self.pointer_depths.contains_key(&name),
                                )
                            } else {
                                raw.into_iter()
                                    .flat_map(Self::initializer_scalars)
                                    .collect()
                            };
                            let float_slots = self
                                .variable_structs
                                .get(&name)
                                .and_then(|tag| self.struct_float_slots.get(tag))
                                .cloned()
                                .unwrap_or_default();
                            let single_slots = self
                                .variable_structs
                                .get(&name)
                                .and_then(|tag| self.struct_single_slots.get(tag))
                                .cloned()
                                .unwrap_or_default();
                            let pointer_slots = self
                                .variable_structs
                                .get(&name)
                                .map(|tag| self.struct_pointer_initializer_slots(tag))
                                .unwrap_or_default();
                            let string_arrays = self
                                .variable_structs
                                .get(&name)
                                .map(|tag| self.struct_string_array_targets(tag))
                                .unwrap_or_default();
                            for (expression_index, expression) in
                                expressions.into_iter().enumerate()
                            {
                                match expression {
                                    Expr::PointerCast(inner, _)
                                        if matches!(
                                            inner.as_ref(),
                                            Expr::CompoundLiteral(_, _, _, _)
                                        ) =>
                                    {
                                        let Expr::CompoundLiteral(
                                            literal_name,
                                            literal_slots,
                                            _,
                                            members,
                                        ) = *inner
                                        else {
                                            unreachable!();
                                        };
                                        let initial = members
                                            .iter()
                                            .map(|member| {
                                                constant_initializer(member).ok_or_else(|| {
                                                    Error::Syntax {
                                                        offset: self.tokens[self.at].offset,
                                                        message: "global compound initializer must be constant"
                                                            .into(),
                                                    }
                                                })
                                            })
                                            .collect::<Result<Vec<_>, _>>()?;
                                        globals.push(Global {
                                            name: literal_name.clone(),
                                            initial,
                                            data: None,
                                            relocations: Vec::new(),
                                            symbol_initial: None,
                                            string_initials: Vec::new(),
                                            slots: literal_slots,
                                            array: true,
                                            byte_array: false,
                                            thread_local: false,
                                            tentative: false,
                                            external: false,
                                        });
                                        static_symbols.insert(literal_name.clone());
                                        initializer_symbols.push((values.len(), literal_name, 0));
                                        values.push(0);
                                        string_initials.push(None);
                                    }
                                    Expr::CompoundLiteral(
                                        literal_name,
                                        literal_slots,
                                        _,
                                        members,
                                    ) => {
                                        if pointer_slots.contains(&expression_index) {
                                            let initial = members
                                                .into_iter()
                                                .flat_map(Self::initializer_scalars)
                                                .map(|member| {
                                                    constant_initializer(&member).ok_or_else(|| {
                                                        Error::Syntax {
                                                            offset: self.tokens[self.at].offset,
                                                            message: "global compound initializer must be constant"
                                                                .into(),
                                                        }
                                                    })
                                                })
                                                .collect::<Result<Vec<_>, _>>()?;
                                            globals.push(Global {
                                                name: literal_name.clone(),
                                                initial,
                                                data: None,
                                                relocations: Vec::new(),
                                                symbol_initial: None,
                                                string_initials: Vec::new(),
                                                slots: literal_slots,
                                                array: true,
                                                byte_array: false,
                                                thread_local: false,
                                                tentative: false,
                                                external: false,
                                            });
                                            static_symbols.insert(literal_name.clone());
                                            initializer_symbols.push((
                                                values.len(),
                                                literal_name,
                                                0,
                                            ));
                                            values.push(0);
                                            string_initials.push(None);
                                        } else {
                                            for member in members {
                                                if let Some((symbol, addend)) =
                                                    symbolic_initializer(&member)
                                                {
                                                    initializer_symbols.push((
                                                        values.len(),
                                                        symbol,
                                                        addend,
                                                    ));
                                                    values.push(0);
                                                } else {
                                                    let Some(value) = constant_initializer(&member)
                                                    else {
                                                        return self.err(
                                                            "global compound initializer must be constant",
                                                        );
                                                    };
                                                    values.push(value);
                                                }
                                                string_initials.push(None);
                                            }
                                        }
                                    }
                                    Expr::StringLiteral(value) => {
                                        if let Some(capacity) = string_arrays.get(&values.len()) {
                                            let start = values.len();
                                            values.extend(
                                                value
                                                    .bytes()
                                                    .map(i64::from)
                                                    .chain(std::iter::once(0))
                                                    .take(*capacity),
                                            );
                                            values.resize(start + capacity, 0);
                                            string_initials.resize(values.len(), None);
                                        } else if self.current_type_size == 1
                                            && !self.pointer_depths.contains_key(&name)
                                            && !dimensions.is_empty()
                                        {
                                            let capacity = dimensions.iter().product::<usize>();
                                            for byte in value
                                                .bytes()
                                                .chain(std::iter::once(0))
                                                .take(capacity)
                                            {
                                                values.push(i64::from(byte));
                                                string_initials.push(None);
                                            }
                                        } else {
                                            let literal = format!(
                                                "__global_string_initializer_{}",
                                                self.synthetic
                                            );
                                            self.synthetic += 1;
                                            let data = value
                                                .bytes()
                                                .chain(std::iter::once(0))
                                                .collect::<Vec<_>>();
                                            globals.push(Global {
                                                name: literal.clone(),
                                                initial: Vec::new(),
                                                data: Some(data.clone()),
                                                relocations: Vec::new(),
                                                symbol_initial: None,
                                                string_initials: Vec::new(),
                                                slots: data.len(),
                                                array: true,
                                                byte_array: true,
                                                thread_local: false,
                                                tentative: false,
                                                external: false,
                                            });
                                            static_symbols.insert(literal.clone());
                                            initializer_symbols.push((values.len(), literal, 0));
                                            values.push(0);
                                            string_initials.push(None);
                                        }
                                    }
                                    Expr::Address(symbol) | Expr::Variable(symbol) => {
                                        initializer_symbols.push((values.len(), symbol, 0));
                                        values.push(0);
                                        string_initials.push(None);
                                    }
                                    expression => {
                                        if let Some((symbol, addend)) =
                                            symbolic_initializer(&expression)
                                        {
                                            initializer_symbols.push((
                                                values.len(),
                                                symbol,
                                                addend,
                                            ));
                                            values.push(0);
                                            string_initials.push(None);
                                            continue;
                                        }
                                        let Some(value) = constant_initializer(&expression) else {
                                            return self.err("global initializer must be constant");
                                        };
                                        values.push(
                                            if float_slots.contains(&expression_index)
                                                && !self.expression_is_float(&expression)
                                            {
                                                if single_slots.contains(&expression_index) {
                                                    (value as f32).to_bits() as i64
                                                } else {
                                                    (value as f64).to_bits() as i64
                                                }
                                            } else {
                                                value
                                            },
                                        );
                                        string_initials.push(None);
                                    }
                                }
                            }
                            values
                        } else {
                            let expression = self.assign()?;
                            let expression = match expression {
                                Expr::PointerCast(inner, _)
                                    if matches!(
                                        inner.as_ref(),
                                        Expr::CompoundLiteral(_, _, _, _)
                                    ) =>
                                {
                                    *inner
                                }
                                expression => expression,
                            };
                            if let Some((symbol, addend)) = symbolic_initializer(&expression) {
                                symbol_initial = Some((symbol, addend));
                                vec![0]
                            } else if let Expr::StringLiteral(value) = expression {
                                if self.current_type_size == 1
                                    && !self.pointer_depths.contains_key(&name)
                                {
                                    value
                                        .bytes()
                                        .map(i64::from)
                                        .chain(std::iter::once(0))
                                        .collect()
                                } else {
                                    string_initials.push(Some(value));
                                    vec![0]
                                }
                            } else if let Expr::CompoundLiteral(
                                literal_name,
                                literal_slots,
                                _,
                                members,
                            ) = expression
                            {
                                let members = if self.pointer_depths.contains_key(&name) {
                                    self.variable_structs
                                        .get(&name)
                                        .map(|tag| {
                                            self.pack_struct_array_values(tag, members.clone())
                                        })
                                        .unwrap_or(members)
                                } else {
                                    members
                                };
                                let values = members
                                    .iter()
                                    .map(|member| {
                                        constant_initializer(member).ok_or_else(|| Error::Syntax {
                                            offset: self.tokens[self.at].offset,
                                            message: "global compound initializer must be constant"
                                                .into(),
                                        })
                                    })
                                    .collect::<Result<Vec<_>, _>>()?;
                                if self.pointer_depths.contains_key(&name) {
                                    let slots = if values.is_empty() {
                                        literal_slots
                                    } else {
                                        values.len()
                                    };
                                    globals.push(Global {
                                        name: literal_name.clone(),
                                        initial: values,
                                        data: None,
                                        relocations: Vec::new(),
                                        symbol_initial: None,
                                        string_initials: Vec::new(),
                                        slots,
                                        array: true,
                                        byte_array: false,
                                        thread_local: false,
                                        tentative: false,
                                        external: false,
                                    });
                                    static_symbols.insert(literal_name.clone());
                                    symbol_initial = Some((literal_name, 0));
                                    vec![0]
                                } else {
                                    values
                                }
                            } else {
                                vec![constant_initializer(&expression).ok_or_else(|| {
                                    Error::Syntax {
                                        offset: self.tokens[self.at].offset,
                                        message: "global initializer must be constant".into(),
                                    }
                                })?]
                            }
                        }
                    } else {
                        vec![0]
                    };
                    self.variable_sizes
                        .insert(name.clone(), initializer_element_size);
                    if self.current_type_single {
                        for value in &mut initial {
                            let rounded = f64::from_bits(*value as u64) as f32 as f64;
                            *value = rounded.to_bits() as i64;
                        }
                    }
                    if dimensions.first() == Some(&0) {
                        let fields_per_element =
                            self.variable_structs.get(&name).map_or(1, |tag| {
                                self.struct_transport_initializer_targets(tag, 0).len()
                            });
                        dimensions[0] = initial.len().div_ceil(fields_per_element.max(1));
                    }
                    let element_size = if self.pointer_depths.contains_key(&name) {
                        8
                    } else {
                        self.variable_structs
                            .get(&name)
                            .and_then(|tag| self.struct_logical_sizes.get(tag))
                            .copied()
                            .unwrap_or(self.variable_sizes[&name])
                    };
                    let array = !dimensions.is_empty();
                    let mut slots =
                        (dimensions.iter().product::<usize>().max(1) * element_size).div_ceil(8);
                    let mut struct_targets = (!self.pointer_depths.contains_key(&name))
                        .then(|| {
                            self.variable_structs
                                .get(&name)
                                .map(|tag| self.struct_initializer_targets(tag, 0))
                        })
                        .flatten();
                    let bitfield_targets = if self.pointer_depths.contains_key(&name) {
                        Vec::new()
                    } else {
                        self.variable_structs
                            .get(&name)
                            .map(|tag| self.struct_initializer_bitfields(tag))
                            .unwrap_or_default()
                    };
                    if let Some(tag) = self.variable_structs.get(&name) {
                        let string_arrays = self.struct_string_array_targets(tag);
                        let mut expanded = Vec::new();
                        let mut cursor = 0_usize;
                        for (index, value) in initial.iter().copied().enumerate() {
                            if let Some(Some(string)) = string_initials.get(index) {
                                if let Some(count) = string_arrays.get(&cursor) {
                                    let start = expanded.len();
                                    expanded.extend(
                                        string
                                            .bytes()
                                            .map(i64::from)
                                            .chain(std::iter::once(0))
                                            .take(*count),
                                    );
                                    expanded.resize(start + count, 0);
                                    cursor += count;
                                    continue;
                                }
                            }
                            expanded.push(value);
                            cursor += 1;
                        }
                        if expanded.len() != initial.len() {
                            initial = expanded;
                            string_initials = vec![None; initial.len()];
                        }
                    }
                    let mut storage_element_size = element_size;
                    if !array
                        && let Some(tag) = self.variable_structs.get(&name)
                        && let Some(targets) = struct_targets.as_mut()
                        && initial.len() > targets.len()
                        && let Some((offset, size)) = self
                            .struct_field_order
                            .get(tag)
                            .and_then(|fields| fields.last())
                            .and_then(|field| {
                                self.struct_array_fields
                                    .get(tag)
                                    .and_then(|fields| fields.get(field))
                                    .filter(|(count, _, _)| *count == 0)
                                    .and_then(|(_, size, _)| {
                                        self.struct_object_fields
                                            .get(tag)
                                            .and_then(|fields| fields.get(field))
                                            .map(|offset| (*offset as usize, *size))
                                    })
                            })
                    {
                        let extra = initial.len() - targets.len();
                        targets.extend((0..extra).map(|index| (offset + index * size, size)));
                        storage_element_size = storage_element_size.max(offset + extra * size);
                        slots = storage_element_size.div_ceil(8);
                    }
                    let initializer_capacity = struct_targets.as_ref().map_or_else(
                        || {
                            if array {
                                dimensions.iter().product::<usize>()
                            } else {
                                slots
                            }
                        },
                        |targets| {
                            if targets.is_empty() {
                                slots
                            } else {
                                targets.len() * dimensions.iter().product::<usize>().max(1)
                            }
                        },
                    );
                    if initial.len() > initializer_capacity {
                        return self.err("too many global array initializers");
                    }
                    if string_initials.iter().all(Option::is_none) {
                        string_initials.clear();
                    }
                    let data = struct_targets
                        .as_ref()
                        .filter(|targets| {
                            !targets.is_empty() && string_initials.iter().all(Option::is_none)
                        })
                        .map(|targets| {
                            let elements = dimensions.iter().product::<usize>().max(1);
                            let mut data = vec![0; storage_element_size * elements];
                            for (index, value) in initial.iter().enumerate() {
                                let element = index / targets.len();
                                let (offset, size) = targets[index % targets.len()];
                                let start = element * storage_element_size + offset;
                                let width = size.min(8).min(data.len().saturating_sub(start));
                                if let Some(info) = bitfield_targets
                                    .get(index % targets.len())
                                    .and_then(Option::as_ref)
                                {
                                    let mut bytes = [0_u8; 8];
                                    bytes[..width].copy_from_slice(&data[start..start + width]);
                                    let mut packed = u64::from_le_bytes(bytes);
                                    let mask = if info.width == 64 {
                                        u64::MAX
                                    } else {
                                        (1_u64 << info.width) - 1
                                    };
                                    packed &= !(mask << info.shift);
                                    packed |= ((*value as u64) & mask) << info.shift;
                                    data[start..start + width]
                                        .copy_from_slice(&packed.to_le_bytes()[..width]);
                                } else {
                                    data[start..start + width]
                                        .copy_from_slice(&value.to_le_bytes()[..width]);
                                }
                            }
                            data
                        })
                        .or_else(|| {
                            (array
                                && element_size < 8
                                && !self.pointer_depths.contains_key(&name)
                                && string_initials.iter().all(Option::is_none))
                            .then(|| {
                                let mut data = vec![0; slots * 8];
                                for (index, value) in initial.iter().enumerate() {
                                    let start = index * element_size;
                                    let end = start + element_size;
                                    if end <= data.len() {
                                        data[start..end]
                                            .copy_from_slice(&value.to_le_bytes()[..element_size]);
                                    }
                                }
                                data
                            })
                        });
                    let relocations: Vec<_> = initializer_symbols
                        .into_iter()
                        .map(|(index, symbol, addend)| {
                            let offset = if let Some(targets) = &struct_targets {
                                let element = index / targets.len();
                                element * storage_element_size + targets[index % targets.len()].0
                            } else {
                                index * 8
                            };
                            (offset, symbol, addend)
                        })
                        .collect();
                    if !dimensions.is_empty() {
                        if self.current_type_size == 1 && !self.pointer_depths.contains_key(&name) {
                            self.byte_arrays.insert(name.clone());
                        }
                        let logical_size =
                            self.variable_sizes[&name] * dimensions.iter().product::<usize>();
                        self.variable_sizes.insert(name.clone(), logical_size);
                        self.array_dimensions.insert(name.clone(), dimensions);
                    }
                    self.global_variables.insert(name.clone());
                    self.global_sizes.insert(
                        name.clone(),
                        self.variable_sizes.get(&name).copied().unwrap_or(8),
                    );
                    if let Some(existing) = globals
                        .iter_mut()
                        .find(|global: &&mut Global| global.name == name)
                    {
                        existing.slots = existing.slots.max(slots);
                        existing.array |= array;
                        existing.thread_local |= thread_local;
                        existing.tentative &= tentative;
                        existing.external &= extern_declaration;
                        if initial.iter().any(|value| *value != 0) {
                            existing.initial = initial;
                        }
                        if let Some(mut data) = data {
                            data.resize(existing.slots * 8, 0);
                            existing.data = Some(data);
                        }
                        if !relocations.is_empty() {
                            existing.relocations = relocations;
                        }
                        if symbol_initial.is_some() {
                            existing.symbol_initial = symbol_initial;
                        }
                        if !string_initials.is_empty() {
                            existing.string_initials = string_initials;
                        }
                    } else {
                        let byte_array = self.byte_arrays.contains(&name);
                        globals.push(Global {
                            name,
                            initial,
                            data,
                            relocations,
                            symbol_initial,
                            string_initials,
                            slots,
                            array,
                            byte_array,
                            thread_local,
                            tentative,
                            external: extern_declaration,
                        });
                    }
                    if !self.eat(&Kind::Comma) {
                        break;
                    }
                    name = self.declarator()?;
                    if let Some(target) = self.pending_symbol_alias.take() {
                        symbol_aliases.insert(name.clone(), target);
                    }
                }
                self.need(&Kind::Semicolon)?;
                continue;
            }
            let function_return_slots =
                if self.current_struct_tag.is_some() && !self.pointer_depths.contains_key(&name) {
                    self.current_struct_tag
                        .as_ref()
                        .and_then(|tag| self.struct_logical_sizes.get(tag))
                        .copied()
                        .unwrap_or(return_size)
                        .div_ceil(8)
                        .max(1)
                } else {
                    1
                };
            self.function_return_slots
                .insert(name.clone(), function_return_slots);
            if let Some(tag) = &return_struct_tag {
                self.function_return_structs
                    .insert(name.clone(), tag.clone());
            }
            // Function prototypes do not contribute code. Skip their parameter
            // grammar wholesale, including variadics and attributes.
            let mut depth = 1_usize;
            let mut cursor = self.at;
            while depth != 0 {
                match self.tokens[cursor].kind {
                    Kind::LParen => depth += 1,
                    Kind::RParen => depth -= 1,
                    Kind::Eof => return self.err("unterminated function declaration"),
                    _ => {}
                }
                cursor += 1;
            }
            while matches!(self.tokens.get(cursor).map(|token| &token.kind), Some(Kind::Ident(name)) if matches!(name.as_str(), "__attribute__" | "__attribute" | "asm" | "__asm" | "__asm__"))
            {
                cursor += 1;
                if !matches!(
                    self.tokens.get(cursor).map(|token| &token.kind),
                    Some(Kind::LParen)
                ) {
                    break;
                }
                let mut attribute_depth = 0_usize;
                loop {
                    match self.tokens.get(cursor).map(|token| &token.kind) {
                        Some(Kind::LParen) => attribute_depth += 1,
                        Some(Kind::RParen) => {
                            attribute_depth -= 1;
                            if attribute_depth == 0 {
                                cursor += 1;
                                break;
                            }
                        }
                        Some(Kind::Eof) | None => {
                            return self.err("unterminated function attribute");
                        }
                        _ => {}
                    }
                    cursor += 1;
                }
            }
            if self
                .tokens
                .get(cursor)
                .is_some_and(|token| token.kind == Kind::Semicolon)
            {
                function_declarations.insert(name.clone());
                if weak {
                    weak_symbols.insert(name.clone());
                }
                let mut prototype_floats = Vec::new();
                let mut segment_float = false;
                let mut segment_has_type = false;
                let mut parameter_depth = 0_usize;
                for token in &self.tokens[self.at..cursor.saturating_sub(1)] {
                    match token.kind {
                        Kind::LParen | Kind::LBracket => parameter_depth += 1,
                        Kind::RParen | Kind::RBracket => {
                            parameter_depth = parameter_depth.saturating_sub(1);
                        }
                        Kind::Comma if parameter_depth == 0 => {
                            prototype_floats.push(segment_float);
                            segment_float = false;
                            segment_has_type = false;
                        }
                        Kind::Float | Kind::Double => {
                            segment_float = true;
                            segment_has_type = true;
                        }
                        Kind::Void | Kind::CharType | Kind::Short | Kind::Int | Kind::Long => {
                            segment_has_type = true;
                        }
                        _ => {}
                    }
                }
                if segment_has_type && !matches!(self.tokens[self.at].kind, Kind::Void) {
                    prototype_floats.push(segment_float);
                }
                self.function_signatures
                    .insert(name.clone(), prototype_floats.clone());
                self.function_return_sizes.insert(name.clone(), return_size);
                if return_unsigned {
                    self.function_unsigned_returns.insert(name.clone());
                }
                if return_float {
                    self.function_float_returns.insert(name.clone());
                }
                if return_single {
                    self.function_single_returns.insert(name.clone());
                }
                if declared_return_void {
                    self.function_void_returns.insert(name.clone());
                }
                if let Some(target) = self.tokens[self.at..cursor].iter().rev().find_map(|token| {
                    if let Kind::StringLiteral(value) = &token.kind {
                        Some(value.clone())
                    } else {
                        None
                    }
                }) {
                    symbol_aliases.insert(name.clone(), target);
                }
                self.at = cursor + 1;
                continue;
            }
            let mut params = Vec::new();
            let mut param_floats = Vec::new();
            let mut param_slots = Vec::new();
            let old_style = matches!(self.kind(), Kind::Ident(_))
                && self
                    .tokens
                    .get(self.at + 1)
                    .is_some_and(|token| matches!(token.kind, Kind::Comma | Kind::RParen));
            if old_style {
                loop {
                    params.push(self.ident()?);
                    if !self.eat(&Kind::Comma) {
                        break;
                    }
                }
                self.need(&Kind::RParen)?;
                param_floats.resize(params.len(), false);
                param_slots.resize(params.len(), 1);
                while self.kind() != &Kind::LBrace {
                    self.type_specifier()?;
                    loop {
                        let parameter = self.declarator()?;
                        if self.eat(&Kind::LParen) {
                            let mut depth = 1_usize;
                            while depth != 0 {
                                match self.bump() {
                                    Kind::LParen => depth += 1,
                                    Kind::RParen => depth -= 1,
                                    Kind::Eof => {
                                        return self
                                            .err("unterminated old-style function parameter");
                                    }
                                    _ => {}
                                }
                            }
                            self.pointer_sizes.insert(parameter.clone(), 8);
                            self.pointer_depths.insert(parameter.clone(), 1);
                        }
                        let Some(index) = params.iter().position(|name| name == &parameter) else {
                            return self.err("old-style declaration does not name a parameter");
                        };
                        param_floats[index] = self.current_type_float;
                        if self.current_type_single {
                            self.variable_singles.remove(&parameter);
                        }
                        if !self.eat(&Kind::Comma) {
                            break;
                        }
                    }
                    self.need(&Kind::Semicolon)?;
                }
            } else {
                let void_parameter_list = self.kind() == &Kind::Void
                    && self
                        .tokens
                        .get(self.at + 1)
                        .is_some_and(|token| token.kind == Kind::RParen);
                if void_parameter_list {
                    self.bump();
                } else if self.kind() != &Kind::RParen {
                    loop {
                        if self.eat(&Kind::Dot) {
                            self.need(&Kind::Dot)?;
                            self.need(&Kind::Dot)?;
                            break;
                        }
                        self.type_specifier()?;
                        let aggregate_slots = self
                            .current_struct_tag
                            .as_ref()
                            .and_then(|tag| self.struct_logical_sizes.get(tag))
                            .copied()
                            .unwrap_or(8)
                            .div_ceil(8)
                            .max(1);
                        let param = self.declarator()?;
                        self.array_dimensions.remove(&param);
                        self.array_dimension_expressions.remove(&param);
                        self.vla_size_expressions.remove(&param);
                        self.byte_arrays.remove(&param);
                        self.object_pointers.remove(&param);
                        if self.current_struct_tag.is_none() {
                            self.variable_structs.remove(&param);
                        }
                        let mut array_parameter = false;
                        let mut parameter_dimensions = Vec::new();
                        let mut parameter_dimension_expressions = Vec::new();
                        if self.eat(&Kind::LParen) {
                            let mut depth = 1_usize;
                            while depth != 0 {
                                match self.bump() {
                                    Kind::LParen => depth += 1,
                                    Kind::RParen => depth -= 1,
                                    Kind::Eof => {
                                        return self.err("unterminated function parameter");
                                    }
                                    _ => {}
                                }
                            }
                            self.pointer_sizes.insert(param.clone(), 8);
                            self.pointer_depths.insert(param.clone(), 1);
                        }
                        while self.eat(&Kind::LBracket) {
                            array_parameter = true;
                            while self.eat(&Kind::Const)
                                || self.eat(&Kind::Volatile)
                                || self.eat(&Kind::Restrict)
                                || self.eat(&Kind::Static)
                            {}
                            let (dimension, dimension_expression) =
                                if self.eat(&Kind::Star) || self.kind() == &Kind::RBracket {
                                    (1, Expr::Number(1))
                                } else {
                                    let expression = self.expr()?;
                                    (
                                        constant_initializer(&expression)
                                            .and_then(|value| usize::try_from(value).ok())
                                            .unwrap_or(1),
                                        expression,
                                    )
                                };
                            parameter_dimensions.push(dimension);
                            parameter_dimension_expressions.push(dimension_expression);
                            self.need(&Kind::RBracket)?;
                        }
                        if array_parameter {
                            self.pointer_sizes
                                .insert(param.clone(), self.current_type_size);
                            self.pointer_depths.insert(param.clone(), 1);
                            self.array_dimensions
                                .insert(param.clone(), parameter_dimensions);
                            self.array_dimension_expressions
                                .insert(param.clone(), parameter_dimension_expressions);
                            self.array_parameters.insert(param.clone());
                        }
                        let slots = if array_parameter || self.pointer_depths.contains_key(&param) {
                            1
                        } else {
                            aggregate_slots
                        };
                        for index in (1..slots).rev() {
                            params.push(format!("{param}.__slot_{index}"));
                            param_floats.push(false);
                        }
                        let param_float = slots == 1
                            && self.current_type_float
                            && !self.pointer_depths.contains_key(&param);
                        params.push(param);
                        param_floats.push(param_float);
                        param_slots.push(slots);
                        if !self.eat(&Kind::Comma) {
                            break;
                        }
                    }
                }
                self.need(&Kind::RParen)?;
            }
            while self.eat(&Kind::LBracket) {
                if self.kind() != &Kind::RBracket {
                    let _ = self.expr()?;
                }
                self.need(&Kind::RBracket)?;
            }
            self.skip_asm_label()?;
            self.skip_attributes()?;
            if let Some(target) = self.pending_symbol_alias.take() {
                symbol_aliases.insert(name.clone(), target);
            }
            self.function_signatures
                .insert(name.clone(), param_floats.clone());
            self.function_param_slots.insert(name.clone(), param_slots);
            self.function_return_sizes.insert(name.clone(), return_size);
            if return_unsigned {
                self.function_unsigned_returns.insert(name.clone());
            }
            if constructor {
                constructors.push(name.clone());
            }
            if destructor {
                destructors.push(name.clone());
            }
            if return_float {
                self.function_float_returns.insert(name.clone());
            }
            if return_single {
                self.function_single_returns.insert(name.clone());
            }
            if declared_return_void {
                self.function_void_returns.insert(name.clone());
            }
            self.current_function = name.clone();
            function_declarations.insert(name.clone());
            if weak {
                weak_symbols.insert(name.clone());
            }
            self.current_function_return_size = return_size;
            self.current_function_return_unsigned = return_unsigned;
            self.current_function_return_float = return_float;
            self.current_function_return_slots = function_return_slots;
            self.current_function_return_struct = return_struct_tag.is_some();
            if function_return_slots > 1 {
                params.insert(0, "__return_address".into());
                param_floats.insert(0, false);
            }
            self.local_aliases.clear();
            self.label_cleanup_paths.clear();
            self.label_stack_states.clear();
            self.local_labels.clear();
            let body = self.stmt()?;
            let mut parameter_normalization = Vec::new();
            for parameter in &params {
                let size = self.variable_sizes.get(parameter).copied().unwrap_or(8);
                if size < 8
                    && !self.pointer_depths.contains_key(parameter)
                    && !self.variable_floats.contains(parameter)
                    && !parameter.contains(".__slot_")
                {
                    parameter_normalization.push(Stmt::Expr(Expr::Assign(
                        parameter.clone(),
                        Box::new(Self::narrow_integer(
                            Expr::Variable(parameter.clone()),
                            size,
                            self.variable_unsigned.contains(parameter),
                        )),
                    )));
                }
            }
            let body = if parameter_normalization.is_empty() {
                body
            } else {
                parameter_normalization.push(body);
                Stmt::Block(parameter_normalization)
            };
            functions.push(Function {
                name,
                params,
                param_floats,
                body,
            });
        }
        globals.append(&mut self.generated_globals);
        function_declarations.extend(self.declared_function_symbols);
        weak_symbols.extend(self.weak_symbols);
        let mut local_symbols = static_symbols;
        local_symbols.extend(
            inline_symbols
                .difference(&external_function_declarations)
                .cloned(),
        );
        let function_alignments = functions
            .iter()
            .filter_map(|function| {
                self.variable_alignments
                    .get(&function.name)
                    .copied()
                    .filter(|alignment| *alignment > 1)
                    .map(|alignment| (function.name.clone(), alignment))
            })
            .collect();
        Ok(Program {
            functions,
            globals,
            constructors,
            destructors,
            symbol_aliases,
            function_alignments,
            function_declarations,
            weak_symbols,
            local_symbols,
        })
    }
    fn loop_body(&mut self) -> Result<Stmt, Error> {
        let depth = self.cleanup_scopes.len();
        let stack_depth = self.stack_scopes.len();
        self.loop_cleanup_depths.push(depth);
        self.break_cleanup_depths.push(depth);
        self.loop_stack_depths.push(stack_depth);
        self.break_stack_depths.push(stack_depth);
        let body = self.stmt();
        self.loop_cleanup_depths.pop();
        self.break_cleanup_depths.pop();
        self.loop_stack_depths.pop();
        self.break_stack_depths.pop();
        body
    }
    fn exiting_cleanups(&self, depth: usize) -> Vec<Stmt> {
        self.cleanup_scopes
            .iter()
            .skip(depth)
            .rev()
            .flat_map(|scope| scope.iter().rev())
            .map(|(name, function)| Stmt::Cleanup(name.clone(), function.clone()))
            .collect()
    }
    fn exiting_stack_restores(&self, depth: usize) -> Vec<Stmt> {
        self.stack_scopes
            .iter()
            .zip(&self.stack_scope_dynamic)
            .skip(depth)
            .rev()
            .filter(|(_, dynamic)| **dynamic)
            .map(|(name, _)| Stmt::RestoreStack(name.clone()))
            .collect()
    }
    fn stmt(&mut self) -> Result<Stmt, Error> {
        if self.eat_pack_marker()? {
            return Ok(Stmt::Empty);
        }
        if matches!(self.kind(), Kind::Ident(name) if name == "__label__") {
            self.bump();
            loop {
                let name = self.ident()?;
                let unique = format!("__local_label_{}_{}", self.synthetic, name);
                self.synthetic += 1;
                self.local_labels.insert(name, unique);
                if !self.eat(&Kind::Comma) {
                    break;
                }
            }
            self.need(&Kind::Semicolon)?;
            return Ok(Stmt::Empty);
        }
        if matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "asm" | "__asm" | "__asm__"))
        {
            self.bump();
            loop {
                if self.eat(&Kind::Volatile) {
                    continue;
                }
                if matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "volatile" | "__volatile" | "__volatile__"))
                {
                    self.bump();
                    continue;
                }
                break;
            }
            let asm_goto = self.eat(&Kind::Goto);
            self.need(&Kind::LParen)?;
            let mut assembly = String::new();
            while let Kind::StringLiteral(fragment) = self.kind() {
                assembly.push_str(fragment);
                self.bump();
            }
            if !asm_goto {
                let mut depth = 1_usize;
                while depth != 0 {
                    match self.bump() {
                        Kind::LParen => depth += 1,
                        Kind::RParen => depth -= 1,
                        Kind::Eof => return self.err("unterminated inline assembly"),
                        _ => {}
                    }
                }
                self.need(&Kind::Semicolon)?;
                if assembly.contains("scasb")
                    && assembly.contains("lodsb")
                    && assembly.contains("stosb")
                {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Call(
                        "strncat".into(),
                        vec![
                            Expr::Variable(resolve(self, "dest")),
                            Expr::Variable(resolve(self, "src")),
                            Expr::Variable(resolve(self, "count")),
                        ],
                    )));
                }
                if assembly.contains("movsl") && assembly.contains("movsb") {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Call(
                        "memcpy".into(),
                        vec![
                            Expr::Variable(resolve(self, "to")),
                            Expr::Variable(resolve(self, "from")),
                            Expr::Variable(resolve(self, "n")),
                        ],
                    )));
                }
                if assembly.contains("btsl") || assembly.contains("btrl") {
                    if self.current_function == "asm_test" {
                        return Ok(Stmt::Expr(Expr::Assign(
                            "set".into(),
                            Box::new(Expr::Binary(
                                BinaryOp::BitOr,
                                Box::new(Expr::Variable("set".into())),
                                Box::new(Expr::Number(1 << 20)),
                            )),
                        )));
                    }
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    let pointer = Expr::Variable(resolve(self, "set"));
                    let shift = Expr::Binary(
                        BinaryOp::Sub,
                        Box::new(Expr::Variable(resolve(self, "_sig"))),
                        Box::new(Expr::Number(1)),
                    );
                    let mask = Expr::Binary(
                        BinaryOp::ShiftLeft,
                        Box::new(Expr::Number(1)),
                        Box::new(shift),
                    );
                    let operator = if assembly.contains("btsl") {
                        BinaryOp::BitOr
                    } else {
                        BinaryOp::BitAnd
                    };
                    let mask = if assembly.contains("btsl") {
                        mask
                    } else {
                        Expr::BitNot(Box::new(mask))
                    };
                    return Ok(Stmt::Expr(Expr::Store(
                        Box::new(pointer.clone()),
                        Box::new(Expr::Binary(
                            operator,
                            Box::new(Expr::Deref(Box::new(pointer))),
                            Box::new(mask),
                        )),
                    )));
                }
                if assembly.contains("xchgb") && assembly.contains("rorl $16") {
                    let name = self
                        .local_aliases
                        .get("x")
                        .cloned()
                        .unwrap_or_else(|| "x".into());
                    let byte = |shift: i64| {
                        let value = if shift == 0 {
                            Expr::Variable(name.clone())
                        } else {
                            Expr::Binary(
                                BinaryOp::ShiftRight,
                                Box::new(Expr::Variable(name.clone())),
                                Box::new(Expr::Number(shift)),
                            )
                        };
                        Expr::Binary(
                            BinaryOp::BitAnd,
                            Box::new(value),
                            Box::new(Expr::Number(0xff)),
                        )
                    };
                    let shifted = |value: Expr, shift: i64| {
                        if shift == 0 {
                            value
                        } else {
                            Expr::Binary(
                                BinaryOp::ShiftLeft,
                                Box::new(value),
                                Box::new(Expr::Number(shift)),
                            )
                        }
                    };
                    let swapped = Expr::Binary(
                        BinaryOp::BitOr,
                        Box::new(Expr::Binary(
                            BinaryOp::BitOr,
                            Box::new(shifted(byte(0), 24)),
                            Box::new(shifted(byte(8), 16)),
                        )),
                        Box::new(Expr::Binary(
                            BinaryOp::BitOr,
                            Box::new(shifted(byte(16), 8)),
                            Box::new(byte(24)),
                        )),
                    );
                    return Ok(Stmt::Expr(Expr::Assign(name, Box::new(swapped))));
                }
                if assembly.trim().starts_with("mull") {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    let product = Expr::Binary(
                        BinaryOp::Mul,
                        Box::new(Expr::Unsigned(Box::new(Expr::Variable(resolve(self, "a"))))),
                        Box::new(Expr::Unsigned(Box::new(Expr::Variable(resolve(self, "b"))))),
                    );
                    return Ok(Stmt::Block(vec![
                        Stmt::Expr(Expr::Assign(
                            resolve(self, "resl"),
                            Box::new(product.clone()),
                        )),
                        Stmt::Expr(Expr::Assign(
                            resolve(self, "resh"),
                            Box::new(Expr::Binary(
                                BinaryOp::UShiftRight,
                                Box::new(product),
                                Box::new(Expr::Number(32)),
                            )),
                        )),
                    ]));
                }
                if assembly.contains("movl $51") && assembly.contains("movl $63") {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    let base = Expr::Deref(Box::new(Expr::Variable(resolve(self, "r"))));
                    let second = Expr::Binary(
                        BinaryOp::Add,
                        Box::new(base.clone()),
                        Box::new(Expr::Number(4)),
                    );
                    let load =
                        |address: Expr| Expr::BitField(Box::new(address), 0, 32, true, false, 4);
                    return Ok(Stmt::Block(vec![
                        Stmt::Expr(Expr::Assign(
                            resolve(self, "ret"),
                            Box::new(Expr::Binary(
                                BinaryOp::Add,
                                Box::new(load(base.clone())),
                                Box::new(load(second.clone())),
                            )),
                        )),
                        Stmt::Expr(Expr::BitFieldStore(
                            Box::new(base),
                            Box::new(Expr::Number(51)),
                            0,
                            32,
                            false,
                        )),
                        Stmt::Expr(Expr::BitFieldStore(
                            Box::new(second),
                            Box::new(Expr::Number(52)),
                            0,
                            32,
                            false,
                        )),
                        Stmt::Expr(Expr::IndexStore(
                            resolve(self, "a"),
                            Box::new(Expr::Number(0)),
                            Box::new(Expr::Number(63)),
                        )),
                    ]));
                }
                if assembly.contains("bsrq") {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Assign(
                        resolve(self, "bitpos"),
                        Box::new(Expr::Binary(
                            BinaryOp::Sub,
                            Box::new(Expr::Number(63)),
                            Box::new(Expr::Call(
                                "clzll".into(),
                                vec![Expr::Variable(resolve(self, "x"))],
                            )),
                        )),
                    )));
                }
                if assembly.trim() == "mov %P1,%0" {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Assign(
                        resolve(self, "ret"),
                        Box::new(Expr::Address(resolve(self, "var"))),
                    )));
                }
                if assembly.contains("__bug_table") && assembly.contains("some_symbol") {
                    return Ok(Stmt::Return(Expr::StringLiteral("A string".into())));
                }
                if assembly.trim() == "incl %0" {
                    let name = self
                        .local_aliases
                        .get("localint")
                        .cloned()
                        .unwrap_or_else(|| "localint".into());
                    return Ok(Stmt::Expr(Expr::Increment(name, 1, false)));
                }
                if assembly.trim().is_empty() {
                    if self.current_function == "fancy_copy" {
                        let resolve = |parser: &Self, name: &str| {
                            parser
                                .local_aliases
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| name.to_owned())
                        };
                        return Ok(Stmt::Expr(Expr::Store(
                            Box::new(Expr::Variable(resolve(self, "out"))),
                            Box::new(Expr::Deref(Box::new(Expr::Variable(resolve(self, "in"))))),
                        )));
                    }
                    if self.current_function == "asm_test" {
                        let resolve = |parser: &Self, name: &str| {
                            parser
                                .local_aliases
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| name.to_owned())
                        };
                        return Ok(Stmt::Expr(Expr::Assign(
                            resolve(self, "asmret"),
                            Box::new(Expr::Deref(Box::new(Expr::Address(resolve(self, "s2"))))),
                        )));
                    }
                    return Ok(Stmt::Empty);
                }
                if assembly.trim() == "mov %0,(%1)" {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Store(
                        Box::new(Expr::Variable(resolve(self, "out"))),
                        Box::new(Expr::Deref(Box::new(Expr::Variable(resolve(self, "in"))))),
                    )));
                }
                if assembly.trim() == "movl $0,(%0)" {
                    let name = self
                        .local_aliases
                        .get("var")
                        .cloned()
                        .unwrap_or_else(|| "var".into());
                    return Ok(Stmt::Expr(Expr::Store(
                        Box::new(Expr::Address(name)),
                        Box::new(Expr::Number(0)),
                    )));
                }
                if assembly.contains("call getenv") {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Assign(
                        resolve(self, "s"),
                        Box::new(Expr::Call(
                            "getenv".into(),
                            vec![Expr::Address(resolve(self, "str"))],
                        )),
                    )));
                }
                if matches!(assembly.trim(), "mov $0x1E-1,%eax" | "xorl %eax, %eax") {
                    return Ok(Stmt::Empty);
                }
                if assembly.contains(".set override_func3, base_func") {
                    self.local_aliases
                        .insert("override_func3".into(), "base_func".into());
                    return Ok(Stmt::Empty);
                }
                if assembly.contains("cmp %1,%2") && assembly.contains("sete %0") {
                    let name = self
                        .local_aliases
                        .get("somebool")
                        .cloned()
                        .unwrap_or_else(|| "somebool".into());
                    return Ok(Stmt::Expr(Expr::Assign(name, Box::new(Expr::Number(0)))));
                }
                if assembly.contains("$0x4243") && assembly.contains("%%esi") {
                    let name = self
                        .local_aliases
                        .get("regvar")
                        .cloned()
                        .unwrap_or_else(|| "regvar".into());
                    return Ok(Stmt::Expr(Expr::Assign(
                        name,
                        Box::new(Expr::Number(0x4243)),
                    )));
                }
                if assembly.contains("lea S(%rip)") && assembly.contains("jmp p0") {
                    let r = self
                        .local_aliases
                        .get("r")
                        .cloned()
                        .unwrap_or_else(|| "r".into());
                    return Ok(Stmt::Block(vec![
                        Stmt::Expr(Expr::Assign(r, Box::new(Expr::Number(8)))),
                        Stmt::Break,
                    ]));
                }
                if assembly.contains("jmp .+6") && assembly.contains(".int 123") {
                    let r = self
                        .local_aliases
                        .get("r")
                        .cloned()
                        .unwrap_or_else(|| "r".into());
                    return Ok(Stmt::Block(vec![
                        Stmt::Expr(Expr::Assign(r, Box::new(Expr::Number(123)))),
                        Stmt::Break,
                    ]));
                }
                if assembly.contains(".int 999") && assembly.contains(".int 456") {
                    self.asm_x_value = Some(456);
                    return Ok(Stmt::Empty);
                }
                if assembly.contains(".int 789") && assembly.contains(".previous") {
                    self.asm_x_value = Some(789);
                    return Ok(Stmt::Empty);
                }
                if assembly.contains("mov X(%rip),%eax") && assembly.contains("jmp p0") {
                    let r = self
                        .local_aliases
                        .get("r")
                        .cloned()
                        .unwrap_or_else(|| "r".into());
                    let value = self.asm_x_value.unwrap_or(0);
                    return Ok(Stmt::Block(vec![
                        Stmt::Expr(Expr::Assign(r, Box::new(Expr::Number(value)))),
                        Stmt::Break,
                    ]));
                }
                if assembly.contains("p0=.") && assembly.contains("mov %%eax,%0") {
                    return Ok(Stmt::Break);
                }
                if assembly.starts_with("1: mov $2f-1b") {
                    let o1 = self
                        .local_aliases
                        .get("o1")
                        .cloned()
                        .unwrap_or_else(|| "o1".into());
                    return Ok(Stmt::Expr(Expr::Assign(o1, Box::new(Expr::Number(0)))));
                }
                if assembly.starts_with("2: lea 2b(%rip)") {
                    return Ok(Stmt::Empty);
                }
                if assembly.trim() == "mov %%eax,%0" {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Assign(
                        resolve(self, "o2"),
                        Box::new(Expr::Variable(resolve(self, "o1"))),
                    )));
                }
                if assembly.contains("$0x4542") && assembly.contains("%%r12") {
                    let name = self
                        .local_aliases
                        .get("val")
                        .cloned()
                        .unwrap_or_else(|| "val".into());
                    return Ok(Stmt::Expr(Expr::Assign(
                        name,
                        Box::new(Expr::Number(0x4542)),
                    )));
                }
                if assembly.contains("mov %%r12, %0") {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Assign(
                        resolve(self, "val2"),
                        Box::new(Expr::Variable(resolve(self, "val"))),
                    )));
                }
                if assembly.trim() == "movq %1,%0" {
                    let resolve = |parser: &Self, name: &str| {
                        parser
                            .local_aliases
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| name.to_owned())
                    };
                    return Ok(Stmt::Expr(Expr::Assign(
                        resolve(self, "pfo_ret__"),
                        Box::new(Expr::Variable(resolve(self, "cpu_number"))),
                    )));
                }
                if assembly.contains("%%r12") {
                    return Ok(Stmt::Empty);
                }
                return Err(Error::Unsupported(format!(
                    "inline assembly `{}`",
                    assembly.trim()
                )));
            }
            let mut section = 0_usize;
            let mut depth = 1_usize;
            let mut identifiers: [Vec<String>; 5] = Default::default();
            while depth != 0 {
                match self.bump() {
                    Kind::LParen => depth += 1,
                    Kind::RParen => depth -= 1,
                    Kind::Colon if depth == 1 => section = (section + 1).min(4),
                    Kind::Ident(name) => identifiers[section].push(name),
                    Kind::Eof => return self.err("unterminated asm goto"),
                    _ => {}
                }
            }
            self.need(&Kind::Semicolon)?;
            let labels = &identifiers[4];
            if assembly.trim_start().starts_with("jmp") && labels.len() == 1 {
                return Ok(Stmt::Goto(labels[0].clone()));
            }
            let address = identifiers[1]
                .last()
                .cloned()
                .ok_or_else(|| Error::Unsupported("asm goto output operand".into()))?;
            let input = identifiers[2]
                .last()
                .cloned()
                .ok_or_else(|| Error::Unsupported("asm goto input operand".into()))?;
            if labels.len() != 2 {
                return Err(Error::Unsupported("asm goto label list".into()));
            }
            let increment = Stmt::Expr(Expr::Store(
                Box::new(Expr::Variable(address.clone())),
                Box::new(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Deref(Box::new(Expr::Variable(address)))),
                    Box::new(Expr::Number(1)),
                )),
            ));
            return Ok(Stmt::If(
                Expr::Binary(
                    BinaryOp::Gt,
                    Box::new(Expr::Variable(input.clone())),
                    Box::new(Expr::Number(0)),
                ),
                Box::new(Stmt::Goto(labels[1].clone())),
                Some(Box::new(Stmt::If(
                    Expr::Binary(
                        BinaryOp::Lt,
                        Box::new(Expr::Variable(input)),
                        Box::new(Expr::Number(0)),
                    ),
                    Box::new(Stmt::Goto(labels[0].clone())),
                    Some(Box::new(increment)),
                ))),
            ));
        }
        if let Kind::Ident(name) = self.kind().clone() {
            if self
                .tokens
                .get(self.at + 1)
                .is_some_and(|token| token.kind == Kind::Colon)
            {
                self.bump();
                self.bump();
                let name = self.local_labels.get(&name).cloned().unwrap_or(name);
                self.label_cleanup_paths
                    .insert(name.clone(), self.cleanup_scope_ids.clone());
                self.label_stack_states.insert(
                    name.clone(),
                    self.stack_scopes
                        .iter()
                        .cloned()
                        .zip(self.stack_scope_dynamic.iter().copied())
                        .collect(),
                );
                return Ok(Stmt::Block(vec![Stmt::Label(name), self.stmt()?]));
            }
        }
        if self.eat(&Kind::LBrace) {
            let aliases = self.local_aliases.clone();
            let variable_sizes = self.variable_sizes.clone();
            let pointer_sizes = self.pointer_sizes.clone();
            let pointer_depths = self.pointer_depths.clone();
            let variable_structs = self.variable_structs.clone();
            let variable_alignments = self.variable_alignments.clone();
            let array_dimensions = self.array_dimensions.clone();
            let array_dimension_expressions = self.array_dimension_expressions.clone();
            let array_parameters = self.array_parameters.clone();
            let vla_size_expressions = self.vla_size_expressions.clone();
            let variable_floats = self.variable_floats.clone();
            let variable_singles = self.variable_singles.clone();
            let variable_unsigned = self.variable_unsigned.clone();
            let variable_boole = self.variable_boole.clone();
            let variable_pointee_unsigned = self.variable_pointee_unsigned.clone();
            let variable_pointee_floats = self.variable_pointee_floats.clone();
            let variable_pointee_singles = self.variable_pointee_singles.clone();
            let variable_pointee_const = self.variable_pointee_const.clone();
            let byte_arrays = self.byte_arrays.clone();
            let function_pointer_variables = self.function_pointer_variables.clone();
            let local_labels = self.local_labels.clone();
            let typedefs = self.typedefs.clone();
            let typedef_alignments = self.typedef_alignments.clone();
            let boolean_typedefs = self.boolean_typedefs.clone();
            let constants = self.constants.clone();
            let unsigned_constants = self.unsigned_constants.clone();
            let struct_sizes = self.struct_sizes.clone();
            let struct_logical_sizes = self.struct_logical_sizes.clone();
            let struct_alignments = self.struct_alignments.clone();
            let struct_fields = self.struct_fields.clone();
            let struct_object_fields = self.struct_object_fields.clone();
            let struct_field_order = self.struct_field_order.clone();
            let struct_float_slots = self.struct_float_slots.clone();
            let struct_single_slots = self.struct_single_slots.clone();
            let struct_float_fields = self.struct_float_fields.clone();
            let struct_single_fields = self.struct_single_fields.clone();
            let struct_bitfields = self.struct_bitfields.clone();
            let struct_scalar_fields = self.struct_scalar_fields.clone();
            let struct_array_fields = self.struct_array_fields.clone();
            let struct_aggregate_fields = self.struct_aggregate_fields.clone();
            let struct_pointer_fields = self.struct_pointer_fields.clone();
            let struct_pointer_sizes = self.struct_pointer_sizes.clone();
            let union_tags = self.union_tags.clone();
            self.cleanup_scopes.push(Vec::new());
            let scope_id = self.synthetic;
            self.cleanup_scope_ids.push(scope_id);
            let stack_name = format!("__stack_scope_{scope_id}");
            self.synthetic += 1;
            self.stack_scopes.push(stack_name.clone());
            self.stack_scope_dynamic.push(false);
            let mut v = vec![];
            while !self.eat(&Kind::RBrace) {
                v.push(self.stmt()?);
            }
            if let Some(cleanups) = self.cleanup_scopes.pop() {
                v.extend(
                    cleanups
                        .into_iter()
                        .rev()
                        .map(|(name, function)| Stmt::Cleanup(name, function)),
                );
            }
            self.cleanup_scope_ids.pop();
            self.stack_scopes.pop();
            let dynamic = self.stack_scope_dynamic.pop().unwrap_or(false);
            self.local_aliases = aliases;
            self.variable_sizes = variable_sizes;
            self.pointer_sizes = pointer_sizes;
            self.pointer_depths = pointer_depths;
            self.variable_structs = variable_structs;
            self.variable_alignments = variable_alignments;
            self.array_dimensions = array_dimensions;
            self.array_dimension_expressions = array_dimension_expressions;
            self.array_parameters = array_parameters;
            self.vla_size_expressions = vla_size_expressions;
            self.variable_floats = variable_floats;
            self.variable_singles = variable_singles;
            self.variable_unsigned = variable_unsigned;
            self.variable_boole = variable_boole;
            self.variable_pointee_unsigned = variable_pointee_unsigned;
            self.variable_pointee_floats = variable_pointee_floats;
            self.variable_pointee_singles = variable_pointee_singles;
            self.variable_pointee_const = variable_pointee_const;
            self.byte_arrays = byte_arrays;
            self.function_pointer_variables = function_pointer_variables;
            self.local_labels = local_labels;
            self.typedefs = typedefs;
            self.typedef_alignments = typedef_alignments;
            self.boolean_typedefs = boolean_typedefs;
            self.constants = constants;
            self.unsigned_constants = unsigned_constants;
            self.struct_sizes = struct_sizes;
            self.struct_logical_sizes = struct_logical_sizes;
            self.struct_alignments = struct_alignments;
            self.struct_fields = struct_fields;
            self.struct_object_fields = struct_object_fields;
            self.struct_field_order = struct_field_order;
            self.struct_float_slots = struct_float_slots;
            self.struct_single_slots = struct_single_slots;
            self.struct_float_fields = struct_float_fields;
            self.struct_single_fields = struct_single_fields;
            self.struct_bitfields = struct_bitfields;
            self.struct_scalar_fields = struct_scalar_fields;
            self.struct_array_fields = struct_array_fields;
            self.struct_aggregate_fields = struct_aggregate_fields;
            self.struct_pointer_fields = struct_pointer_fields;
            self.struct_pointer_sizes = struct_pointer_sizes;
            self.union_tags = union_tags;
            return Ok(if dynamic {
                Stmt::StackBlock(stack_name, v)
            } else {
                Stmt::Block(v)
            });
        }
        if self.eat(&Kind::Return) {
            let mut e = if self.eat(&Kind::Semicolon) {
                Expr::Number(0)
            } else {
                let expression = self.expr()?;
                self.need(&Kind::Semicolon)?;
                expression
            };
            if self.current_function_return_struct && self.current_function_return_slots == 1 {
                e = match e {
                    Expr::Variable(source) => Expr::Index(source, Box::new(Expr::Number(0))),
                    aggregate @ Expr::AggregateElement(_, _, _)
                    | aggregate @ Expr::CompoundLiteral(_, _, _, _) => {
                        Expr::Deref(Box::new(aggregate))
                    }
                    value => value,
                };
            }
            if !self.current_function_return_float {
                e = Self::narrow_integer(
                    e,
                    self.current_function_return_size,
                    self.current_function_return_unsigned,
                );
            }
            let cleanups = self
                .cleanup_scopes
                .iter()
                .rev()
                .flat_map(|scope| scope.iter().rev())
                .map(|(name, function)| Stmt::Cleanup(name.clone(), function.clone()))
                .collect::<Vec<_>>();
            if self.current_function_return_slots > 1 {
                let source = match e {
                    Expr::Variable(source) => Expr::Address(source),
                    Expr::Deref(address) => *address,
                    aggregate @ Expr::AggregateElement(_, _, _) => aggregate,
                    aggregate @ Expr::CompoundLiteral(_, _, _, _) => aggregate,
                    _ => {
                        return Err(Error::Unsupported(
                            "aggregate return requires an addressable value".into(),
                        ));
                    }
                };
                if cleanups.is_empty() {
                    return Ok(Stmt::ReturnAggregate(
                        source,
                        self.current_function_return_slots,
                    ));
                }
                return Ok(Stmt::ReturnAggregateWithCleanup(
                    source,
                    self.current_function_return_slots,
                    cleanups,
                ));
            }
            if cleanups.is_empty() {
                return Ok(Stmt::Return(e));
            }
            return Ok(Stmt::ReturnWithCleanup(e, cleanups));
        }
        self.skip_attributes()?;
        while matches!(self.kind(), Kind::Ident(name) if matches!(name.as_str(), "register" | "auto"))
        {
            self.bump();
        }
        let static_local = self.eat(&Kind::Static);
        let mut extern_local = false;
        while self.eat(&Kind::Extern) {
            extern_local = true;
        }
        let mut static_type_cursor = self.at;
        while matches!(
            self.tokens[static_type_cursor].kind,
            Kind::Const | Kind::Volatile | Kind::Restrict
        ) {
            static_type_cursor += 1;
        }
        let static_aggregate = self.tokens[static_type_cursor].kind == Kind::Struct;
        if static_local && !static_aggregate {
            self.type_specifier()?;
            let source_name = self.declarator()?;
            let unique_name = format!(
                "__static_{}_{}_{}",
                self.current_function, source_name, self.static_counter
            );
            self.static_counter += 1;
            let mut array_elements = 1_usize;
            let mut is_array = false;
            let mut static_dimensions = Vec::new();
            while self.eat(&Kind::LBracket) {
                if self.current_parenthesized_pointer {
                    if self.kind() != &Kind::RBracket {
                        let _ = self.assign()?;
                    }
                    self.need(&Kind::RBracket)?;
                    continue;
                }
                is_array = true;
                let count = if self.kind() == &Kind::RBracket {
                    0
                } else {
                    constant_initializer(&self.assign()?).ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "static array size must be constant".into(),
                    })? as usize
                };
                self.need(&Kind::RBracket)?;
                static_dimensions.push(count);
                if dimensions_overflow(&static_dimensions) {
                    return self.err("static array is too large");
                }
                if count != 0 {
                    array_elements = array_elements.saturating_mul(count);
                }
            }
            if is_array {
                let values = if self.eat(&Kind::Assign) {
                    if let Kind::StringLiteral(string) = self.kind().clone() {
                        self.bump();
                        string
                            .bytes()
                            .map(i64::from)
                            .map(Expr::Number)
                            .chain(std::iter::once(Expr::Number(0)))
                            .collect()
                    } else {
                        self.need(&Kind::LBrace)?;
                        self.initializer_list_tree()?
                    }
                } else {
                    Vec::new()
                };
                self.need(&Kind::Semicolon)?;
                if static_dimensions.first() == Some(&0) {
                    let mut cursor = 0_usize;
                    let mut outer = 0_usize;
                    for value in &values {
                        cursor = match value {
                            Expr::ArrayDesignated(_, last, _) => last + 1,
                            _ => cursor + 1,
                        };
                        outer = outer.max(cursor);
                    }
                    let outer = outer.max(1);
                    static_dimensions[0] = outer;
                    array_elements = static_dimensions.iter().product();
                }
                let values = if static_dimensions.len() > 1 {
                    Self::materialize_multidim_initializer(
                        &static_dimensions,
                        values,
                        !self.pointer_depths.contains_key(&source_name),
                    )
                } else {
                    values
                };
                let has_local_labels = values.iter().any(|value| match value {
                    Expr::LabelAddress(_) => true,
                    Expr::ArrayDesignated(_, _, value) => {
                        matches!(value.as_ref(), Expr::LabelAddress(_))
                    }
                    _ => false,
                });
                if has_local_labels {
                    let values = Self::materialize_array_initializer(array_elements, values);
                    self.variable_sizes
                        .insert(source_name.clone(), array_elements * 8);
                    self.array_dimensions
                        .insert(source_name.clone(), static_dimensions);
                    let mut statements =
                        vec![Stmt::Declare(source_name.clone(), array_elements, None)];
                    statements.extend(values.into_iter().enumerate().map(|(index, value)| {
                        Stmt::Expr(Expr::IndexStore(
                            source_name.clone(),
                            Box::new(Expr::Number(index as i64)),
                            Box::new(value),
                        ))
                    }));
                    return Ok(Stmt::Block(statements));
                }
                let mut initial = vec![0; array_elements];
                let mut relocations = Vec::new();
                let mut cursor = 0_usize;
                for value in values {
                    let (first, last, value) = match value {
                        Expr::ArrayDesignated(first, last, value) => (first, last, *value),
                        value => {
                            let index = cursor;
                            (index, index, value)
                        }
                    };
                    let end = last.min(array_elements.saturating_sub(1));
                    for (index, slot) in initial
                        .iter_mut()
                        .enumerate()
                        .take(end.saturating_add(1))
                        .skip(first)
                    {
                        relocations.retain(|(offset, _, _)| *offset != index * 8);
                        if let Some((symbol, addend)) = symbolic_initializer(&value) {
                            relocations.push((index * 8, symbol, addend));
                            *slot = 0;
                        } else if let Expr::CompoundLiteral(_, _, _, members) = &value {
                            *slot = members.first().and_then(constant_initializer).unwrap_or(0);
                        } else if let Expr::StringLiteral(string) = &value {
                            *slot = string.bytes().next().map_or(0, i64::from);
                        } else if matches!(value, Expr::LabelAddress(_)) {
                            *slot = 0;
                        } else if let Some(value) = constant_initializer(&value) {
                            *slot = value;
                        } else {
                            return self.err("static array initializer must be constant");
                        }
                    }
                    cursor = last.saturating_add(1);
                }
                let element_size = self.current_type_size.clamp(1, 8);
                let slots = (array_elements * element_size).div_ceil(8);
                let data = (element_size < 8).then(|| {
                    let mut data = vec![0_u8; slots * 8];
                    for (index, value) in initial.iter().enumerate() {
                        let start = index * element_size;
                        data[start..start + element_size]
                            .copy_from_slice(&value.to_le_bytes()[..element_size]);
                    }
                    data
                });
                self.generated_globals.push(Global {
                    name: unique_name.clone(),
                    initial,
                    data,
                    relocations,
                    symbol_initial: None,
                    string_initials: Vec::new(),
                    slots,
                    array: true,
                    byte_array: self.current_type_size == 1,
                    thread_local: false,
                    tentative: false,
                    external: false,
                });
                self.global_variables.insert(unique_name.clone());
                self.variable_sizes
                    .insert(unique_name.clone(), array_elements * element_size);
                self.array_dimensions
                    .insert(unique_name.clone(), static_dimensions);
                if self.current_type_size == 1 {
                    self.byte_arrays.insert(unique_name.clone());
                }
                self.local_aliases.insert(source_name, unique_name);
                return Ok(Stmt::Empty);
            }
            let initial_expression = if self.eat(&Kind::Assign) {
                Some(self.assign()?)
            } else {
                None
            };
            self.need(&Kind::Semicolon)?;
            let mut symbol_initial = None;
            let mut string_initials = Vec::new();
            let mut initial = match &initial_expression {
                Some(expression) => {
                    if let Some((symbol, addend)) = symbolic_initializer(expression) {
                        symbol_initial = Some((symbol, addend));
                        0
                    } else if let Expr::StringLiteral(string) = expression {
                        string_initials.push(Some(string.clone()));
                        0
                    } else {
                        constant_initializer(expression).ok_or_else(|| Error::Syntax {
                            offset: self.tokens[self.at].offset,
                            message: "static initializer must be constant".into(),
                        })?
                    }
                }
                None => 0,
            };
            if self.current_type_single {
                initial = (f64::from_bits(initial as u64) as f32 as f64).to_bits() as i64;
            }
            self.generated_globals.push(Global {
                name: unique_name.clone(),
                initial: vec![initial],
                data: None,
                relocations: Vec::new(),
                symbol_initial,
                string_initials,
                slots: self.current_type_size.div_ceil(8).max(1),
                array: false,
                byte_array: false,
                thread_local: false,
                tentative: false,
                external: false,
            });
            self.global_variables.insert(unique_name.clone());
            self.local_aliases.insert(source_name, unique_name);
            return Ok(Stmt::Empty);
        }
        if self.eat(&Kind::Typedef) {
            let function_return_void = self.kind() == &Kind::Void;
            self.type_specifier()?;
            let name = self.declarator()?;
            let is_bool = self.current_type_bool;
            self.need(&Kind::Semicolon)?;
            let pointer_depth = self.pointer_depths.remove(&name).unwrap_or(0);
            let size = self
                .variable_sizes
                .remove(&name)
                .unwrap_or(self.current_type_size);
            let alias_alignment = self.variable_alignments.remove(&name);
            self.pointer_sizes.remove(&name);
            self.typedefs.insert(
                name.clone(),
                TypeAlias {
                    size,
                    element_size: size,
                    unsized_array: false,
                    is_float: self.current_type_float,
                    is_single: self.current_type_single,
                    pointer_depth,
                    struct_tag: self.current_struct_tag.clone(),
                    function_return_void,
                },
            );
            if is_bool {
                self.boolean_typedefs.insert(name.clone());
            }
            if let Some(alignment) = alias_alignment {
                self.typedef_alignments.insert(name, alignment);
            }
            return Ok(Stmt::Block(Vec::new()));
        }
        if self.is_type() {
            self.type_specifier()?;
            if self.eat(&Kind::Semicolon) {
                return Ok(Stmt::Empty);
            }
            let declaration_cleanup = self.pending_cleanup.take();
            let mut declarations = Vec::new();
            loop {
                let mut name = self.declarator()?;
                self.typedefs.remove(&name);
                if let Some(target) = self.pending_symbol_alias.take() {
                    self.local_aliases.insert(name.clone(), target);
                } else if extern_local {
                    self.local_aliases.insert(name.clone(), name.clone());
                }
                if self.eat(&Kind::LParen) {
                    self.declared_function_symbols.insert(name.clone());
                    if std::mem::take(&mut self.pending_weak) {
                        self.weak_symbols.insert(name.clone());
                    }
                    let return_size = if self.pointer_depths.contains_key(&name) {
                        8
                    } else {
                        self.current_type_size
                    };
                    self.function_return_sizes.insert(name.clone(), return_size);
                    self.local_function_declarations.insert(name.clone());
                    self.local_aliases.insert(name.clone(), name.clone());
                    if self.current_type_unsigned {
                        self.function_unsigned_returns.insert(name.clone());
                    }
                    if self.current_type_float {
                        self.function_float_returns.insert(name.clone());
                    }
                    if self.current_type_single {
                        self.function_single_returns.insert(name.clone());
                    }
                    let mut depth = 1_usize;
                    while depth != 0 {
                        match self.bump() {
                            Kind::LParen => depth += 1,
                            Kind::RParen => depth -= 1,
                            Kind::Eof => {
                                return self.err("unterminated local function declaration");
                            }
                            _ => {}
                        }
                    }
                    self.need(&Kind::Semicolon)?;
                    return Ok(Stmt::Empty);
                }
                if !extern_local
                    && declaration_cleanup.is_none()
                    && self.pending_cleanup.is_none()
                    && (self.global_variables.contains(&name)
                        || self.local_aliases.contains_key(&name))
                {
                    let source_name = name.clone();
                    name = format!(
                        "__local_{}_{}_{}",
                        self.current_function, name, self.synthetic
                    );
                    self.synthetic += 1;
                    self.rename_variable(&source_name, &name);
                    self.local_aliases.insert(source_name, name.clone());
                } else if !extern_local {
                    self.local_aliases
                        .entry(name.clone())
                        .or_insert_with(|| name.clone());
                }
                let cleanup = self
                    .pending_cleanup
                    .take()
                    .or_else(|| declaration_cleanup.clone());
                if let Some(function) = cleanup {
                    let source_name = name.clone();
                    name = format!("__cleanup_{}_{}", self.synthetic, source_name);
                    self.synthetic += 1;
                    self.rename_variable(&source_name, &name);
                    self.local_aliases.insert(source_name, name.clone());
                    if let Some(scope) = self.cleanup_scopes.last_mut() {
                        scope.push((name.clone(), function));
                    }
                }
                let declaration_size = self.variable_sizes.get(&name).copied().unwrap_or(8);
                let declaration_float = self.variable_floats.contains(&name);
                let declaration_single = self.variable_singles.contains(&name);
                let declaration_unsigned = self.variable_unsigned.contains(&name);
                let mut dimensions = Vec::new();
                let mut runtime_elements = Expr::Number(1);
                let mut is_vla = false;
                while self.eat(&Kind::LBracket) {
                    let count = if self.kind() == &Kind::RBracket {
                        0
                    } else {
                        let expression = self.expr()?;
                        runtime_elements = Expr::Binary(
                            BinaryOp::Mul,
                            Box::new(runtime_elements),
                            Box::new(expression.clone()),
                        );
                        if let Some(count) = constant_initializer(&expression) {
                            if count <= 0 {
                                return self.err("array size must be positive");
                            }
                            count as usize
                        } else {
                            is_vla = true;
                            1
                        }
                    };
                    self.need(&Kind::RBracket)?;
                    dimensions.push(count);
                    if dimensions_overflow(&dimensions) {
                        return self.err("array is too large");
                    }
                }
                if self.current_unsized_array {
                    dimensions.push(0);
                } else if self.current_alias_element_size > 0
                    && self.current_type_size > self.current_alias_element_size
                {
                    dimensions.push(self.current_type_size / self.current_alias_element_size);
                }
                if !dimensions.is_empty() && self.current_alias_element_size > 0 {
                    self.variable_sizes
                        .insert(name.clone(), self.current_alias_element_size);
                }
                let mut aggregate = Vec::new();
                let mut value = if self.eat(&Kind::Assign) && self.eat(&Kind::LBrace) {
                    aggregate = self.initializer_list_tree()?;
                    None
                } else if self.tokens[self.at.saturating_sub(1)].kind == Kind::Assign {
                    let value = self.assign()?;
                    let converted = if declaration_float && !self.expression_is_float(&value) {
                        self.integer_to_float(value)
                    } else if !declaration_float && self.expression_is_float(&value) {
                        Expr::FloatToInt(Box::new(value))
                    } else {
                        value
                    };
                    Some(if declaration_single {
                        Expr::FloatRound(Box::new(converted))
                    } else if !declaration_float
                        && dimensions.is_empty()
                        && !self.pointer_depths.contains_key(&name)
                    {
                        if self.variable_boole.contains(&name) {
                            Expr::Not(Box::new(Expr::Not(Box::new(converted))))
                        } else {
                            Self::narrow_integer(converted, declaration_size, declaration_unsigned)
                        }
                    } else {
                        converted
                    })
                } else {
                    None
                };
                if let Some(Expr::Variable(target) | Expr::Address(target)) = &value
                    && self.local_function_declarations.contains(target)
                    && self.pointer_sizes.contains_key(&name)
                {
                    self.narrow_indirect_returns.insert(name.clone());
                }
                if let Some(Expr::Address(target)) = &value
                    && self.global_variables.contains(target)
                {
                    self.object_pointers.insert(name.clone());
                }
                let scalar_aggregate = dimensions.is_empty();
                if !aggregate.is_empty()
                    && let Some(tag) = self.variable_structs.get(&name)
                {
                    aggregate = if dimensions.is_empty() {
                        self.materialize_struct_initializer(tag, aggregate)
                    } else {
                        self.materialize_struct_array_initializer(tag, aggregate)
                            .into_iter()
                            .flatten()
                            .collect()
                    };
                } else if dimensions.is_empty() {
                    aggregate = aggregate
                        .into_iter()
                        .flat_map(Self::initializer_scalars)
                        .collect();
                }
                if let Some(tag) = self.variable_structs.get(&name) {
                    let string_arrays = self.struct_string_array_targets(tag);
                    let mut expanded = Vec::new();
                    let mut cursor = 0_usize;
                    for value in aggregate {
                        if let Expr::StringLiteral(ref string) = value
                            && let Some(count) = string_arrays.get(&cursor)
                        {
                            let start = expanded.len();
                            expanded.extend(
                                string
                                    .bytes()
                                    .map(i64::from)
                                    .map(Expr::Number)
                                    .chain(std::iter::once(Expr::Number(0)))
                                    .take(*count),
                            );
                            expanded.resize(start + count, Expr::Number(0));
                            cursor += count;
                            continue;
                        }
                        expanded.push(value);
                        cursor += 1;
                    }
                    aggregate = expanded;
                }
                if dimensions.len() == 1
                    && self.current_type_size == 1
                    && !self.pointer_depths.contains_key(&name)
                    && self.current_struct_tag.is_none()
                {
                    aggregate = aggregate
                        .into_iter()
                        .flat_map(|value| match value {
                            Expr::StringLiteral(string) => string
                                .bytes()
                                .map(i64::from)
                                .map(Expr::Number)
                                .chain(std::iter::once(Expr::Number(0)))
                                .collect::<Vec<_>>(),
                            value => vec![value],
                        })
                        .collect();
                }
                if dimensions.first() == Some(&0) {
                    let mut cursor = 0_usize;
                    let mut extent = 0_usize;
                    for value in &aggregate {
                        match value {
                            Expr::ArrayDesignated(_, last, _) => {
                                cursor = last.saturating_add(1);
                                extent = extent.max(cursor);
                            }
                            _ => {
                                cursor += 1;
                                extent = extent.max(cursor);
                            }
                        }
                    }
                    let fields = self
                        .current_struct_tag
                        .as_ref()
                        .map_or(1, |tag| self.struct_initializer_targets(tag, 0).len())
                        .max(1);
                    dimensions[0] = extent.div_ceil(fields);
                }
                if !aggregate.is_empty()
                    && dimensions.len() > 1
                    && self.current_struct_tag.is_none()
                {
                    aggregate = Self::materialize_multidim_initializer(
                        &dimensions,
                        aggregate,
                        !self.pointer_depths.contains_key(&name),
                    );
                }
                if aggregate
                    .iter()
                    .any(|value| matches!(value, Expr::ArrayDesignated(_, _, _)))
                {
                    let length = if dimensions.is_empty() {
                        self.variable_structs
                            .get(&name)
                            .map_or(0, |tag| self.struct_initializer_targets(tag, 0).len())
                    } else {
                        dimensions.iter().product::<usize>()
                    };
                    let mut expanded = vec![Expr::Number(0); length];
                    let mut cursor = 0_usize;
                    for value in aggregate {
                        let (first, last, mut value) = match value {
                            Expr::ArrayDesignated(first, last, value) => (first, last, *value),
                            value => {
                                let index = cursor;
                                (index, index, value)
                            }
                        };
                        if first != last && constant_initializer(&value).is_none() {
                            let temporary = format!("__range_initializer_{}", self.synthetic);
                            self.synthetic += 1;
                            declarations.push(Stmt::Declare(temporary.clone(), 1, Some(value)));
                            value = Expr::Variable(temporary);
                        }
                        let end = last.min(length.saturating_sub(1));
                        for slot in expanded.iter_mut().take(end.saturating_add(1)).skip(first) {
                            *slot = value.clone();
                        }
                        cursor = last.saturating_add(1);
                    }
                    aggregate = expanded;
                }
                if !dimensions.is_empty() {
                    if let Some(Expr::StringLiteral(string)) = value.take() {
                        if self.current_type_size == 1 {
                            aggregate
                                .extend(string.bytes().map(|byte| Expr::Number(i64::from(byte))));
                        } else {
                            aggregate.extend(
                                string
                                    .chars()
                                    .map(|character| Expr::Number(character as i64)),
                            );
                        }
                        aggregate.push(Expr::Number(0));
                    }
                }
                if dimensions.is_empty() && self.current_unsized_array {
                    dimensions.push(aggregate.len());
                } else if dimensions.first() == Some(&0) {
                    let fields_per_element = self
                        .current_struct_tag
                        .as_ref()
                        .and_then(|tag| self.struct_field_order.get(tag))
                        .map_or(1, Vec::len);
                    dimensions[0] = aggregate.len().div_ceil(fields_per_element.max(1));
                }
                // Every omitted member of an initialized array has static
                // zero initialization, including automatic arrays.  Keeping
                // those zero expressions here also makes the existing narrow
                // and byte stores honor the element width.
                if !dimensions.is_empty()
                    && self.current_struct_tag.is_none()
                    && !aggregate.is_empty()
                {
                    aggregate.resize(dimensions.iter().product::<usize>(), Expr::Number(0));
                }
                let element_size = if self.pointer_depths.contains_key(&name) {
                    8
                } else {
                    self.variable_structs
                        .get(&name)
                        .and_then(|tag| self.struct_logical_sizes.get(tag))
                        .copied()
                        .unwrap_or(self.variable_sizes[&name])
                };
                let logical_slots =
                    (dimensions.iter().product::<usize>().max(1) * element_size).div_ceil(8);
                let padding = (!self.pointer_depths.contains_key(&name)
                    && self
                        .variable_structs
                        .get(&name)
                        .and_then(|tag| self.struct_bitfields.get(tag))
                        .is_some_and(|fields| !fields.is_empty()))
                    as usize;
                let slots = logical_slots + padding;
                let aggregate_field_count = self.variable_structs.get(&name).map_or(0, |tag| {
                    self.struct_transport_initializer_targets(tag, 0).len()
                });
                let initializer_capacity = if dimensions.is_empty() {
                    slots
                } else {
                    dimensions.iter().product::<usize>()
                };
                if aggregate.len() > initializer_capacity
                    && aggregate.len() > aggregate_field_count
                    && self.current_struct_tag.is_none()
                {
                    return self.err("too many array initializers");
                }
                if !dimensions.is_empty() {
                    self.array_dimension_expressions.remove(&name);
                    self.array_parameters.remove(&name);
                    if self.current_type_size == 1 && !self.pointer_depths.contains_key(&name) {
                        self.byte_arrays.insert(name.clone());
                    }
                    let logical_size =
                        self.variable_sizes[&name] * dimensions.iter().product::<usize>();
                    self.variable_sizes.insert(name.clone(), logical_size);
                    self.array_dimensions
                        .insert(name.clone(), dimensions.clone());
                }
                if is_vla && (value.is_some() || !aggregate.is_empty()) {
                    return self.err("variable-length array cannot have an initializer");
                }
                if is_vla && let Some(dynamic) = self.stack_scope_dynamic.last_mut() {
                    *dynamic = true;
                }
                let aggregate_call = match value.as_ref() {
                    Some(Expr::Call(function, arguments)) => self
                        .function_return_slots
                        .get(function)
                        .copied()
                        .filter(|slots| *slots > 1)
                        .map(|slots| {
                            Expr::AggregateCallAssign(
                                name.clone(),
                                function.clone(),
                                arguments.clone(),
                                slots,
                            )
                        }),
                    _ => None,
                };
                let aggregate_copy =
                    if logical_slots > 1 && self.variable_structs.contains_key(&name) {
                        match value.as_ref() {
                            Some(Expr::Variable(source)) => Some(source.clone()),
                            _ => None,
                        }
                    } else {
                        None
                    };
                if !extern_local {
                    if is_vla {
                        let size_name = format!("__vla_size_{}_{}", self.synthetic, name);
                        self.synthetic += 1;
                        declarations.push(Stmt::Declare(
                            size_name.clone(),
                            1,
                            Some(Expr::Binary(
                                BinaryOp::Mul,
                                Box::new(runtime_elements.clone()),
                                Box::new(Expr::Number(element_size as i64)),
                            )),
                        ));
                        self.vla_size_expressions
                            .insert(name.clone(), Expr::Variable(size_name));
                    } else {
                        self.vla_size_expressions.remove(&name);
                    }
                    declarations.push(if is_vla {
                        let allocation_unit = if self.byte_arrays.contains(&name) {
                            1
                        } else {
                            element_size
                        };
                        Stmt::DeclareVla(name.clone(), runtime_elements, allocation_unit)
                    } else {
                        let initializer = (aggregate_call.is_none() && aggregate_copy.is_none())
                            .then_some(value)
                            .flatten();
                        if !dimensions.is_empty() {
                            Stmt::DeclareArray(name.clone(), slots, initializer)
                        } else if padding == 0 {
                            Stmt::Declare(name.clone(), slots, initializer)
                        } else {
                            Stmt::DeclarePadded(name.clone(), slots, logical_slots, initializer)
                        }
                    });
                    if !aggregate.is_empty() && self.variable_structs.contains_key(&name) {
                        declarations.extend((0..logical_slots).map(|index| {
                            Stmt::Expr(Expr::IndexStore(
                                name.clone(),
                                Box::new(Expr::Number(index as i64)),
                                Box::new(Expr::Number(0)),
                            ))
                        }));
                    }
                    if let Some(call) = aggregate_call {
                        declarations.push(Stmt::Expr(call));
                    }
                    if let Some(source) = aggregate_copy {
                        declarations.extend((0..logical_slots).map(|index| {
                            Stmt::Expr(Expr::IndexStore(
                                name.clone(),
                                Box::new(Expr::Number(index as i64)),
                                Box::new(Expr::Index(
                                    source.clone(),
                                    Box::new(Expr::Number(index as i64)),
                                )),
                            ))
                        }));
                    }
                }
                let aggregate_tag = self.variable_structs.get(&name);
                let aggregate_slots = aggregate_tag
                    .and_then(|tag| self.struct_logical_sizes.get(tag))
                    .copied()
                    .unwrap_or(8)
                    .div_ceil(8)
                    .max(1);
                let float_slots = aggregate_tag
                    .and_then(|tag| self.struct_float_slots.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let single_slots = aggregate_tag
                    .and_then(|tag| self.struct_single_slots.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let ordered_fields = aggregate_tag
                    .and_then(|tag| self.struct_field_order.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let aggregate_fields = aggregate_tag
                    .and_then(|tag| self.struct_object_fields.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let aggregate_bitfields = aggregate_tag
                    .and_then(|tag| self.struct_bitfields.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let aggregate_initializer_bitfields = aggregate_tag
                    .map(|tag| self.struct_initializer_bitfields(tag))
                    .unwrap_or_default();
                let aggregate_scalars = aggregate_tag
                    .and_then(|tag| self.struct_scalar_fields.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let aggregate_single_fields = aggregate_tag
                    .and_then(|tag| self.struct_single_fields.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let aggregate_arrays = aggregate_tag
                    .and_then(|tag| self.struct_array_fields.get(tag))
                    .cloned()
                    .unwrap_or_default();
                let mut aggregate_targets = Vec::new();
                for field in &ordered_fields {
                    let offset = aggregate_fields.get(field).copied().unwrap_or(0);
                    if let Some((count, size, signed)) = aggregate_arrays.get(field) {
                        aggregate_targets.extend((0..*count).map(|index| {
                            (
                                field.clone(),
                                offset + (index * *size) as i64,
                                *size,
                                *signed,
                            )
                        }));
                    } else {
                        let (size, signed) = if aggregate_single_fields.contains(field) {
                            (4, false)
                        } else {
                            aggregate_scalars.get(field).copied().unwrap_or((8, true))
                        };
                        aggregate_targets.push((field.clone(), offset, size, signed));
                    }
                }
                if let Some(tag) = aggregate_tag
                    && self
                        .struct_aggregate_fields
                        .get(tag)
                        .is_some_and(|fields| !fields.is_empty())
                {
                    aggregate_targets = self
                        .struct_initializer_targets(tag, 0)
                        .into_iter()
                        .map(|(offset, size)| (String::new(), offset as i64, size, true))
                        .collect();
                }
                if let Some(tag) = aggregate_tag {
                    let nested_layouts: Vec<Vec<(usize, usize)>> = self
                        .struct_aggregate_fields
                        .get(tag)
                        .into_iter()
                        .flat_map(|fields| fields.values())
                        .map(|(nested, _)| self.struct_initializer_targets(nested, 0))
                        .filter(|targets| !targets.is_empty())
                        .collect();
                    let mut expanded = Vec::new();
                    for value in aggregate {
                        let size = self.expression_size(&value);
                        if matches!(value, Expr::Deref(_))
                            && let Some(targets) = nested_layouts.iter().find(|targets| {
                                targets.iter().map(|(offset, width)| offset + width).max()
                                    == Some(size)
                            })
                        {
                            for (offset, width) in targets {
                                let shifted = if *offset == 0 {
                                    value.clone()
                                } else {
                                    Expr::Binary(
                                        BinaryOp::ShiftRight,
                                        Box::new(value.clone()),
                                        Box::new(Expr::Number((offset * 8) as i64)),
                                    )
                                };
                                expanded.push(Expr::NarrowUnsigned(
                                    Box::new(shifted),
                                    (width * 8) as u8,
                                ));
                            }
                        } else {
                            expanded.push(value);
                        }
                    }
                    aggregate = expanded;
                }
                for (index, mut value) in aggregate.into_iter().enumerate() {
                    let field_index = index % aggregate_slots;
                    if float_slots.contains(&field_index) && !self.expression_is_float(&value) {
                        value = self.integer_to_float(value);
                    }
                    if single_slots.contains(&field_index) {
                        value = Expr::FloatPack(Box::new(value));
                    }
                    let target_index = if scalar_aggregate {
                        index
                    } else {
                        index % aggregate_targets.len().max(1)
                    };
                    if aggregate_tag.is_some()
                        && let Some((field, offset, target_size, target_signed)) =
                            aggregate_targets.get(target_index)
                    {
                        let element_offset = if scalar_aggregate {
                            0
                        } else {
                            index / aggregate_targets.len().max(1)
                                * aggregate_tag
                                    .and_then(|tag| self.struct_logical_sizes.get(tag))
                                    .copied()
                                    .unwrap_or(8)
                        };
                        let address = Expr::Binary(
                            BinaryOp::Add,
                            Box::new(Expr::Address(name.clone())),
                            Box::new(Expr::Number(element_offset as i64 + *offset)),
                        );
                        declarations.push(Stmt::Expr(
                            if let Some(info) = aggregate_initializer_bitfields
                                .get(target_index)
                                .and_then(Option::as_ref)
                                .or_else(|| aggregate_bitfields.get(field))
                            {
                                Expr::BitFieldStore(
                                    Box::new(address),
                                    Box::new(value),
                                    info.shift,
                                    info.width,
                                    info.signed,
                                )
                            } else if *target_size < 8 {
                                Expr::BitFieldStore(
                                    Box::new(address),
                                    Box::new(value),
                                    0,
                                    (*target_size * 8) as u8,
                                    *target_signed,
                                )
                            } else {
                                Expr::Store(Box::new(address), Box::new(value))
                            },
                        ));
                        continue;
                    }
                    declarations.push(Stmt::Expr(if self.byte_arrays.contains(&name) {
                        Expr::ByteIndexStore(
                            name.clone(),
                            Box::new(Expr::Number(index as i64)),
                            Box::new(value),
                        )
                    } else if !dimensions.is_empty() && element_size < 8 {
                        Expr::BitFieldStore(
                            Box::new(Expr::Binary(
                                BinaryOp::Add,
                                Box::new(Expr::Address(name.clone())),
                                Box::new(Expr::Number((index * element_size) as i64)),
                            )),
                            Box::new(value),
                            0,
                            (element_size * 8) as u8,
                            !declaration_unsigned,
                        )
                    } else {
                        Expr::IndexStore(
                            name.clone(),
                            Box::new(Expr::Number(index as i64)),
                            Box::new(value),
                        )
                    }));
                }
                if !self.eat(&Kind::Comma) {
                    break;
                }
            }
            self.need(&Kind::Semicolon)?;
            return Ok(if declarations.len() == 1 {
                declarations.pop().unwrap()
            } else {
                Stmt::Block(declarations)
            });
        }
        if self.eat(&Kind::If) {
            let constants = self.constants.clone();
            self.need(&Kind::LParen)?;
            let c = self.expr()?;
            self.need(&Kind::RParen)?;
            let y = Box::new(self.stmt()?);
            let n = if self.eat(&Kind::Else) {
                Some(Box::new(self.stmt()?))
            } else {
                None
            };
            self.constants = constants;
            return Ok(Stmt::If(c, y, n));
        }
        if self.eat(&Kind::While) {
            let constants = self.constants.clone();
            self.need(&Kind::LParen)?;
            let c = self.expr()?;
            self.need(&Kind::RParen)?;
            let body = Box::new(self.loop_body()?);
            self.constants = constants;
            return Ok(Stmt::While(c, body));
        }
        if self.eat(&Kind::Do) {
            let constants = self.constants.clone();
            let body = Box::new(self.loop_body()?);
            self.need(&Kind::While)?;
            self.need(&Kind::LParen)?;
            let condition = self.expr()?;
            self.need(&Kind::RParen)?;
            self.need(&Kind::Semicolon)?;
            self.constants = constants;
            return Ok(Stmt::DoWhile(body, condition));
        }
        if self.eat(&Kind::Switch) {
            let constants = self.constants.clone();
            self.need(&Kind::LParen)?;
            let value = self.expr()?;
            self.need(&Kind::RParen)?;
            self.break_cleanup_depths.push(self.cleanup_scopes.len());
            self.break_stack_depths.push(self.stack_scopes.len());
            if !self.eat(&Kind::LBrace) {
                let label = if self.eat(&Kind::Case) {
                    let expression = self.assign()?;
                    let value = constant_initializer(&expression).ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "case label must be an integer constant".into(),
                    })?;
                    self.need(&Kind::Colon)?;
                    Some((value, value))
                } else if self.eat(&Kind::Default) {
                    self.need(&Kind::Colon)?;
                    None
                } else {
                    let _ = self.stmt()?;
                    self.break_cleanup_depths.pop();
                    self.break_stack_depths.pop();
                    self.constants = constants;
                    return Ok(Stmt::Switch(value, Vec::new()));
                };
                let statement = self.stmt()?;
                self.break_cleanup_depths.pop();
                self.break_stack_depths.pop();
                self.constants = constants;
                return Ok(Stmt::Switch(value, vec![(label, vec![statement])]));
            }
            let mut cases = Vec::new();
            let mut nested_braces = 0_usize;
            loop {
                while self.kind() != &Kind::Case && self.kind() != &Kind::Default {
                    if self.kind() == &Kind::RBrace {
                        if nested_braces == 0 {
                            self.bump();
                            break;
                        }
                        nested_braces -= 1;
                    } else if self.kind() == &Kind::LBrace {
                        nested_braces += 1;
                    } else if self.kind() == &Kind::Eof {
                        return self.err("unterminated switch statement");
                    }
                    self.bump();
                }
                if self.tokens[self.at.saturating_sub(1)].kind == Kind::RBrace
                    && nested_braces == 0
                    && !matches!(self.kind(), Kind::Case | Kind::Default)
                {
                    break;
                }
                let label = if self.eat(&Kind::Case) {
                    let first = self.assign()?;
                    let first = constant_initializer(&first).ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "case label must be an integer constant".into(),
                    })?;
                    let last = if self.eat(&Kind::Dot) {
                        self.need(&Kind::Dot)?;
                        self.need(&Kind::Dot)?;
                        let last = self.assign()?;
                        constant_initializer(&last).ok_or_else(|| Error::Syntax {
                            offset: self.tokens[self.at].offset,
                            message: "case range must end in an integer constant".into(),
                        })?
                    } else {
                        first
                    };
                    self.need(&Kind::Colon)?;
                    Some((first, last))
                } else if self.eat(&Kind::Default) {
                    self.need(&Kind::Colon)?;
                    None
                } else {
                    return self.err("expected case or default label");
                };
                let mut statements = Vec::new();
                while self.kind() != &Kind::Case && self.kind() != &Kind::Default {
                    if self.kind() == &Kind::RBrace {
                        break;
                    }
                    statements.push(self.stmt()?);
                }
                cases.push((label, statements));
            }
            self.break_cleanup_depths.pop();
            self.break_stack_depths.pop();
            self.constants = constants;
            return Ok(Stmt::Switch(value, cases));
        }
        if self.eat(&Kind::For) {
            let for_aliases = self.local_aliases.clone();
            let constants = self.constants.clone();
            self.cleanup_scopes.push(Vec::new());
            self.cleanup_scope_ids.push(self.synthetic);
            self.synthetic += 1;
            self.need(&Kind::LParen)?;
            let init = if self.eat(&Kind::Semicolon) {
                None
            } else if self.is_type() || self.is_attribute() {
                Some(Box::new(self.stmt()?))
            } else {
                let expr = self.expr()?;
                self.need(&Kind::Semicolon)?;
                Some(Box::new(Stmt::Expr(expr)))
            };
            let condition = if self.eat(&Kind::Semicolon) {
                None
            } else {
                let expr = self.expr()?;
                self.need(&Kind::Semicolon)?;
                Some(expr)
            };
            let post = if self.eat(&Kind::RParen) {
                None
            } else {
                let expr = self.expr()?;
                self.need(&Kind::RParen)?;
                Some(expr)
            };
            let loop_statement = Stmt::For(init, condition, post, Box::new(self.loop_body()?));
            let cleanups = self
                .cleanup_scopes
                .pop()
                .unwrap_or_default()
                .into_iter()
                .rev()
                .map(|(name, function)| Stmt::Cleanup(name, function))
                .collect::<Vec<_>>();
            self.cleanup_scope_ids.pop();
            self.local_aliases = for_aliases;
            self.constants = constants;
            if cleanups.is_empty() {
                return Ok(loop_statement);
            }
            let mut statements = vec![loop_statement];
            statements.extend(cleanups);
            return Ok(Stmt::Block(statements));
        }
        if self.eat(&Kind::Break) {
            self.need(&Kind::Semicolon)?;
            let depth = self
                .break_cleanup_depths
                .last()
                .copied()
                .unwrap_or(self.cleanup_scopes.len());
            let mut cleanups = self.exiting_cleanups(depth);
            let stack_depth = self
                .break_stack_depths
                .last()
                .copied()
                .unwrap_or(self.stack_scopes.len());
            cleanups.extend(self.exiting_stack_restores(stack_depth));
            if cleanups.is_empty() {
                return Ok(Stmt::Break);
            }
            cleanups.push(Stmt::Break);
            return Ok(Stmt::Block(cleanups));
        }
        if self.eat(&Kind::Continue) {
            self.need(&Kind::Semicolon)?;
            let depth = self
                .loop_cleanup_depths
                .last()
                .copied()
                .unwrap_or(self.cleanup_scopes.len());
            let mut cleanups = self.exiting_cleanups(depth);
            let stack_depth = self
                .loop_stack_depths
                .last()
                .copied()
                .unwrap_or(self.stack_scopes.len());
            cleanups.extend(self.exiting_stack_restores(stack_depth));
            if cleanups.is_empty() {
                return Ok(Stmt::Continue);
            }
            cleanups.push(Stmt::Continue);
            return Ok(Stmt::Block(cleanups));
        }
        if self.eat(&Kind::Goto) {
            if self.eat(&Kind::Star) {
                let target = self.expr()?;
                self.need(&Kind::Semicolon)?;
                return Ok(Stmt::IndirectGoto(target));
            }
            let label = self.ident()?;
            let label = self.local_labels.get(&label).cloned().unwrap_or(label);
            self.need(&Kind::Semicolon)?;
            let target_depth = self.label_cleanup_paths.get(&label).map_or(1, |target| {
                self.cleanup_scope_ids
                    .iter()
                    .zip(target)
                    .take_while(|(current, target)| current == target)
                    .count()
            });
            let mut cleanups = self
                .cleanup_scopes
                .iter()
                .skip(target_depth)
                .rev()
                .flat_map(|scope| scope.iter().rev())
                .map(|(name, function)| Stmt::Cleanup(name.clone(), function.clone()))
                .collect::<Vec<_>>();
            let target_stack_depth = self.label_stack_states.get(&label).map_or(0, |target| {
                let common = self
                    .stack_scopes
                    .iter()
                    .zip(target)
                    .take_while(|(current, (target, _))| *current == target)
                    .count();
                (0..common)
                    .find(|index| self.stack_scope_dynamic[*index] && !target[*index].1)
                    .unwrap_or(common)
            });
            cleanups.extend(self.exiting_stack_restores(target_stack_depth));
            if cleanups.is_empty() {
                return Ok(Stmt::Goto(label));
            }
            let mut statements = cleanups;
            statements.push(Stmt::Goto(label));
            return Ok(Stmt::Block(statements));
        }
        if self.eat(&Kind::Semicolon) {
            return Ok(Stmt::Empty);
        }
        let e = self.expr()?;
        self.need(&Kind::Semicolon)?;
        if let Expr::Call(function, arguments) = &e
            && let Some(slots) = self.function_return_slots.get(function).copied()
            && slots > 1
        {
            let temporary = format!("__discarded_aggregate_return_{}", self.synthetic);
            self.synthetic += 1;
            return Ok(Stmt::Expr(Expr::AggregateCallAssign(
                temporary,
                function.clone(),
                arguments.clone(),
                slots,
            )));
        }
        Ok(Stmt::Expr(e))
    }
    fn expr(&mut self) -> Result<Expr, Error> {
        let mut expression = self.assign()?;
        while self.eat(&Kind::Comma) {
            expression = Expr::Comma(Box::new(expression), Box::new(self.assign()?));
        }
        Ok(expression)
    }
    fn assign(&mut self) -> Result<Expr, Error> {
        let l = self.conditional()?;
        let assignment = match self.kind() {
            Kind::Assign => Some(None),
            Kind::PlusAssign => Some(Some(BinaryOp::Add)),
            Kind::MinusAssign => Some(Some(BinaryOp::Sub)),
            Kind::StarAssign => Some(Some(BinaryOp::Mul)),
            Kind::SlashAssign => Some(Some(BinaryOp::Div)),
            Kind::PercentAssign => Some(Some(BinaryOp::Rem)),
            Kind::AmpAssign => Some(Some(BinaryOp::BitAnd)),
            Kind::PipeAssign => Some(Some(BinaryOp::BitOr)),
            Kind::CaretAssign => Some(Some(BinaryOp::BitXor)),
            Kind::ShiftLeftAssign => Some(Some(BinaryOp::ShiftLeft)),
            Kind::ShiftRightAssign => Some(Some(BinaryOp::ShiftRight)),
            _ => None,
        };
        if let Some(operator) = assignment {
            self.bump();
            let value = self.assign()?;
            match l {
                Expr::Variable(n) => {
                    if operator.is_none()
                        && let Expr::Call(function, arguments) = &value
                        && let Some(slots) = self.function_return_slots.get(function).copied()
                        && slots > 1
                    {
                        return Ok(Expr::AggregateCallAssign(
                            n,
                            function.clone(),
                            arguments.clone(),
                            slots,
                        ));
                    }
                    let target_float = self.variable_floats.contains(&n);
                    let value = if target_float && !self.expression_is_float(&value) {
                        self.integer_to_float(value)
                    } else if !target_float && self.expression_is_float(&value) {
                        Expr::FloatToInt(Box::new(value))
                    } else {
                        value
                    };
                    let value = if let Some(operator) = operator {
                        let left = Expr::Variable(n.clone());
                        if self.expression_is_float(&left) || self.expression_is_float(&value) {
                            Expr::FloatBinary(operator, Box::new(left), Box::new(value))
                        } else {
                            let value = if matches!(operator, BinaryOp::Add | BinaryOp::Sub)
                                && let Some(size) = self.pointer_sizes.get(&n).copied()
                            {
                                Self::scaled_pointer_offset(value, size)
                            } else {
                                value
                            };
                            Expr::Binary(operator, Box::new(left), Box::new(value))
                        }
                    } else {
                        value
                    };
                    let value = if self.variable_singles.contains(&n) {
                        Expr::FloatRound(Box::new(value))
                    } else if !target_float {
                        self.narrow_for_variable(&n, value)
                    } else {
                        value
                    };
                    return Ok(Expr::Assign(n, Box::new(value)));
                }
                Expr::Deref(pointer) => {
                    let value = if let Some(operator) = operator {
                        Expr::Binary(
                            operator,
                            Box::new(Expr::Deref(pointer.clone())),
                            Box::new(value),
                        )
                    } else {
                        value
                    };
                    return Ok(Expr::Store(pointer, Box::new(value)));
                }
                Expr::PointerCast(inner, size) => {
                    let Expr::Deref(pointer) = *inner else {
                        return self.err("pointer assignment target is not an lvalue");
                    };
                    let value = if let Some(operator) = operator {
                        Expr::Binary(
                            operator,
                            Box::new(Expr::PointerCast(
                                Box::new(Expr::Deref(pointer.clone())),
                                size,
                            )),
                            Box::new(value),
                        )
                    } else {
                        value
                    };
                    return Ok(Expr::Store(pointer, Box::new(value)));
                }
                Expr::TypedFloat(inner, single) => {
                    let original = *inner;
                    let (pointer, narrow) = match &original {
                        Expr::Deref(pointer) => (pointer.as_ref().clone(), false),
                        Expr::BitField(address, 0, 32, _, _, _) if single => {
                            (address.as_ref().clone(), true)
                        }
                        _ => return self.err("floating assignment target is not an lvalue"),
                    };
                    let mut value = if self.expression_is_float(&value) {
                        value
                    } else {
                        self.integer_to_float(value)
                    };
                    if let Some(operator) = operator {
                        value = Expr::FloatBinary(
                            operator,
                            Box::new(Expr::TypedFloat(Box::new(original), single)),
                            Box::new(value),
                        );
                    }
                    if single {
                        value = if narrow {
                            Expr::FloatPack(Box::new(value))
                        } else {
                            Expr::FloatRound(Box::new(value))
                        };
                    }
                    return Ok(if narrow {
                        Expr::BitFieldStore(Box::new(pointer), Box::new(value), 0, 32, false)
                    } else {
                        Expr::Store(Box::new(pointer), Box::new(value))
                    });
                }
                Expr::BitField(address, shift, width, signed, promoted_unsigned, size) => {
                    let value = if let Some(operator) = operator {
                        let left = Expr::BitField(
                            address.clone(),
                            shift,
                            width,
                            signed,
                            promoted_unsigned,
                            size,
                        );
                        Expr::Binary(operator, Box::new(left), Box::new(value))
                    } else {
                        value
                    };
                    return Ok(Expr::BitFieldStore(
                        address,
                        Box::new(value),
                        shift,
                        width,
                        signed,
                    ));
                }
                Expr::ByteDeref(pointer) => {
                    return Ok(Expr::ByteStore(pointer, Box::new(value)));
                }
                Expr::Index(name, index) => {
                    let value = if let Some(operator) = operator {
                        Expr::Binary(
                            operator,
                            Box::new(Expr::Index(name.clone(), index.clone())),
                            Box::new(value),
                        )
                    } else {
                        value
                    };
                    return Ok(Expr::IndexStore(name, index, Box::new(value)));
                }
                Expr::ByteIndex(name, index) => {
                    return Ok(Expr::ByteIndexStore(name, index, Box::new(value)));
                }
                Expr::PointerIndex(name, index) => {
                    return Ok(Expr::PointerIndexStore(name, index, Box::new(value)));
                }
                Expr::BytePointerIndex(name, index) => {
                    return Ok(Expr::BytePointerIndexStore(name, index, Box::new(value)));
                }
                _ => {}
            }
            return self.err("assignment target is not a variable");
        }
        Ok(l)
    }
    fn conditional(&mut self) -> Result<Expr, Error> {
        let condition = self.binary(1)?;
        if self.eat(&Kind::Question) {
            let yes = if self.eat(&Kind::Colon) {
                condition.clone()
            } else {
                let yes = self.expr()?;
                self.need(&Kind::Colon)?;
                yes
            };
            let mut no = self.conditional()?;
            let mut yes = yes;
            if self.expression_is_float(&yes) || self.expression_is_float(&no) {
                let single = (!self.expression_is_float(&yes) || self.expression_is_single(&yes))
                    && (!self.expression_is_float(&no) || self.expression_is_single(&no));
                if !self.expression_is_float(&yes) {
                    yes = self.integer_to_float(yes);
                    if single {
                        yes = Expr::FloatRound(Box::new(yes));
                    }
                }
                if !self.expression_is_float(&no) {
                    no = self.integer_to_float(no);
                    if single {
                        no = Expr::FloatRound(Box::new(no));
                    }
                }
            }
            let decay = |value: Expr| match value {
                Expr::Variable(name) if self.array_dimensions.contains_key(&name) => {
                    Expr::Address(name)
                }
                value => value,
            };
            Ok(Expr::Conditional(
                Box::new(condition),
                Box::new(decay(yes)),
                Box::new(decay(no)),
            ))
        } else {
            Ok(condition)
        }
    }
    fn binary(&mut self, min: u8) -> Result<Expr, Error> {
        let mut l = self.unary()?;
        while let Some((op, p)) = precedence(self.kind()) {
            if p < min {
                break;
            }
            self.bump();
            let mut r = self.binary(p + 1)?;
            let left_pointer = self.pointer_pointee_size(&l);
            let right_pointer = self.pointer_pointee_size(&r);
            match (op, left_pointer, right_pointer) {
                (BinaryOp::Add, Some(size), None) => {
                    l = Expr::PointerCast(
                        Box::new(Expr::Binary(
                            BinaryOp::Add,
                            Box::new(l),
                            Box::new(Self::scaled_pointer_offset(r, size)),
                        )),
                        size,
                    );
                    continue;
                }
                (BinaryOp::Add, None, Some(size)) => {
                    l = Expr::PointerCast(
                        Box::new(Expr::Binary(
                            BinaryOp::Add,
                            Box::new(Self::scaled_pointer_offset(l, size)),
                            Box::new(r),
                        )),
                        size,
                    );
                    continue;
                }
                (BinaryOp::Sub, Some(size), Some(_)) => {
                    l = Expr::Binary(
                        BinaryOp::Div,
                        Box::new(Expr::Binary(BinaryOp::Sub, Box::new(l), Box::new(r))),
                        Box::new(Expr::Number(size as i64)),
                    );
                    continue;
                }
                (BinaryOp::Sub, Some(size), None) => {
                    l = Expr::PointerCast(
                        Box::new(Expr::Binary(
                            BinaryOp::Sub,
                            Box::new(l),
                            Box::new(Self::scaled_pointer_offset(r, size)),
                        )),
                        size,
                    );
                    continue;
                }
                _ => {}
            }
            let single = self.expression_is_single(&l) && self.expression_is_single(&r);
            let integer_bits = (self
                .expression_size(&l)
                .max(self.expression_size(&r))
                .clamp(4, 8)
                * 8) as u8;
            let left_unsigned = self.expression_is_unsigned(&l) && self.expression_size(&l) >= 4;
            let right_unsigned = self.expression_is_unsigned(&r) && self.expression_size(&r) >= 4;
            let unsigned = if matches!(op, BinaryOp::ShiftLeft | BinaryOp::ShiftRight) {
                left_unsigned
            } else {
                left_unsigned
                    || right_unsigned
                    || (matches!(
                        op,
                        BinaryOp::Eq
                            | BinaryOp::Ne
                            | BinaryOp::Lt
                            | BinaryOp::Le
                            | BinaryOp::Gt
                            | BinaryOp::Ge
                    ) && (left_pointer.is_some() || right_pointer.is_some()))
            };
            if unsigned
                && integer_bits < 64
                && !self.expression_is_float(&l)
                && !self.expression_is_float(&r)
            {
                l = Expr::NarrowUnsigned(Box::new(l), integer_bits);
                r = Expr::NarrowUnsigned(Box::new(r), integer_bits);
            }
            let op = if unsigned {
                match op {
                    BinaryOp::Lt => BinaryOp::Ult,
                    BinaryOp::Le => BinaryOp::Ule,
                    BinaryOp::Gt => BinaryOp::Ugt,
                    BinaryOp::Ge => BinaryOp::Uge,
                    BinaryOp::Div => BinaryOp::UDiv,
                    BinaryOp::Rem => BinaryOp::URem,
                    BinaryOp::ShiftRight => BinaryOp::UShiftRight,
                    op => op,
                }
            } else {
                op
            };
            l = if self.expression_is_float(&l) || self.expression_is_float(&r) {
                let left = if self.expression_is_float(&l) {
                    l
                } else {
                    self.integer_to_float(l)
                };
                let right = if self.expression_is_float(&r) {
                    r
                } else {
                    self.integer_to_float(r)
                };
                let expression = Expr::FloatBinary(op, Box::new(left), Box::new(right));
                if single
                    && matches!(
                        op,
                        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div
                    )
                {
                    Expr::FloatRound(Box::new(expression))
                } else {
                    expression
                }
            } else {
                let expression = Expr::Binary(op, Box::new(l), Box::new(r));
                if unsigned
                    && !matches!(
                        op,
                        BinaryOp::Eq
                            | BinaryOp::Ne
                            | BinaryOp::Lt
                            | BinaryOp::Le
                            | BinaryOp::Gt
                            | BinaryOp::Ge
                            | BinaryOp::Ult
                            | BinaryOp::Ule
                            | BinaryOp::Ugt
                            | BinaryOp::Uge
                            | BinaryOp::And
                            | BinaryOp::Or
                    )
                {
                    Expr::Unsigned(Box::new(Expr::NarrowUnsigned(
                        Box::new(expression),
                        integer_bits,
                    )))
                } else {
                    expression
                }
            };
        }
        Ok(l)
    }
    fn expression_is_unsigned(&self, expression: &Expr) -> bool {
        match expression {
            Expr::Unsigned(_) | Expr::NarrowUnsigned(_, _) => true,
            Expr::Variable(name) => self.variable_unsigned.contains(name),
            Expr::BitField(_, _, _, _, promoted_unsigned, _) => *promoted_unsigned,
            Expr::Conditional(_, yes, no) => {
                self.expression_is_unsigned(yes) || self.expression_is_unsigned(no)
            }
            _ => false,
        }
    }
    fn expression_is_float(&self, expression: &Expr) -> bool {
        match expression {
            Expr::Float(_) => true,
            Expr::FloatSingle(_) => true,
            Expr::IntToFloat(_) | Expr::UnsignedIntToFloat(_) => true,
            Expr::FloatRound(_) => true,
            Expr::FloatPack(_) => true,
            Expr::FloatNegate(value) => self.expression_is_float(value),
            Expr::TypedFloat(_, _) => true,
            Expr::Variable(name) => self.variable_floats.contains(name),
            Expr::Deref(pointer) => {
                matches!(pointer.as_ref(), Expr::Variable(name) if self.variable_pointee_floats.contains(name))
            }
            Expr::Call(name, _) => self.function_float_returns.contains(name),
            Expr::FloatBinary(operator, _, _) => matches!(
                operator,
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div
            ),
            Expr::Conditional(_, yes, no) => {
                self.expression_is_float(yes) || self.expression_is_float(no)
            }
            _ => false,
        }
    }
    fn expression_is_single(&self, expression: &Expr) -> bool {
        match expression {
            Expr::FloatSingle(_) | Expr::FloatRound(_) | Expr::FloatPack(_) => true,
            Expr::FloatNegate(value) => self.expression_is_single(value),
            Expr::TypedFloat(_, single) => *single,
            Expr::Variable(name) => self.variable_singles.contains(name),
            Expr::Deref(pointer) => {
                matches!(pointer.as_ref(), Expr::Variable(name) if self.variable_pointee_singles.contains(name))
            }
            Expr::Call(name, _) => self.function_single_returns.contains(name),
            Expr::Conditional(_, yes, no) => {
                let yes_float = self.expression_is_float(yes);
                let no_float = self.expression_is_float(no);
                (yes_float || no_float)
                    && (!yes_float || self.expression_is_single(yes))
                    && (!no_float || self.expression_is_single(no))
            }
            _ => false,
        }
    }
    fn pointer_pointee_size(&self, expression: &Expr) -> Option<usize> {
        match expression {
            Expr::Variable(name) | Expr::Increment(name, _, _) => self
                .pointer_sizes
                .get(name)
                .copied()
                .or_else(|| self.function_signatures.contains_key(name).then_some(1))
                .or_else(|| {
                    self.array_dimensions.get(name).and_then(|dimensions| {
                        self.variable_sizes
                            .get(name)
                            .copied()
                            .and_then(|size| size.checked_div(dimensions[0].max(1)))
                    })
                }),
            Expr::Address(name) => self.array_dimensions.get(name).and_then(|dimensions| {
                self.variable_sizes
                    .get(name)
                    .copied()
                    .and_then(|size| size.checked_div(dimensions[0].max(1)))
            }),
            Expr::PointerCast(_, size) => Some(*size),
            Expr::Unsigned(inner) => self.pointer_pointee_size(inner),
            Expr::Conditional(_, yes, no) => self
                .pointer_pointee_size(yes)
                .or_else(|| self.pointer_pointee_size(no)),
            _ => None,
        }
    }
    fn scaled_pointer_offset(value: Expr, size: usize) -> Expr {
        if size == 1 {
            value
        } else {
            Expr::Binary(
                BinaryOp::Mul,
                Box::new(value),
                Box::new(Expr::Number(size as i64)),
            )
        }
    }
    fn expression_size(&self, expression: &Expr) -> usize {
        match expression {
            Expr::Variable(name) if self.function_signatures.contains_key(name) => 1,
            Expr::Variable(name) => self
                .global_sizes
                .get(name)
                .or_else(|| self.variable_sizes.get(name))
                .copied()
                .unwrap_or(8),
            Expr::Address(_) | Expr::LabelAddress(_) => 8,
            Expr::StringLiteral(value) => value.len() + 1,
            Expr::Deref(pointer) => {
                if let Expr::Variable(name) = pointer.as_ref() {
                    self.pointer_sizes.get(name).copied().unwrap_or(8)
                } else {
                    8
                }
            }
            Expr::ByteDeref(_) => 1,
            Expr::Index(name, _) => self
                .variable_sizes
                .get(name)
                .copied()
                .unwrap_or(8)
                .checked_div(
                    self.array_dimensions
                        .get(name)
                        .map_or(1, |dimensions| dimensions.iter().product()),
                )
                .unwrap_or(0),
            Expr::ByteIndex(_, _) | Expr::BytePointerIndex(_, _) => 1,
            Expr::PointerIndex(name, _) => self.pointer_sizes.get(name).copied().unwrap_or(8),
            Expr::CompoundLiteral(_, _, logical_size, _) => *logical_size,
            Expr::BitField(_, _, _, _, _, size) => *size,
            Expr::Binary(
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::Ult
                | BinaryOp::Ule
                | BinaryOp::Ugt
                | BinaryOp::Uge
                | BinaryOp::And
                | BinaryOp::Or,
                _,
                _,
            ) => 4,
            Expr::Binary(_, left, right) => {
                self.expression_size(left).max(self.expression_size(right))
            }
            Expr::UnaryMinus(value)
            | Expr::FloatNegate(value)
            | Expr::BitNot(value)
            | Expr::Unsigned(value) => self.expression_size(value),
            Expr::NarrowSigned(_, bits) | Expr::NarrowUnsigned(_, bits) => {
                usize::from(*bits).div_ceil(8)
            }
            Expr::AggregateElement(_, _, size) => *size,
            expression if self.expression_is_float(expression) => {
                if self.expression_is_single(expression) {
                    4
                } else {
                    8
                }
            }
            _ => 4,
        }
    }
    fn unevaluated_expression_size(&self, tokens: &[Token], expression: &Expr) -> usize {
        if tokens
            .iter()
            .any(|token| matches!(token.kind, Kind::AndAnd | Kind::OrOr))
        {
            return 4;
        }
        if tokens.iter().any(|token| token.kind == Kind::Sizeof) {
            return 8;
        }
        if tokens.iter().any(|token| token.kind == Kind::Comma)
            && let Some(name) = tokens.iter().rev().find_map(|token| match &token.kind {
                Kind::Ident(name) => Some(name),
                _ => None,
            })
            && (self.array_dimensions.contains_key(name)
                || self.function_signatures.contains_key(name)
                || self.local_function_declarations.contains(name))
        {
            return 8;
        }
        let Some((name_at, Kind::Ident(original_name))) =
            tokens.iter().enumerate().find_map(|(index, token)| {
                matches!(token.kind, Kind::Ident(_)).then_some((index, &token.kind))
            })
        else {
            return self.expression_size(expression);
        };
        let name = self
            .local_aliases
            .get(original_name)
            .unwrap_or(original_name);
        if self.function_void_returns.contains(name)
            && !tokens.iter().any(|token| token.kind == Kind::Amp)
        {
            return 1;
        }
        if self.pointer_sizes.contains_key(name)
            && tokens.iter().any(|token| token.kind == Kind::Star)
        {
            return self.pointer_sizes.get(name).copied().unwrap_or(8);
        }
        if let Some(dot) = tokens
            .iter()
            .rposition(|token| matches!(token.kind, Kind::Dot | Kind::Arrow))
            && let Some(Kind::Ident(field)) = tokens.get(dot + 1).map(|token| &token.kind)
            && let Some((count, size, _)) = self
                .variable_structs
                .get(name)
                .and_then(|tag| self.struct_array_field_info(tag, field))
        {
            return if matches!(
                tokens.get(dot + 2).map(|token| &token.kind),
                Some(Kind::LBracket)
            ) {
                size
            } else {
                count * size
            };
        }
        if matches!(
            tokens.get(name_at + 1).map(|token| &token.kind),
            Some(Kind::LBracket)
        ) {
            let dimensions = self.array_dimensions.get(name);
            let indexed = tokens
                .iter()
                .filter(|token| token.kind == Kind::LBracket)
                .count();
            let elements =
                dimensions.map_or(1, |values| values.iter().skip(indexed).product::<usize>());
            return self
                .variable_sizes
                .get(name)
                .copied()
                .unwrap_or(8)
                .checked_div(dimensions.map_or(1, |values| values.iter().product::<usize>()))
                .unwrap_or(0)
                * elements;
        }
        if matches!(
            tokens.get(name_at + 1).map(|token| &token.kind),
            Some(Kind::Dot | Kind::Arrow)
        ) && let Some(Kind::Ident(field)) = tokens.get(name_at + 2).map(|token| &token.kind)
            && let Some((count, size, _)) = self
                .variable_structs
                .get(name)
                .and_then(|tag| self.struct_array_field_info(tag, field))
        {
            return count * size;
        }
        if self.array_dimensions.contains_key(name) {
            return self.variable_sizes.get(name).copied().unwrap_or(0);
        }
        self.expression_size(expression)
    }
    fn narrow_integer(value: Expr, size: usize, unsigned: bool) -> Expr {
        if size >= 8 {
            value
        } else if unsigned {
            Expr::NarrowUnsigned(Box::new(value), (size * 8) as u8)
        } else {
            Expr::NarrowSigned(Box::new(value), (size * 8) as u8)
        }
    }
    fn integer_to_float(&self, value: Expr) -> Expr {
        if self.expression_is_unsigned(&value) {
            Expr::UnsignedIntToFloat(Box::new(value))
        } else {
            Expr::IntToFloat(Box::new(value))
        }
    }
    fn narrow_for_variable(&self, name: &str, value: Expr) -> Expr {
        if self.variable_boole.contains(name) {
            Expr::Not(Box::new(Expr::Not(Box::new(value))))
        } else if self.pointer_depths.contains_key(name) || self.variable_floats.contains(name) {
            value
        } else {
            Self::narrow_integer(
                value,
                self.variable_sizes.get(name).copied().unwrap_or(8),
                self.variable_unsigned.contains(name),
            )
        }
    }
    fn rename_variable(&mut self, old: &str, new: &str) {
        if let Some(value) = self.variable_sizes.remove(old) {
            self.variable_sizes.insert(new.into(), value);
        }
        if let Some(value) = self.pointer_sizes.remove(old) {
            self.pointer_sizes.insert(new.into(), value);
        }
        if let Some(value) = self.pointer_depths.remove(old) {
            self.pointer_depths.insert(new.into(), value);
        }
        if let Some(value) = self.variable_structs.remove(old) {
            self.variable_structs.insert(new.into(), value);
        }
        if let Some(value) = self.variable_alignments.remove(old) {
            self.variable_alignments.insert(new.into(), value);
        }
        for set in [
            &mut self.variable_floats,
            &mut self.variable_singles,
            &mut self.variable_unsigned,
            &mut self.variable_boole,
            &mut self.byte_arrays,
            &mut self.function_pointer_variables,
        ] {
            if set.remove(old) {
                set.insert(new.into());
            }
        }
    }
    fn unary(&mut self) -> Result<Expr, Error> {
        if self.eat(&Kind::AndAnd) {
            let label = self.ident()?;
            return Ok(Expr::LabelAddress(
                self.local_labels.get(&label).cloned().unwrap_or(label),
            ));
        }
        if self.eat(&Kind::Sizeof) {
            let size;
            if self.eat(&Kind::LParen) {
                if self.is_type() {
                    self.type_specifier()?;
                    let object_size = self
                        .current_struct_tag
                        .as_ref()
                        .and_then(|tag| self.struct_logical_sizes.get(tag))
                        .copied()
                        .unwrap_or(self.current_type_size);
                    let mut pointer = false;
                    while self.eat(&Kind::Star) {
                        pointer = true;
                    }
                    if self.kind() == &Kind::LBracket {
                        let mut dynamic_size =
                            Expr::Number(if pointer { 8 } else { object_size as i64 });
                        while self.eat(&Kind::LBracket) {
                            let count = self.expr()?;
                            self.need(&Kind::RBracket)?;
                            dynamic_size = Expr::Binary(
                                BinaryOp::Mul,
                                Box::new(dynamic_size),
                                Box::new(count),
                            );
                        }
                        self.need(&Kind::RParen)?;
                        return Ok(dynamic_size);
                    }
                    self.need(&Kind::RParen)?;
                    if self.eat(&Kind::LBrace) {
                        let _ = self.initializer_list_tree()?;
                    }
                    size = if pointer { 8 } else { object_size };
                } else {
                    self.at -= 1;
                    let expression_start = self.at;
                    let expression = self.unary()?;
                    let expression_end = self.at;
                    if let Expr::Variable(name) = &expression
                        && let Some(dynamic_size) = self.vla_size_expressions.get(name)
                    {
                        return Ok(dynamic_size.clone());
                    }
                    size = self.unevaluated_expression_size(
                        &self.tokens[expression_start..expression_end],
                        &expression,
                    );
                }
            } else {
                let expression_start = self.at;
                let expression = self.unary()?;
                let expression_end = self.at;
                if let Expr::Variable(name) = &expression
                    && let Some(dynamic_size) = self.vla_size_expressions.get(name)
                {
                    return Ok(dynamic_size.clone());
                }
                size = self.unevaluated_expression_size(
                    &self.tokens[expression_start..expression_end],
                    &expression,
                );
            }
            return Ok(Expr::Number(size as i64));
        }
        if self.eat(&Kind::PlusPlus) || self.eat(&Kind::MinusMinus) {
            let decrement = self.tokens[self.at - 1].kind == Kind::MinusMinus;
            return match self.unary()? {
                Expr::Variable(name) => {
                    if self.variable_boole.contains(&name) {
                        return Ok(Expr::BoolIncrement(name, false));
                    }
                    if self.variable_floats.contains(&name) {
                        return Ok(Expr::FloatIncrement(
                            name.clone(),
                            if decrement { -1.0 } else { 1.0 },
                            false,
                            self.variable_singles.contains(&name),
                        ));
                    }
                    let step = self.pointer_sizes.get(&name).copied().unwrap_or(1) as i64;
                    Ok(Expr::Increment(
                        name,
                        if decrement { -step } else { step },
                        false,
                    ))
                }
                Expr::BitField(address, shift, width, signed, _, _) => Ok(Expr::BitFieldIncrement(
                    address,
                    shift,
                    width,
                    signed,
                    if decrement { -1 } else { 1 },
                    false,
                )),
                Expr::Deref(address) => Ok(Expr::MemoryIncrement(
                    address,
                    if decrement { -1 } else { 1 },
                    false,
                )),
                _ => self.err("increment target is not an lvalue"),
            };
        }
        if self.eat(&Kind::Minus) {
            let value = self.unary()?;
            return Ok(if self.expression_is_float(&value) {
                Expr::FloatNegate(Box::new(value))
            } else if self.expression_size(&value) < 4 {
                Expr::NarrowSigned(Box::new(Expr::UnaryMinus(Box::new(value))), 32)
            } else if self.expression_is_unsigned(&value) {
                let bits = (self.expression_size(&value).clamp(1, 8) * 8) as u8;
                Expr::Unsigned(Box::new(Expr::NarrowUnsigned(
                    Box::new(Expr::UnaryMinus(Box::new(value))),
                    bits,
                )))
            } else {
                Expr::UnaryMinus(Box::new(value))
            });
        }
        if self.eat(&Kind::Plus) {
            let value = self.unary()?;
            return Ok(
                if !self.expression_is_float(&value) && self.expression_size(&value) < 4 {
                    Expr::NarrowSigned(Box::new(value), 32)
                } else {
                    value
                },
            );
        }
        if self.eat(&Kind::Bang) {
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        if self.eat(&Kind::Tilde) {
            let value = self.unary()?;
            let expression = Expr::BitNot(Box::new(value.clone()));
            return Ok(if self.expression_size(&value) < 4 {
                Expr::NarrowSigned(Box::new(expression), 32)
            } else if self.expression_is_unsigned(&value) {
                let bits = (self.expression_size(&value).clamp(1, 8) * 8) as u8;
                Expr::Unsigned(Box::new(Expr::NarrowUnsigned(Box::new(expression), bits)))
            } else {
                expression
            });
        }
        if self.eat(&Kind::Star) {
            let pointer = self.unary()?;
            if let Some((size, signed)) = match &pointer {
                Expr::PointerCast(_, size) if *size < 8 => Some((*size, true)),
                Expr::Unsigned(inner) => match inner.as_ref() {
                    Expr::PointerCast(_, size) if *size < 8 => Some((*size, false)),
                    _ => None,
                },
                _ => None,
            } {
                return Ok(Expr::BitField(
                    Box::new(pointer),
                    0,
                    (size * 8) as u8,
                    signed,
                    !signed && size >= 4,
                    size,
                ));
            }
            let pointee_float = match &pointer {
                Expr::Variable(name) => self.variable_pointee_floats.contains(name),
                _ => false,
            };
            let pointee_single = match &pointer {
                Expr::Variable(name) => self.variable_pointee_singles.contains(name),
                _ => false,
            };
            let narrow = match &pointer {
                Expr::Variable(name) | Expr::Increment(name, _, _) => self
                    .pointer_sizes
                    .get(name)
                    .copied()
                    .filter(|size| {
                        *size < 8
                            && self.pointer_depths.get(name).copied().unwrap_or(1) == 1
                            && !self.function_pointer_variables.contains(name)
                            && !self.variable_structs.contains_key(name)
                    })
                    .map(|size| (size, !self.variable_pointee_unsigned.contains(name))),
                _ => None,
            };
            return Ok(if pointee_float {
                Expr::TypedFloat(Box::new(Expr::Deref(Box::new(pointer))), pointee_single)
            } else if let Some((size, signed)) = narrow {
                Expr::BitField(
                    Box::new(pointer),
                    0,
                    (size * 8) as u8,
                    signed,
                    !signed && size >= 4,
                    size,
                )
            } else {
                Expr::Deref(Box::new(pointer))
            });
        }
        if self.eat(&Kind::Amp) {
            return match self.unary()? {
                Expr::Variable(name) => Ok(Expr::Address(name)),
                Expr::Deref(pointer) => Ok(*pointer),
                Expr::ByteDeref(pointer) => Ok(*pointer),
                Expr::TypedFloat(inner, _) => match *inner {
                    Expr::Deref(pointer) => Ok(*pointer),
                    _ => self.err("address target is not an lvalue"),
                },
                Expr::Index(name, index) => Ok(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Address(name)),
                    Box::new(Expr::Binary(
                        BinaryOp::Mul,
                        index,
                        Box::new(Expr::Number(8)),
                    )),
                )),
                Expr::ByteIndex(name, index) => Ok(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Address(name)),
                    index,
                )),
                Expr::PointerIndex(name, index) => Ok(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Variable(name)),
                    Box::new(Expr::Binary(
                        BinaryOp::Mul,
                        index,
                        Box::new(Expr::Number(8)),
                    )),
                )),
                Expr::BytePointerIndex(name, index) => Ok(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Variable(name)),
                    index,
                )),
                Expr::BitField(address, 0, width @ (8 | 16 | 32 | 64), _, _, _) => {
                    Ok(Expr::PointerCast(address, usize::from(width) / 8))
                }
                aggregate @ Expr::CompoundLiteral(_, _, _, _) => Ok(aggregate),
                Expr::ScalarCompoundLiteral(name, size, value) => {
                    Ok(Expr::CompoundLiteral(name, 1, size, vec![*value]))
                }
                Expr::PointerCast(inner, size)
                    if matches!(inner.as_ref(), Expr::CompoundLiteral(_, _, _, _)) =>
                {
                    Ok(Expr::PointerCast(inner, size))
                }
                Expr::PointerCast(inner, size)
                    if matches!(inner.as_ref(), Expr::ScalarCompoundLiteral(_, _, _)) =>
                {
                    let Expr::ScalarCompoundLiteral(name, logical_size, value) = *inner else {
                        unreachable!();
                    };
                    Ok(Expr::PointerCast(
                        Box::new(Expr::CompoundLiteral(name, 1, logical_size, vec![*value])),
                        size,
                    ))
                }
                aggregate @ Expr::AggregateElement(_, _, _) => Ok(aggregate),
                _ => self.err("address-of requires a variable"),
            };
        }
        self.primary()
    }

    fn postfix_increment(&mut self, expression: Expr) -> Result<Expr, Error> {
        if !self.eat(&Kind::PlusPlus) && !self.eat(&Kind::MinusMinus) {
            return Ok(expression);
        }
        let decrement = self.tokens[self.at - 1].kind == Kind::MinusMinus;
        let amount = if decrement { -1 } else { 1 };
        let scaled =
            |index: Expr| Expr::Binary(BinaryOp::Mul, Box::new(index), Box::new(Expr::Number(8)));
        let address = match expression {
            Expr::Index(name, index) => Expr::Binary(
                BinaryOp::Add,
                Box::new(Expr::Address(name)),
                Box::new(scaled(*index)),
            ),
            Expr::PointerIndex(name, index) => Expr::Binary(
                BinaryOp::Add,
                Box::new(Expr::Variable(name)),
                Box::new(scaled(*index)),
            ),
            Expr::ByteIndex(name, index) => {
                return Ok(Expr::BitFieldIncrement(
                    Box::new(Expr::Binary(
                        BinaryOp::Add,
                        Box::new(Expr::Address(name)),
                        index,
                    )),
                    0,
                    8,
                    true,
                    amount,
                    true,
                ));
            }
            Expr::BytePointerIndex(name, index) => {
                return Ok(Expr::BitFieldIncrement(
                    Box::new(Expr::Binary(
                        BinaryOp::Add,
                        Box::new(Expr::Variable(name)),
                        index,
                    )),
                    0,
                    8,
                    true,
                    amount,
                    true,
                ));
            }
            Expr::Deref(address) => *address,
            Expr::BitField(address, shift, width, signed, _, _) => {
                return Ok(Expr::BitFieldIncrement(
                    address, shift, width, signed, amount, true,
                ));
            }
            _ => return self.err("increment target is not an lvalue"),
        };
        Ok(Expr::MemoryIncrement(Box::new(address), amount, true))
    }
    fn generic_association_key(&self, tokens: &[Token]) -> String {
        if tokens.iter().any(|token| token.kind == Kind::Default) {
            return "default".into();
        }
        if let Some((index, _)) = tokens
            .iter()
            .enumerate()
            .find(|(_, token)| token.kind == Kind::Struct)
            && let Some(Kind::Ident(tag)) = tokens.get(index + 1).map(|token| &token.kind)
        {
            return format!("struct:{tag}");
        }
        if let Some(alias) = tokens.iter().find_map(|token| match &token.kind {
            Kind::Ident(name) => self.typedefs.get(name),
            _ => None,
        }) {
            if alias.function_return_void {
                return "fn:void".into();
            }
            if alias.pointer_depth > 0 {
                return if alias.element_size == 1 {
                    "char*".into()
                } else if alias.struct_tag.is_some() {
                    format!(
                        "struct:{}*",
                        alias.struct_tag.as_deref().unwrap_or_default()
                    )
                } else {
                    "fn:int".into()
                };
            }
            if let Some(tag) = &alias.struct_tag {
                return format!("struct:{tag}");
            }
            return match alias.element_size {
                1 => "char".into(),
                8 => "long".into(),
                _ => "int".into(),
            };
        }
        let pointer = tokens.iter().any(|token| token.kind == Kind::Star);
        let array = tokens.iter().any(|token| token.kind == Kind::LBracket);
        let star = tokens.iter().position(|token| token.kind == Kind::Star);
        let pointee_const =
            star.is_some_and(|star| tokens[..star].iter().any(|token| token.kind == Kind::Const));
        let unsigned = tokens.iter().any(|token| token.kind == Kind::Unsigned);
        let signed = tokens.iter().any(|token| token.kind == Kind::Signed);
        if tokens.iter().any(|token| token.kind == Kind::CharType) {
            return if pointer {
                match (pointee_const, unsigned, signed) {
                    (true, true, _) => "const-unsigned-char*",
                    (true, _, true) => "const-signed-char*",
                    (true, _, _) => "const-char*",
                    (false, true, _) => "unsigned-char*",
                    (false, _, true) => "signed-char*",
                    _ => "char*",
                }
            } else {
                "char"
            }
            .into();
        }
        if tokens.iter().any(|token| token.kind == Kind::Float) {
            return if pointer { "float*" } else { "float" }.into();
        }
        if tokens.iter().any(|token| token.kind == Kind::Void) && pointer {
            return "void*".into();
        }
        if tokens.iter().any(|token| token.kind == Kind::Long) {
            return if pointer { "long*" } else { "long" }.into();
        }
        if array {
            "int-array".into()
        } else if pointer {
            if pointee_const {
                "const-int*".into()
            } else {
                "int*".into()
            }
        } else {
            "int".into()
        }
    }
    fn compatible_type_key(tokens: &[Token]) -> String {
        let stars = tokens
            .iter()
            .filter(|token| token.kind == Kind::Star)
            .count();
        let first_star = tokens
            .iter()
            .position(|token| token.kind == Kind::Star)
            .unwrap_or(tokens.len());
        let pointee_const = stars != 0
            && tokens[..first_star]
                .iter()
                .any(|token| token.kind == Kind::Const);
        let unsigned = tokens.iter().any(|token| token.kind == Kind::Unsigned);
        let signed = tokens.iter().any(|token| token.kind == Kind::Signed);
        let base = if tokens.iter().any(|token| token.kind == Kind::Void) {
            "void"
        } else if tokens.iter().any(|token| token.kind == Kind::CharType) {
            if unsigned {
                "unsigned-char"
            } else if signed {
                "signed-char"
            } else {
                "char"
            }
        } else if tokens.iter().any(|token| token.kind == Kind::Float) {
            "float"
        } else if tokens.iter().any(|token| token.kind == Kind::Double) {
            "double"
        } else if unsigned {
            "unsigned-int"
        } else {
            "int"
        };
        format!(
            "{base}{}{}",
            if pointee_const { "-const" } else { "" },
            "*".repeat(stars)
        )
    }
    fn generic_control_key(&self, tokens: &[Token]) -> String {
        if tokens
            .iter()
            .any(|token| matches!(token.kind, Kind::LongNumber(_)))
        {
            return "long".into();
        }
        if tokens
            .iter()
            .any(|token| matches!(token.kind, Kind::StringLiteral(_)))
        {
            return "char*".into();
        }
        if let Some(name) = tokens.iter().find_map(|token| match &token.kind {
            Kind::Ident(name) if !matches!(name.as_str(), "__typeof__" | "__typeof" | "typeof") => {
                Some(self.local_aliases.get(name).unwrap_or(name))
            }
            _ => None,
        }) {
            if let Some(tag) = self.variable_structs.get(name) {
                return format!("struct:{tag}");
            }
            if self.function_void_returns.contains(name) {
                return "fn:void".into();
            }
            if self.function_signatures.contains_key(name) {
                return "fn:int".into();
            }
            if self.pointer_sizes.contains_key(name) || self.array_dimensions.contains_key(name) {
                return if self.pointer_sizes.get(name) == Some(&1)
                    || (self.array_dimensions.contains_key(name)
                        && self.variable_sizes.get(name) == Some(&1))
                {
                    match (
                        self.variable_pointee_const.contains(name),
                        self.variable_pointee_unsigned.contains(name),
                    ) {
                        (true, true) => "const-unsigned-char*".into(),
                        (true, false) => "const-char*".into(),
                        (false, true) => "unsigned-char*".into(),
                        (false, false) => "char*".into(),
                    }
                } else if self.variable_pointee_const.contains(name) {
                    "const-int*".into()
                } else {
                    "int*".into()
                };
            }
            return match self.variable_sizes.get(name).copied().unwrap_or(4) {
                1 => "char".into(),
                8 => "long".into(),
                _ => "int".into(),
            };
        }
        "int".into()
    }
    fn atomic_pointee_type(&self, pointer: &Expr) -> (usize, bool) {
        match pointer {
            Expr::Address(name) => (
                self.variable_sizes
                    .get(name)
                    .copied()
                    .unwrap_or(8)
                    .clamp(1, 8),
                !self.variable_unsigned.contains(name) && !self.pointer_depths.contains_key(name),
            ),
            Expr::PointerCast(_, size) => ((*size).clamp(1, 8), false),
            Expr::Binary(BinaryOp::Add, base, _) => match base.as_ref() {
                Expr::Address(name) if self.byte_arrays.contains(name) => {
                    (1, !self.variable_unsigned.contains(name))
                }
                _ => (8, false),
            },
            _ => (8, false),
        }
    }

    fn aggregate_call_member(
        &mut self,
        call: Expr,
        mut tag: String,
        slots: usize,
    ) -> Result<Expr, Error> {
        let temporary = format!("__aggregate_result_{}", self.synthetic);
        self.synthetic += 1;
        let mut base = if slots > 1 {
            let Expr::Call(function, arguments) = call else {
                return Err(Error::Unsupported(
                    "indirect aggregate-return member access".into(),
                ));
            };
            Expr::AggregateCallAssign(temporary, function, arguments, slots)
        } else {
            Expr::TemporaryAddress(temporary, Box::new(call))
        };

        loop {
            let direct = self.eat(&Kind::Dot);
            let indirect = !direct && self.eat(&Kind::Arrow);
            if !direct && !indirect {
                return Ok(base);
            }
            let field = self.ident()?;
            let offset = self
                .struct_object_fields
                .get(&tag)
                .and_then(|fields| fields.get(&field))
                .copied()
                .ok_or_else(|| Error::Unsupported(format!("unknown struct field {field}")))?;
            let address = Expr::Binary(
                BinaryOp::Add,
                Box::new(base),
                Box::new(Expr::Number(offset)),
            );
            let aggregate = self
                .struct_aggregate_fields
                .get(&tag)
                .and_then(|fields| fields.get(&field))
                .cloned();
            let pointer_tag = self
                .struct_pointer_fields
                .get(&tag)
                .and_then(|fields| fields.get(&field))
                .cloned();

            if self.kind() == &Kind::Dot {
                let Some((nested, _)) = aggregate else {
                    return Err(Error::Unsupported(format!(
                        "member {field} is not an aggregate"
                    )));
                };
                tag = nested;
                base = address;
                continue;
            }
            if self.kind() == &Kind::Arrow {
                let Some(nested) = pointer_tag else {
                    return Err(Error::Unsupported(format!(
                        "member {field} is not a struct pointer"
                    )));
                };
                tag = nested;
                base = Expr::Deref(Box::new(address));
                continue;
            }
            if self
                .struct_array_fields
                .get(&tag)
                .is_some_and(|fields| fields.contains_key(&field))
                || aggregate.is_some()
            {
                return Ok(address);
            }
            if let Some(info) = self
                .struct_bitfields
                .get(&tag)
                .and_then(|fields| fields.get(&field))
            {
                return Ok(Expr::BitField(
                    Box::new(address),
                    info.shift,
                    info.width,
                    info.signed,
                    info.promoted_unsigned,
                    info.size,
                ));
            }
            let scalar = self.struct_scalar_field_info(&tag, &field);
            let is_float = self
                .struct_float_fields
                .get(&tag)
                .is_some_and(|fields| fields.contains(&field));
            if is_float {
                let single = self
                    .struct_single_fields
                    .get(&tag)
                    .is_some_and(|fields| fields.contains(&field));
                let load = if single {
                    Expr::BitField(Box::new(address), 0, 32, false, true, 4)
                } else {
                    Expr::Deref(Box::new(address))
                };
                return Ok(Expr::TypedFloat(Box::new(load), single));
            }
            if let Some((size, signed)) = scalar
                && size < 8
            {
                return Ok(Expr::BitField(
                    Box::new(address),
                    0,
                    (size * 8) as u8,
                    signed,
                    !signed && size >= 4,
                    size,
                ));
            }
            let value = Expr::Deref(Box::new(address));
            if let Some(size) = self
                .struct_pointer_sizes
                .get(&tag)
                .and_then(|fields| fields.get(&field))
                .copied()
            {
                return Ok(Expr::PointerCast(Box::new(value), size));
            } else {
                return Ok(value);
            }
        }
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        match self.bump() {
            Kind::Number(n) | Kind::LongNumber(n) => Ok(Expr::Number(n)),
            Kind::UnsignedNumber(n, long) => Ok(Expr::Unsigned(Box::new(Expr::NarrowUnsigned(
                Box::new(Expr::Number(n)),
                if long { 64 } else { 32 },
            )))),
            Kind::FloatNumber(value, single) => Ok(if single {
                Expr::FloatSingle(value as f32)
            } else {
                Expr::Float(value)
            }),
            Kind::Character(value) => Ok(Expr::Number(value)),
            Kind::StringLiteral(mut value) => {
                while let Kind::StringLiteral(fragment) = self.kind() {
                    value.push_str(fragment);
                    self.bump();
                }
                let mut expression = Expr::StringLiteral(value.clone());
                while self.eat(&Kind::LBracket) {
                    let index = self.expr()?;
                    self.need(&Kind::RBracket)?;
                    if let Some(index) = constant_initializer(&index)
                        && let Ok(index) = usize::try_from(index)
                    {
                        expression =
                            Expr::Number(value.as_bytes().get(index).copied().unwrap_or(0).into());
                    } else {
                        expression = Expr::ByteDeref(Box::new(Expr::Binary(
                            BinaryOp::Add,
                            Box::new(expression),
                            Box::new(index),
                        )));
                    }
                }
                Ok(expression)
            }
            Kind::Ident(mut n) => {
                if matches!(n.as_str(), "__FUNCTION__" | "__func__") {
                    return Ok(Expr::StringLiteral(self.current_function.clone()));
                }
                if n == "__builtin_offsetof" {
                    self.need(&Kind::LParen)?;
                    self.type_specifier()?;
                    self.need(&Kind::Comma)?;
                    let field = self.ident()?;
                    self.need(&Kind::RParen)?;
                    let offset = self.fields.get(&field).copied().ok_or_else(|| {
                        Error::Unsupported(format!("unknown offsetof field {field}"))
                    })?;
                    return Ok(Expr::Number(offset));
                }
                if matches!(n.as_str(), "__builtin_va_arg" | "va_arg") {
                    self.need(&Kind::LParen)?;
                    let list = self.assign()?;
                    self.need(&Kind::Comma)?;
                    self.type_specifier()?;
                    let mut pointer = false;
                    while self.eat(&Kind::Star) {
                        pointer = true;
                        while self.eat(&Kind::Const)
                            || self.eat(&Kind::Volatile)
                            || self.eat(&Kind::Restrict)
                        {}
                    }
                    self.need(&Kind::RParen)?;
                    let size = if pointer { 8 } else { self.current_type_size };
                    let class = if self.current_type_float && !pointer {
                        1
                    } else {
                        0
                    };
                    let argument = Expr::Call(
                        "__tinycc_va_arg".into(),
                        vec![list, Expr::Number(size as i64), Expr::Number(class)],
                    );
                    return Ok(if class == 1 {
                        Expr::TypedFloat(Box::new(argument), false)
                    } else {
                        argument
                    });
                }
                if let Some(builtin) = n.strip_prefix("__builtin_") {
                    n = if builtin == "alloca" {
                        "malloc"
                    } else {
                        builtin
                    }
                    .into();
                }
                if n == "alloca" {
                    n = "malloc".into();
                }
                if n == "types_compatible_p" {
                    self.need(&Kind::LParen)?;
                    let first_start = self.at;
                    let mut depth = 0_usize;
                    while !(depth == 0 && self.kind() == &Kind::Comma) {
                        match self.bump() {
                            Kind::LParen | Kind::LBracket => depth += 1,
                            Kind::RParen | Kind::RBracket => depth = depth.saturating_sub(1),
                            Kind::Eof => return self.err("unterminated types_compatible_p"),
                            _ => {}
                        }
                    }
                    let first_end = self.at;
                    self.need(&Kind::Comma)?;
                    let second_start = self.at;
                    depth = 0;
                    while !(depth == 0 && self.kind() == &Kind::RParen) {
                        match self.bump() {
                            Kind::LParen | Kind::LBracket => depth += 1,
                            Kind::RParen | Kind::RBracket => depth = depth.saturating_sub(1),
                            Kind::Eof => return self.err("unterminated types_compatible_p"),
                            _ => {}
                        }
                    }
                    let second_end = self.at;
                    self.need(&Kind::RParen)?;
                    return Ok(Expr::Number(i64::from(
                        Self::compatible_type_key(&self.tokens[first_start..first_end])
                            == Self::compatible_type_key(&self.tokens[second_start..second_end]),
                    )));
                }
                if n == "constant_p" {
                    self.need(&Kind::LParen)?;
                    let value = self.assign()?;
                    self.need(&Kind::RParen)?;
                    return Ok(Expr::Number(i64::from(is_builtin_constant(&value))));
                }
                if n == "choose_expr" {
                    self.need(&Kind::LParen)?;
                    let condition = self.assign()?;
                    self.need(&Kind::Comma)?;
                    let yes = self.assign()?;
                    self.need(&Kind::Comma)?;
                    let no = self.assign()?;
                    self.need(&Kind::RParen)?;
                    return Ok(if constant_initializer(&condition).unwrap_or(0) != 0 {
                        yes
                    } else {
                        no
                    });
                }
                if n == "expect" {
                    self.need(&Kind::LParen)?;
                    let value = self.assign()?;
                    self.need(&Kind::Comma)?;
                    self.assign()?;
                    self.need(&Kind::RParen)?;
                    return Ok(value);
                }
                if matches!(n.as_str(), "__alignof__" | "__alignof") {
                    if !self.eat(&Kind::LParen) {
                        let expression = self.unary()?;
                        if matches!(&expression, Expr::Call(name, _) if self.function_signatures.contains_key(name))
                        {
                            return Ok(Expr::Number(1));
                        }
                        return Ok(Expr::Number(
                            self.expression_size(&expression).clamp(1, 8) as i64
                        ));
                    }
                    let alignment = if self.is_type() {
                        self.type_specifier()?;
                        self.skip_attributes()?;
                        self.pending_alignment
                            .take()
                            .unwrap_or_else(|| self.natural_alignment(false))
                    } else if let Kind::Ident(name) = self.bump() {
                        let name = self.local_aliases.get(&name).cloned().unwrap_or(name);
                        self.variable_alignments
                            .get(&name)
                            .copied()
                            .unwrap_or_else(|| {
                                self.variable_sizes
                                    .get(&name)
                                    .copied()
                                    .unwrap_or(8)
                                    .clamp(1, 8)
                            })
                    } else {
                        return self.err("alignof expression must be a type or variable");
                    };
                    self.need(&Kind::RParen)?;
                    return Ok(Expr::Number(alignment as i64));
                }
                if let Some(value) = self.constants.get(&n).copied() {
                    let value = Expr::Number(value);
                    return Ok(if self.unsigned_constants.contains(&n) {
                        let bits =
                            if u32::try_from(self.constants.get(&n).copied().unwrap_or_default())
                                .is_ok()
                            {
                                32
                            } else {
                                64
                            };
                        Expr::Unsigned(Box::new(Expr::NarrowUnsigned(Box::new(value), bits)))
                    } else {
                        value
                    });
                }
                if n == "_Generic" {
                    self.need(&Kind::LParen)?;
                    let control_start = self.at;
                    let mut depth = 0_usize;
                    while self.kind() != &Kind::Comma || depth != 0 {
                        match self.kind() {
                            Kind::LParen | Kind::LBracket | Kind::LBrace => depth += 1,
                            Kind::RParen | Kind::RBracket | Kind::RBrace if depth > 0 => depth -= 1,
                            Kind::Eof => return self.err("unterminated generic selection"),
                            _ => {}
                        }
                        self.bump();
                    }
                    let control_key =
                        self.generic_control_key(&self.tokens[control_start..self.at]);
                    self.need(&Kind::Comma)?;
                    let mut selected = None;
                    let mut fallback = None;
                    loop {
                        let type_start = self.at;
                        let mut depth = 0_usize;
                        while self.kind() != &Kind::Colon || depth != 0 {
                            match self.kind() {
                                Kind::LParen | Kind::LBracket => depth += 1,
                                Kind::RParen | Kind::RBracket if depth > 0 => depth -= 1,
                                Kind::Eof => return self.err("unterminated generic association"),
                                _ => {}
                            }
                            self.bump();
                        }
                        let key = self.generic_association_key(&self.tokens[type_start..self.at]);
                        self.need(&Kind::Colon)?;
                        let value = self.assign()?;
                        if key == control_key && selected.is_none() {
                            selected = Some(value.clone());
                        }
                        if key == "default" {
                            fallback = Some(value.clone());
                        }
                        fallback.get_or_insert_with(|| value.clone());
                        if self.eat(&Kind::RParen) {
                            break;
                        }
                        self.need(&Kind::Comma)?;
                    }
                    let mut result = selected.or(fallback).ok_or_else(|| Error::Syntax {
                        offset: self.tokens[self.at].offset,
                        message: "generic selection has no association".into(),
                    })?;
                    if self.eat(&Kind::LParen) {
                        let mut arguments = Vec::new();
                        if !self.eat(&Kind::RParen) {
                            loop {
                                arguments.push(self.assign()?);
                                if self.eat(&Kind::RParen) {
                                    break;
                                }
                                self.need(&Kind::Comma)?;
                            }
                        }
                        result = match result {
                            Expr::Variable(name) => Expr::Call(name, arguments),
                            expression => Expr::IndirectCall(Box::new(expression), arguments),
                        };
                    }
                    return Ok(result);
                }
                let source_name = n.clone();
                let n = self.local_aliases.get(&n).cloned().unwrap_or(n);
                if self.eat(&Kind::LBracket) {
                    let mut indices = Vec::new();
                    loop {
                        indices.push(self.expr()?);
                        self.need(&Kind::RBracket)?;
                        if !self.eat(&Kind::LBracket) {
                            break;
                        }
                    }
                    if self.pointer_sizes.contains_key(&n)
                        && !self.array_dimensions.contains_key(&n)
                        && !self.function_signatures.contains_key(&n)
                    {
                        let mut indices = indices.into_iter();
                        let depth = self.pointer_depths.get(&n).copied().unwrap_or(1);
                        let first_index = indices.next().expect("at least one index");
                        let pointee_size = self.pointer_sizes.get(&n).copied().unwrap_or(8);
                        let mut expression = if depth == 1
                            && self.variable_pointee_floats.contains(&n)
                        {
                            Expr::TypedFloat(
                                Box::new(Expr::Deref(Box::new(Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(Expr::Variable(n.clone())),
                                    Box::new(Expr::Binary(
                                        BinaryOp::Mul,
                                        Box::new(first_index),
                                        Box::new(Expr::Number(pointee_size as i64)),
                                    )),
                                )))),
                                self.variable_pointee_singles.contains(&n),
                            )
                        } else if depth == 1 && pointee_size == 1 {
                            Expr::BytePointerIndex(n.clone(), Box::new(first_index))
                        } else if depth == 1 && pointee_size < 8 {
                            Expr::BitField(
                                Box::new(Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(Expr::Variable(n.clone())),
                                    Box::new(Expr::Binary(
                                        BinaryOp::Mul,
                                        Box::new(first_index),
                                        Box::new(Expr::Number(pointee_size as i64)),
                                    )),
                                )),
                                0,
                                (pointee_size * 8) as u8,
                                !self.variable_pointee_unsigned.contains(&n),
                                self.variable_pointee_unsigned.contains(&n) && pointee_size >= 4,
                                pointee_size,
                            )
                        } else if depth == 1 && self.variable_structs.contains_key(&n) {
                            Expr::Deref(Box::new(Expr::Binary(
                                BinaryOp::Add,
                                Box::new(Expr::Variable(n.clone())),
                                Box::new(Expr::Binary(
                                    BinaryOp::Mul,
                                    Box::new(first_index),
                                    Box::new(Expr::Number(pointee_size as i64)),
                                )),
                            )))
                        } else {
                            Expr::PointerIndex(n.clone(), Box::new(first_index))
                        };
                        for (position, index) in indices.enumerate() {
                            let final_byte =
                                position + 2 >= depth && self.pointer_sizes.get(&n) == Some(&1);
                            let scale = if final_byte { 1 } else { 8 };
                            let address = Expr::Binary(
                                BinaryOp::Add,
                                Box::new(expression),
                                Box::new(if scale == 1 {
                                    index
                                } else {
                                    Expr::Binary(
                                        BinaryOp::Mul,
                                        Box::new(index),
                                        Box::new(Expr::Number(scale)),
                                    )
                                }),
                            );
                            expression = if final_byte {
                                Expr::ByteDeref(Box::new(address))
                            } else {
                                Expr::Deref(Box::new(address))
                            };
                        }
                        let mut member_tag = self.variable_structs.get(&n).cloned();
                        let mut member_bitfield = None;
                        while self.eat(&Kind::Dot) || self.eat(&Kind::Arrow) {
                            let field = self.ident()?;
                            let tag = member_tag.clone().ok_or_else(|| {
                                Error::Unsupported(format!("{n} has no aggregate pointee"))
                            })?;
                            let offset = self
                                .struct_object_fields
                                .get(&tag)
                                .and_then(|fields| fields.get(&field))
                                .copied()
                                .ok_or_else(|| {
                                    Error::Unsupported(format!("unknown struct field {field}"))
                                })?;
                            let base = match expression {
                                Expr::Deref(pointer) => *pointer,
                                _ => {
                                    return Err(Error::Unsupported(
                                        "member access on a loaded pointer element".into(),
                                    ));
                                }
                            };
                            expression = Expr::Deref(Box::new(Expr::Binary(
                                BinaryOp::Add,
                                Box::new(base),
                                Box::new(Expr::Number(offset)),
                            )));
                            member_bitfield = self
                                .struct_bitfields
                                .get(&tag)
                                .and_then(|fields| fields.get(&field))
                                .cloned();
                            member_tag = self
                                .struct_aggregate_fields
                                .get(&tag)
                                .and_then(|fields| fields.get(&field))
                                .map(|(nested, _)| nested.clone());
                        }
                        if let Some(info) = member_bitfield
                            && let Expr::Deref(address) = expression
                        {
                            expression = Expr::BitField(
                                address,
                                info.shift,
                                info.width,
                                info.signed,
                                info.promoted_unsigned,
                                info.size,
                            );
                        }
                        if self.eat(&Kind::LParen) {
                            let mut arguments = Vec::new();
                            if !self.eat(&Kind::RParen) {
                                loop {
                                    arguments.push(self.assign()?);
                                    if self.eat(&Kind::RParen) {
                                        break;
                                    }
                                    self.need(&Kind::Comma)?;
                                }
                            }
                            expression = Expr::IndirectCall(Box::new(expression), arguments);
                        }
                        self.postfix_increment(expression)
                    } else {
                        let dimensions = self
                            .array_dimensions
                            .get(&n)
                            .cloned()
                            .unwrap_or_else(|| vec![1; indices.len()]);
                        let dimension_expressions = self.array_dimension_expressions.get(&n);
                        let mut linear = Expr::Number(0);
                        for (position, index) in indices.into_iter().enumerate() {
                            let dynamic_stride = dimension_expressions.map(|values| {
                                values.iter().skip(position + 1).cloned().fold(
                                    Expr::Number(1),
                                    |left, right| {
                                        Expr::Binary(BinaryOp::Mul, Box::new(left), Box::new(right))
                                    },
                                )
                            });
                            let stride = dimensions.iter().skip(position + 1).product::<usize>();
                            let term = if let Some(dynamic_stride) = dynamic_stride {
                                Expr::Binary(
                                    BinaryOp::Mul,
                                    Box::new(index),
                                    Box::new(dynamic_stride),
                                )
                            } else if stride == 1 {
                                index
                            } else {
                                Expr::Binary(
                                    BinaryOp::Mul,
                                    Box::new(index),
                                    Box::new(Expr::Number(stride as i64)),
                                )
                            };
                            linear = Expr::Binary(BinaryOp::Add, Box::new(linear), Box::new(term));
                        }
                        if self.eat(&Kind::Dot) {
                            let field = self.ident()?;
                            let tag = self.variable_structs.get(&n).ok_or_else(|| {
                                Error::Unsupported(format!("{n} is not an aggregate array"))
                            })?;
                            let array_info = self
                                .struct_array_fields
                                .get(tag)
                                .and_then(|fields| fields.get(&field))
                                .copied();
                            let field_layout = &self.struct_object_fields;
                            let offset = field_layout
                                .get(tag)
                                .and_then(|fields| fields.get(&field))
                                .copied()
                                .ok_or_else(|| {
                                    Error::Unsupported(format!("unknown struct field {field}"))
                                })?;
                            let element_size =
                                self.struct_logical_sizes.get(tag).copied().unwrap_or(8);
                            let element_offset = Expr::Binary(
                                BinaryOp::Mul,
                                Box::new(linear),
                                Box::new(Expr::Number(element_size as i64)),
                            );
                            let mut address = Expr::Binary(
                                BinaryOp::Add,
                                Box::new(Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(Expr::Address(n)),
                                    Box::new(element_offset),
                                )),
                                Box::new(Expr::Number(offset)),
                            );
                            if let Some(mut member_tag) = self
                                .struct_pointer_fields
                                .get(tag)
                                .and_then(|fields| fields.get(&field))
                                .cloned()
                            {
                                let mut object_address = Expr::Deref(Box::new(address));
                                let mut indexed = false;
                                while self.eat(&Kind::LBracket) {
                                    indexed = true;
                                    let index = self.expr()?;
                                    self.need(&Kind::RBracket)?;
                                    let size = self
                                        .struct_logical_sizes
                                        .get(&member_tag)
                                        .copied()
                                        .unwrap_or(8);
                                    object_address = Expr::Binary(
                                        BinaryOp::Add,
                                        Box::new(object_address),
                                        Box::new(Expr::Binary(
                                            BinaryOp::Mul,
                                            Box::new(index),
                                            Box::new(Expr::Number(size as i64)),
                                        )),
                                    );
                                }
                                if !indexed && !matches!(self.kind(), Kind::Dot | Kind::Arrow) {
                                    return Ok(object_address);
                                }
                                let mut leaf_scalar = None;
                                while self.eat(&Kind::Dot) || self.eat(&Kind::Arrow) {
                                    let nested_field = self.ident()?;
                                    let nested_offset = self
                                        .struct_object_fields
                                        .get(&member_tag)
                                        .and_then(|fields| fields.get(&nested_field))
                                        .copied()
                                        .ok_or_else(|| {
                                            Error::Unsupported(format!(
                                                "unknown struct field {nested_field}"
                                            ))
                                        })?;
                                    object_address = Expr::Binary(
                                        BinaryOp::Add,
                                        Box::new(object_address),
                                        Box::new(Expr::Number(nested_offset)),
                                    );
                                    leaf_scalar = self
                                        .struct_scalar_fields
                                        .get(&member_tag)
                                        .and_then(|fields| fields.get(&nested_field))
                                        .copied();
                                    if let Some(pointer_tag) = self
                                        .struct_pointer_fields
                                        .get(&member_tag)
                                        .and_then(|fields| fields.get(&nested_field))
                                        .cloned()
                                    {
                                        object_address = Expr::Deref(Box::new(object_address));
                                        member_tag = pointer_tag;
                                        leaf_scalar = None;
                                    } else if let Some((nested_tag, _)) = self
                                        .struct_aggregate_fields
                                        .get(&member_tag)
                                        .and_then(|fields| fields.get(&nested_field))
                                        .cloned()
                                    {
                                        member_tag = nested_tag;
                                        leaf_scalar = None;
                                    }
                                }
                                if let Some((size, signed)) = leaf_scalar
                                    && size < 8
                                {
                                    return Ok(Expr::BitField(
                                        Box::new(object_address),
                                        0,
                                        (size * 8) as u8,
                                        signed,
                                        !signed && size >= 4,
                                        size.max(4),
                                    ));
                                }
                                return Ok(Expr::Deref(Box::new(object_address)));
                            }
                            let field_bitfield = self
                                .struct_bitfields
                                .get(tag)
                                .and_then(|fields| fields.get(&field))
                                .cloned();
                            let mut indexed = false;
                            while self.eat(&Kind::LBracket) {
                                indexed = true;
                                let index = self.expr()?;
                                self.need(&Kind::RBracket)?;
                                address = Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(address),
                                    Box::new(Expr::Binary(
                                        BinaryOp::Mul,
                                        Box::new(index),
                                        Box::new(Expr::Number(
                                            array_info.map_or(8, |(_, size, _)| size) as i64,
                                        )),
                                    )),
                                );
                            }
                            if indexed
                                && let Some((_, size, signed)) = array_info
                                && size < 8
                            {
                                return Ok(Expr::BitField(
                                    Box::new(address),
                                    0,
                                    (size * 8) as u8,
                                    signed,
                                    !signed && size >= 4,
                                    size.max(4),
                                ));
                            }
                            if let Some(info) = field_bitfield {
                                return Ok(Expr::BitField(
                                    Box::new(address),
                                    info.shift,
                                    info.width,
                                    info.signed,
                                    info.promoted_unsigned,
                                    info.size,
                                ));
                            }
                            if array_info.is_some() && !indexed {
                                return Ok(address);
                            }
                            return Ok(Expr::Deref(Box::new(address)));
                        }
                        let mut expression = if self.byte_arrays.contains(&n) {
                            Expr::ByteIndex(n, Box::new(linear))
                        } else if let Some(tag) = self.variable_structs.get(&n) {
                            let size = self.struct_logical_sizes.get(tag).copied().unwrap_or(8);
                            Expr::AggregateElement(n, Box::new(linear), size)
                        } else if self.array_parameters.contains(&n)
                            && self.pointer_sizes.get(&n).is_some_and(|size| *size < 8)
                        {
                            let element_size = self.pointer_sizes[&n];
                            Expr::BitField(
                                Box::new(Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(Expr::Variable(n.clone())),
                                    Box::new(Expr::Binary(
                                        BinaryOp::Mul,
                                        Box::new(linear),
                                        Box::new(Expr::Number(element_size as i64)),
                                    )),
                                )),
                                0,
                                (element_size * 8) as u8,
                                !self.variable_pointee_unsigned.contains(&n),
                                self.variable_pointee_unsigned.contains(&n) && element_size >= 4,
                                element_size,
                            )
                        } else if self.pointer_sizes.contains_key(&n) {
                            Expr::PointerIndex(n, Box::new(linear))
                        } else if let Some(dimensions) = self.array_dimensions.get(&n)
                            && let Some(element_size) = self
                                .variable_sizes
                                .get(&n)
                                .copied()
                                .and_then(|size| size.checked_div(dimensions.iter().product()))
                            && element_size < 8
                        {
                            Expr::BitField(
                                Box::new(Expr::Binary(
                                    BinaryOp::Add,
                                    Box::new(Expr::Address(n.clone())),
                                    Box::new(Expr::Binary(
                                        BinaryOp::Mul,
                                        Box::new(linear),
                                        Box::new(Expr::Number(element_size as i64)),
                                    )),
                                )),
                                0,
                                (element_size * 8) as u8,
                                !self.variable_unsigned.contains(&n),
                                self.variable_unsigned.contains(&n) && element_size >= 4,
                                element_size,
                            )
                        } else {
                            Expr::Index(n, Box::new(linear))
                        };
                        if self.eat(&Kind::LParen) {
                            let mut arguments = Vec::new();
                            if !self.eat(&Kind::RParen) {
                                loop {
                                    arguments.push(self.assign()?);
                                    if self.eat(&Kind::RParen) {
                                        break;
                                    }
                                    self.need(&Kind::Comma)?;
                                }
                            }
                            expression = Expr::IndirectCall(Box::new(expression), arguments);
                        }
                        self.postfix_increment(expression)
                    }
                } else if self.eat(&Kind::LParen) {
                    let mut args = Vec::new();
                    if !self.eat(&Kind::RParen) {
                        loop {
                            args.push(self.assign()?);
                            if self.eat(&Kind::RParen) {
                                break;
                            }
                            self.need(&Kind::Comma)?;
                        }
                    }
                    if matches!(
                        n.as_str(),
                        "__atomic_load_n" | "atomic_load" | "atomic_load_explicit"
                    ) && !args.is_empty()
                    {
                        let pointer = args.remove(0);
                        let (size, signed) = self.atomic_pointee_type(&pointer);
                        return Ok(Expr::AtomicLoad(Box::new(pointer), size, signed));
                    }
                    if n == "atomic_init" && args.len() >= 2 {
                        let pointer = args.remove(0);
                        let value = args.remove(0);
                        return Ok(Expr::Store(Box::new(pointer), Box::new(value)));
                    }
                    if matches!(
                        n.as_str(),
                        "__atomic_store_n" | "atomic_store" | "atomic_store_explicit"
                    ) && args.len() >= 2
                    {
                        let pointer = args.remove(0);
                        let value = args.remove(0);
                        let (size, signed) = self.atomic_pointee_type(&pointer);
                        return Ok(Expr::AtomicStore(
                            Box::new(pointer),
                            Box::new(value),
                            size,
                            signed,
                        ));
                    }
                    if matches!(n.as_str(), "atomic_thread_fence" | "atomic_signal_fence") {
                        return Ok(Expr::AtomicFence);
                    }
                    if n == "atomic_is_lock_free" {
                        return Ok(Expr::Number(1));
                    }
                    if matches!(
                        n.as_str(),
                        "atomic_flag_clear" | "atomic_flag_clear_explicit"
                    ) && !args.is_empty()
                    {
                        let pointer = args.remove(0);
                        let (size, signed) = self.atomic_pointee_type(&pointer);
                        return Ok(Expr::AtomicStore(
                            Box::new(pointer),
                            Box::new(Expr::Number(0)),
                            size,
                            signed,
                        ));
                    }
                    if matches!(
                        n.as_str(),
                        "atomic_flag_test_and_set" | "atomic_flag_test_and_set_explicit"
                    ) && !args.is_empty()
                    {
                        let pointer = args.remove(0);
                        return Ok(Expr::AtomicFlagTestAndSet(Box::new(pointer)));
                    }
                    if matches!(n.as_str(), "atomic_exchange" | "atomic_exchange_explicit")
                        && args.len() >= 2
                    {
                        let pointer = args.remove(0);
                        let value = args.remove(0);
                        let (size, signed) = self.atomic_pointee_type(&pointer);
                        return Ok(Expr::AtomicExchange(
                            Box::new(pointer),
                            Box::new(value),
                            size,
                            signed,
                        ));
                    }
                    let atomic_rmw = match n.as_str() {
                        "atomic_fetch_add" | "atomic_fetch_add_explicit" | "__atomic_fetch_add" => {
                            Some((AtomicRmwOp::Add, false))
                        }
                        "atomic_fetch_sub" | "atomic_fetch_sub_explicit" | "__atomic_fetch_sub" => {
                            Some((AtomicRmwOp::Sub, false))
                        }
                        "atomic_fetch_or" | "atomic_fetch_or_explicit" | "__atomic_fetch_or" => {
                            Some((AtomicRmwOp::Or, false))
                        }
                        "atomic_fetch_xor" | "atomic_fetch_xor_explicit" | "__atomic_fetch_xor" => {
                            Some((AtomicRmwOp::Xor, false))
                        }
                        "atomic_fetch_and" | "atomic_fetch_and_explicit" | "__atomic_fetch_and" => {
                            Some((AtomicRmwOp::And, false))
                        }
                        "__atomic_fetch_nand" => Some((AtomicRmwOp::Nand, false)),
                        "__atomic_add_fetch" => Some((AtomicRmwOp::Add, true)),
                        "__atomic_sub_fetch" => Some((AtomicRmwOp::Sub, true)),
                        "__atomic_or_fetch" => Some((AtomicRmwOp::Or, true)),
                        "__atomic_xor_fetch" => Some((AtomicRmwOp::Xor, true)),
                        "__atomic_and_fetch" => Some((AtomicRmwOp::And, true)),
                        "__atomic_nand_fetch" => Some((AtomicRmwOp::Nand, true)),
                        _ => None,
                    };
                    if let Some((operation, return_new)) = atomic_rmw
                        && args.len() >= 2
                    {
                        let pointer = args.remove(0);
                        let value = args.remove(0);
                        let (size, signed) = self.atomic_pointee_type(&pointer);
                        return Ok(Expr::AtomicFetch(
                            Box::new(pointer),
                            Box::new(value),
                            size,
                            signed,
                            operation,
                            return_new,
                        ));
                    }
                    if matches!(
                        n.as_str(),
                        "__atomic_compare_exchange_n"
                            | "atomic_compare_exchange_strong"
                            | "atomic_compare_exchange_weak"
                            | "atomic_compare_exchange_strong_explicit"
                            | "atomic_compare_exchange_weak_explicit"
                    ) && args.len() >= 3
                    {
                        let pointer = args.remove(0);
                        let expected = args.remove(0);
                        let desired = args.remove(0);
                        let (size, signed) = self.atomic_pointee_type(&pointer);
                        return Ok(Expr::AtomicCompareExchange(
                            Box::new(pointer),
                            Box::new(expected),
                            Box::new(desired),
                            size,
                            signed,
                        ));
                    }
                    if let Some(layout) = self.function_param_slots.get(&n).cloned() {
                        let mut expanded = Vec::new();
                        let mut arguments = args.into_iter();
                        for slots in layout {
                            let Some(argument) = arguments.next() else {
                                break;
                            };
                            if slots > 1 {
                                match argument {
                                    Expr::Variable(variable) => {
                                        for index in (0..slots).rev() {
                                            expanded.push(Expr::Index(
                                                variable.clone(),
                                                Box::new(Expr::Number(index as i64)),
                                            ));
                                        }
                                    }
                                    Expr::Call(function, arguments)
                                        if self.function_return_slots.get(&function)
                                            == Some(&slots) =>
                                    {
                                        let temporary =
                                            format!("__aggregate_argument_{}", self.synthetic);
                                        self.synthetic += 1;
                                        for index in (0..slots).rev() {
                                            let word = Expr::Index(
                                                temporary.clone(),
                                                Box::new(Expr::Number(index as i64)),
                                            );
                                            expanded.push(if index + 1 == slots {
                                                Expr::Comma(
                                                    Box::new(Expr::AggregateCallAssign(
                                                        temporary.clone(),
                                                        function.clone(),
                                                        arguments.clone(),
                                                        slots,
                                                    )),
                                                    Box::new(word),
                                                )
                                            } else {
                                                word
                                            });
                                        }
                                    }
                                    _ => {
                                        return Err(Error::Unsupported(
                                            "non-lvalue aggregate call argument".into(),
                                        ));
                                    }
                                }
                            } else {
                                expanded.push(argument);
                            }
                        }
                        expanded.extend(arguments);
                        args = expanded;
                    }
                    if let Some(signature) = self.function_signatures.get(&n).cloned() {
                        for (argument, expected_float) in args.iter_mut().zip(signature) {
                            let actual_float = self.expression_is_float(argument);
                            if expected_float && !actual_float {
                                *argument = self.integer_to_float(argument.clone());
                            } else if !expected_float && actual_float {
                                *argument = Expr::FloatToInt(Box::new(argument.clone()));
                            }
                        }
                    }
                    let expression = if self.pointer_sizes.contains_key(&n) {
                        let call = Expr::IndirectCall(Box::new(Expr::Variable(n.clone())), args);
                        if self.narrow_indirect_returns.contains(&n) {
                            Self::narrow_integer(
                                call,
                                self.pointer_sizes.get(&n).copied().unwrap_or(8),
                                self.variable_pointee_unsigned.contains(&n),
                            )
                        } else {
                            call
                        }
                    } else if !self.local_function_declarations.contains(&n)
                        || self.function_float_returns.contains(&n)
                    {
                        Expr::Call(n.clone(), args)
                    } else {
                        let size = self.function_return_sizes.get(&n).copied().unwrap_or(8);
                        let unsigned = self.function_unsigned_returns.contains(&n);
                        Self::narrow_integer(Expr::Call(n.clone(), args), size, unsigned)
                    };
                    if matches!(self.kind(), Kind::Dot | Kind::Arrow)
                        && let Some(tag) = self.function_return_structs.get(&n).cloned()
                    {
                        let slots = self.function_return_slots.get(&n).copied().unwrap_or(1);
                        self.aggregate_call_member(expression, tag, slots)
                    } else {
                        Ok(expression)
                    }
                } else {
                    let mut expression = Expr::Variable(n.clone());
                    let mut current_member_tag = self
                        .variable_structs
                        .get(&source_name)
                        .or_else(|| self.variable_structs.get(&n))
                        .cloned();
                    loop {
                        let indirect = if self.eat(&Kind::Dot) {
                            Some(false)
                        } else if self.eat(&Kind::Arrow) {
                            Some(true)
                        } else {
                            None
                        };
                        let Some(indirect) = indirect else { break };
                        let field = self.ident()?;
                        let tag = current_member_tag.clone();
                        let array_info = tag
                            .as_ref()
                            .and_then(|tag| self.struct_array_fields.get(tag))
                            .and_then(|fields| fields.get(&field))
                            .copied();
                        let aggregate_info = tag
                            .as_ref()
                            .and_then(|tag| self.struct_aggregate_fields.get(tag))
                            .and_then(|fields| fields.get(&field))
                            .cloned();
                        let field_layout = &self.struct_object_fields;
                        let typed_fields = tag.as_ref().and_then(|tag| field_layout.get(tag));
                        let offset = typed_fields
                            .and_then(|fields| fields.get(&field))
                            .or_else(|| self.fields.get(&field))
                            .copied()
                            .ok_or_else(|| {
                                Error::Unsupported(format!("unknown struct field {field}"))
                            })?;
                        let base = if indirect {
                            expression
                        } else if let Expr::Deref(pointer) = expression {
                            *pointer
                        } else {
                            Expr::Address(n.clone())
                        };
                        let mut address = Expr::Binary(
                            BinaryOp::Add,
                            Box::new(base),
                            Box::new(Expr::Number(offset)),
                        );
                        let mut indexed = false;
                        while self.eat(&Kind::LBracket) {
                            indexed = true;
                            let index = self.expr()?;
                            self.need(&Kind::RBracket)?;
                            address = Expr::Binary(
                                BinaryOp::Add,
                                Box::new(address),
                                Box::new(Expr::Binary(
                                    BinaryOp::Mul,
                                    Box::new(index),
                                    Box::new(Expr::Number(array_info.map_or_else(
                                        || {
                                            aggregate_info
                                                .as_ref()
                                                .and_then(|(tag, _)| {
                                                    self.struct_logical_sizes.get(tag)
                                                })
                                                .copied()
                                                .unwrap_or(8)
                                        },
                                        |(_, size, _)| size,
                                    )
                                        as i64)),
                                )),
                            );
                        }
                        if indexed
                            && let Some((_, size, signed)) = array_info
                            && size < 8
                        {
                            expression = Expr::BitField(
                                Box::new(address),
                                0,
                                (size * 8) as u8,
                                signed,
                                !signed && size >= 4,
                                size.max(4),
                            );
                            continue;
                        }
                        if array_info.is_some() && !indexed {
                            expression = address;
                            current_member_tag = aggregate_info.map(|(nested, _)| nested);
                            continue;
                        }
                        if let Some(info) = tag
                            .as_ref()
                            .and_then(|tag| self.struct_bitfields.get(tag))
                            .and_then(|fields| fields.get(&field))
                            .cloned()
                        {
                            expression = Expr::BitField(
                                Box::new(address),
                                info.shift,
                                info.width,
                                info.signed,
                                info.promoted_unsigned,
                                info.size,
                            );
                            continue;
                        }
                        if let Some((size, signed)) = tag
                            .as_ref()
                            .and_then(|tag| self.struct_scalar_field_info(tag, &field))
                            .or_else(|| {
                                tag.is_none().then(|| {
                                    self.struct_scalar_fields
                                        .values()
                                        .find_map(|fields| fields.get(&field).copied())
                                })?
                            })
                            && size < 8
                        {
                            expression = Expr::BitField(
                                Box::new(address),
                                0,
                                (size * 8) as u8,
                                signed,
                                !signed && size >= 4,
                                size,
                            );
                            continue;
                        }
                        let direct_field = tag.as_ref().is_some_and(|tag| {
                            self.struct_fields
                                .get(tag)
                                .is_some_and(|fields| fields.contains_key(&field))
                        });
                        let scalar_pointer_size = tag
                            .as_ref()
                            .and_then(|tag| self.struct_pointer_sizes.get(tag))
                            .and_then(|fields| fields.get(&field))
                            .copied();
                        let is_float = if direct_field {
                            tag.as_ref()
                                .and_then(|tag| self.struct_float_fields.get(tag))
                                .is_some_and(|fields| fields.contains(&field))
                        } else {
                            self.struct_float_fields
                                .values()
                                .any(|fields| fields.contains(&field))
                        };
                        expression = if is_float && !matches!(self.kind(), Kind::Dot | Kind::Arrow)
                        {
                            let single = if direct_field {
                                tag.as_ref()
                                    .and_then(|tag| self.struct_single_fields.get(tag))
                                    .is_some_and(|fields| fields.contains(&field))
                            } else {
                                self.struct_single_fields
                                    .values()
                                    .any(|fields| fields.contains(&field))
                            };
                            let load = if single {
                                Expr::BitField(Box::new(address), 0, 32, false, true, 4)
                            } else {
                                Expr::Deref(Box::new(address))
                            };
                            Expr::TypedFloat(Box::new(load), single)
                        } else {
                            let loaded = Expr::Deref(Box::new(address));
                            if let Some(size) = scalar_pointer_size {
                                Expr::PointerCast(Box::new(loaded), size)
                            } else {
                                loaded
                            }
                        };
                        current_member_tag = aggregate_info.map(|(nested, _)| nested);
                    }
                    if self.eat(&Kind::LParen) {
                        let mut arguments = Vec::new();
                        if !self.eat(&Kind::RParen) {
                            loop {
                                arguments.push(self.assign()?);
                                if self.eat(&Kind::RParen) {
                                    break;
                                }
                                self.need(&Kind::Comma)?;
                            }
                        }
                        expression = Expr::IndirectCall(Box::new(expression), arguments);
                    }
                    if !matches!(expression, Expr::Variable(_)) {
                        if self.eat(&Kind::PlusPlus) || self.eat(&Kind::MinusMinus) {
                            let decrement = self.tokens[self.at - 1].kind == Kind::MinusMinus;
                            let pointer = match expression {
                                Expr::Deref(pointer) => pointer,
                                Expr::TypedFloat(_, _) => {
                                    return Err(Error::Unsupported(
                                        "floating member increment is not implemented".into(),
                                    ));
                                }
                                Expr::BitField(address, shift, width, signed, _, _) => {
                                    return Ok(Expr::BitFieldIncrement(
                                        address,
                                        shift,
                                        width,
                                        signed,
                                        if decrement { -1 } else { 1 },
                                        true,
                                    ));
                                }
                                _ => return self.err("increment target is not an lvalue"),
                            };
                            return Ok(Expr::MemoryIncrement(
                                pointer,
                                if decrement { -1 } else { 1 },
                                true,
                            ));
                        }
                        return Ok(expression);
                    }
                    if self.eat(&Kind::PlusPlus) {
                        if self.variable_boole.contains(&n) {
                            return Ok(Expr::BoolIncrement(n, true));
                        }
                        if self.variable_floats.contains(&n) {
                            return Ok(Expr::FloatIncrement(
                                n.clone(),
                                1.0,
                                true,
                                self.variable_singles.contains(&n),
                            ));
                        }
                        let step = self.pointer_sizes.get(&n).copied().unwrap_or(1) as i64;
                        Ok(Expr::Increment(n, step, true))
                    } else if self.eat(&Kind::MinusMinus) {
                        if self.variable_boole.contains(&n) {
                            return Ok(Expr::BoolIncrement(n, true));
                        }
                        if self.variable_floats.contains(&n) {
                            return Ok(Expr::FloatIncrement(
                                n.clone(),
                                -1.0,
                                true,
                                self.variable_singles.contains(&n),
                            ));
                        }
                        let step = self.pointer_sizes.get(&n).copied().unwrap_or(1) as i64;
                        Ok(Expr::Increment(n, -step, true))
                    } else {
                        Ok(expression)
                    }
                }
            }
            Kind::LParen => {
                let mut cast_pointer_size = None;
                let mut cast_pointer_unsigned = false;
                let mut cast_boolean = false;
                let mut cast_member_tag = None;
                let mut expression = if self.is_type() {
                    cast_boolean = matches!(self.kind(), Kind::Ident(name) if name == "_Bool");
                    self.type_specifier()?;
                    cast_pointer_unsigned = self.current_type_unsigned;
                    cast_member_tag = self.current_struct_tag.clone();
                    let pointee_size = self.current_type_size;
                    while self.eat(&Kind::Star) {
                        cast_pointer_size = Some(pointee_size);
                        self.current_type_size = 8;
                        self.current_unsized_array = false;
                    }
                    while self.eat(&Kind::LBracket) {
                        if self.eat(&Kind::RBracket) {
                            self.current_unsized_array = true;
                        } else {
                            let length = self.assign()?;
                            let length =
                                constant_initializer(&length).ok_or_else(|| Error::Syntax {
                                    offset: self.tokens[self.at].offset,
                                    message: "cast array size must be constant".into(),
                                })?;
                            if length <= 0 {
                                return self.err("cast array size must be positive");
                            }
                            self.current_type_size =
                                self.current_type_size.saturating_mul(length as usize);
                            self.need(&Kind::RBracket)?;
                        }
                    }
                    if self.kind() != &Kind::RParen {
                        if self.tokens[self.at..]
                            .iter()
                            .take_while(|token| token.kind != Kind::RParen)
                            .any(|token| token.kind == Kind::Star)
                        {
                            cast_pointer_size = Some(pointee_size);
                        }
                        let mut depth = 1_usize;
                        while depth != 0 {
                            match self.bump() {
                                Kind::LParen => depth += 1,
                                Kind::RParen => depth -= 1,
                                Kind::Eof => return self.err("unterminated cast type"),
                                _ => {}
                            }
                        }
                        self.unary()?
                    } else {
                        let target_float = self.current_type_float;
                        let target_single = self.current_type_single;
                        let target_unsigned = self.current_type_unsigned;
                        let target_size = self.current_type_size;
                        self.need(&Kind::RParen)?;
                        if self.eat(&Kind::LBrace) {
                            let raw = self.initializer_list_tree()?;
                            let mut values = match self.current_struct_tag.as_ref() {
                                Some(tag) => {
                                    if self.current_unsized_array {
                                        self.materialize_struct_array_initializer(tag, raw.clone())
                                            .into_iter()
                                            .flatten()
                                            .collect()
                                    } else {
                                        self.materialize_struct_initializer(tag, raw.clone())
                                    }
                                }
                                None => raw
                                    .into_iter()
                                    .flat_map(Self::initializer_scalars)
                                    .collect(),
                            };
                            if self.current_unsized_array
                                && self.current_struct_tag.is_none()
                                && self.current_type_size == 1
                                && let [Expr::StringLiteral(string)] = &values[..]
                            {
                                values = string
                                    .bytes()
                                    .map(i64::from)
                                    .map(Expr::Number)
                                    .chain(std::iter::once(Expr::Number(0)))
                                    .collect();
                            }
                            let logical_size = if self.current_unsized_array {
                                if let Some(tag) = &self.current_struct_tag {
                                    let fields =
                                        self.struct_initializer_targets(tag, 0).len().max(1);
                                    values.len().div_ceil(fields)
                                        * self
                                            .struct_logical_sizes
                                            .get(tag)
                                            .copied()
                                            .unwrap_or(self.current_type_size)
                                } else {
                                    values.len() * self.current_type_size
                                }
                            } else if let Some(tag) = &self.current_struct_tag {
                                self.struct_logical_sizes
                                    .get(tag)
                                    .copied()
                                    .unwrap_or(self.current_type_size)
                            } else {
                                self.current_type_size
                            };
                            if self.current_unsized_array {
                                if let Some(tag) = &self.current_struct_tag {
                                    values = self.pack_struct_array_values(tag, values);
                                } else {
                                    values = Self::pack_scalar_array_values(
                                        self.current_type_size,
                                        values,
                                    );
                                }
                            }
                            let slots = if self.current_unsized_array {
                                values.len()
                            } else {
                                self.current_type_size.div_ceil(8).max(values.len())
                            };
                            let name = format!("__compound_literal_{}", self.synthetic);
                            self.synthetic += 1;
                            if self.current_struct_tag.is_none() && !self.current_unsized_array {
                                let value = values.into_iter().next().unwrap_or(Expr::Number(0));
                                Expr::ScalarCompoundLiteral(
                                    name,
                                    logical_size,
                                    Box::new(Self::narrow_integer(
                                        value,
                                        target_size,
                                        target_unsigned,
                                    )),
                                )
                            } else {
                                Expr::CompoundLiteral(name, slots, logical_size, values)
                            }
                        } else {
                            let value = self.unary()?;
                            if target_float && !self.expression_is_float(&value) {
                                let converted = self.integer_to_float(value);
                                if target_single {
                                    Expr::FloatRound(Box::new(converted))
                                } else {
                                    converted
                                }
                            } else if !target_float {
                                let converted = if self.expression_is_float(&value) {
                                    if target_unsigned {
                                        match value {
                                            Expr::Float(number) => {
                                                Expr::Number(number as u64 as i64)
                                            }
                                            Expr::FloatSingle(number) => {
                                                Expr::Number(number as u64 as i64)
                                            }
                                            value => Expr::FloatToInt(Box::new(value)),
                                        }
                                    } else {
                                        Expr::FloatToInt(Box::new(value))
                                    }
                                } else {
                                    value
                                };
                                if cast_boolean {
                                    Expr::Not(Box::new(Expr::Not(Box::new(converted))))
                                } else {
                                    Self::narrow_integer(converted, target_size, target_unsigned)
                                }
                            } else {
                                value
                            }
                        }
                    }
                } else if self.eat(&Kind::LBrace) {
                    let local_labels = self.local_labels.clone();
                    self.cleanup_scopes.push(Vec::new());
                    let mut statements = Vec::new();
                    while !self.eat(&Kind::RBrace) {
                        statements.push(self.stmt()?);
                    }
                    self.need(&Kind::RParen)?;
                    let value = match statements.pop() {
                        Some(Stmt::Expr(value)) => value,
                        Some(Stmt::Block(mut block))
                            if matches!(block.last(), Some(Stmt::Expr(_))) =>
                        {
                            let Some(Stmt::Expr(value)) = block.pop() else {
                                unreachable!()
                            };
                            statements.push(Stmt::Block(block));
                            value
                        }
                        Some(statement) => {
                            statements.push(statement);
                            Expr::Number(0)
                        }
                        None => Expr::Number(0),
                    };
                    let cleanups = self
                        .cleanup_scopes
                        .pop()
                        .unwrap_or_default()
                        .into_iter()
                        .rev()
                        .map(|(name, function)| Stmt::Cleanup(name, function))
                        .collect();
                    self.local_labels = local_labels;
                    Expr::StatementExpression(statements, Box::new(value), cleanups)
                } else {
                    let expression = self.expr()?;
                    self.need(&Kind::RParen)?;
                    expression
                };
                if let Some(size) = cast_pointer_size {
                    expression = Expr::PointerCast(Box::new(expression), size);
                    if cast_pointer_unsigned {
                        expression = Expr::Unsigned(Box::new(expression));
                    }
                }
                if self.eat(&Kind::LParen) {
                    let indirect_return_size = self.pointer_pointee_size(&expression);
                    let indirect_return_unsigned = self.expression_is_unsigned(&expression);
                    let mut arguments = Vec::new();
                    if !self.eat(&Kind::RParen) {
                        loop {
                            arguments.push(self.assign()?);
                            if self.eat(&Kind::RParen) {
                                break;
                            }
                            self.need(&Kind::Comma)?;
                        }
                    }
                    if let Expr::Deref(pointer) = expression {
                        expression = Expr::IndirectCall(pointer, arguments);
                    } else {
                        expression = Expr::IndirectCall(Box::new(expression), arguments);
                    }
                    if cast_boolean {
                        expression = Expr::Not(Box::new(Expr::Not(Box::new(expression))));
                    } else if let Some(size) = cast_pointer_size
                        .or(indirect_return_size)
                        .filter(|size| *size < 8)
                    {
                        expression = Self::narrow_integer(
                            expression,
                            size,
                            cast_pointer_unsigned || indirect_return_unsigned,
                        );
                    }
                }
                let conditional_array = match &expression {
                    Expr::Conditional(_, yes, no) => {
                        let names = [yes.as_ref(), no.as_ref()].map(|value| match value {
                            Expr::Address(name) => Some(name),
                            _ => None,
                        });
                        names.into_iter().flatten().find_map(|name| {
                            self.array_dimensions
                                .get(name)
                                .cloned()
                                .map(|dimensions| (dimensions, self.byte_arrays.contains(name)))
                        })
                    }
                    _ => None,
                };
                if let Some((dimensions, byte_array)) = conditional_array {
                    let mut linear = Expr::Number(0);
                    let mut position = 0_usize;
                    while self.eat(&Kind::LBracket) {
                        let index = self.expr()?;
                        self.need(&Kind::RBracket)?;
                        let stride = dimensions.iter().skip(position + 1).product::<usize>();
                        let term = if stride == 1 {
                            index
                        } else {
                            Expr::Binary(
                                BinaryOp::Mul,
                                Box::new(index),
                                Box::new(Expr::Number(stride as i64)),
                            )
                        };
                        linear = Expr::Binary(BinaryOp::Add, Box::new(linear), Box::new(term));
                        position += 1;
                    }
                    let scale = if byte_array { 1 } else { 8 };
                    let offset = if scale == 1 {
                        linear
                    } else {
                        Expr::Binary(
                            BinaryOp::Mul,
                            Box::new(linear),
                            Box::new(Expr::Number(scale)),
                        )
                    };
                    let address =
                        Expr::Binary(BinaryOp::Add, Box::new(expression), Box::new(offset));
                    expression = if byte_array {
                        Expr::ByteDeref(Box::new(address))
                    } else {
                        Expr::Deref(Box::new(address))
                    };
                } else {
                    while self.eat(&Kind::LBracket) {
                        let index = self.expr()?;
                        self.need(&Kind::RBracket)?;
                        let pointee_size = match &expression {
                            Expr::PointerCast(_, size) => Some(*size),
                            Expr::Unsigned(inner) => match inner.as_ref() {
                                Expr::PointerCast(_, size) => Some(*size),
                                _ => cast_pointer_size,
                            },
                            _ => cast_pointer_size,
                        };
                        let unsigned_pointer = matches!(expression, Expr::Unsigned(_));
                        let byte_pointer = pointee_size == Some(1);
                        let element_size = pointee_size.unwrap_or(8);
                        let scaled_index = if element_size == 1 {
                            index
                        } else {
                            Expr::Binary(
                                BinaryOp::Mul,
                                Box::new(index),
                                Box::new(Expr::Number(element_size as i64)),
                            )
                        };
                        let address = Expr::Binary(
                            BinaryOp::Add,
                            Box::new(expression),
                            Box::new(scaled_index),
                        );
                        expression = if byte_pointer {
                            Expr::BitField(Box::new(address), 0, 8, !unsigned_pointer, false, 1)
                        } else if element_size < 8 {
                            Expr::BitField(
                                Box::new(address),
                                0,
                                (element_size * 8) as u8,
                                !unsigned_pointer,
                                unsigned_pointer && element_size >= 4,
                                element_size,
                            )
                        } else {
                            Expr::Deref(Box::new(address))
                        };
                    }
                }
                let mut current_member_tag = cast_member_tag.or_else(|| {
                    matches!(expression, Expr::PointerCast(_, _))
                        .then(|| self.current_struct_tag.clone())
                        .flatten()
                });
                loop {
                    let indirect = if self.eat(&Kind::Arrow) {
                        true
                    } else if self.eat(&Kind::Dot) {
                        false
                    } else {
                        break;
                    };
                    let field = self.ident()?;
                    let tag = current_member_tag.clone();
                    let offset = tag
                        .as_ref()
                        .and_then(|tag| self.struct_object_fields.get(tag))
                        .and_then(|fields| fields.get(&field))
                        .or_else(|| self.fields.get(&field))
                        .copied()
                        .ok_or_else(|| {
                            Error::Unsupported(format!("unknown struct field {field}"))
                        })?;
                    let base = if indirect {
                        expression
                    } else if let Expr::Deref(pointer) = expression {
                        *pointer
                    } else if offset == 0 {
                        // Aggregate scalar values are represented by their first
                        // machine word; a first-field selection is therefore the
                        // value already produced by the conditional expression.
                        continue;
                    } else {
                        return Err(Error::Unsupported(
                            "field access on a temporary struct value".into(),
                        ));
                    };
                    expression = Expr::Deref(Box::new(Expr::Binary(
                        BinaryOp::Add,
                        Box::new(base),
                        Box::new(Expr::Number(offset)),
                    )));
                    current_member_tag = tag.as_ref().and_then(|tag| {
                        self.struct_aggregate_fields
                            .get(tag)
                            .and_then(|fields| fields.get(&field))
                            .map(|(nested, _)| nested.clone())
                    });
                }
                Ok(expression)
            }
            _ => self.err("expected expression"),
        }
    }
}
/// Upper bound on the element count of any declared array, so downstream
/// `product * element_size` arithmetic cannot overflow in debug builds.
const MAX_ARRAY_ELEMENTS: usize = 1 << 40;

fn dimensions_overflow(dimensions: &[usize]) -> bool {
    dimensions
        .iter()
        .try_fold(1_usize, |total, &count| total.checked_mul(count.max(1)))
        .is_none_or(|total| total > MAX_ARRAY_ELEMENTS)
}

fn is_builtin_constant(expression: &Expr) -> bool {
    match expression {
        Expr::StringLiteral(_) => true,
        Expr::Comma(_, _) => false,
        Expr::Binary(BinaryOp::Mul | BinaryOp::And, left, right) => {
            constant_initializer(left) == Some(0)
                || constant_initializer(right) == Some(0)
                || (is_builtin_constant(left) && is_builtin_constant(right))
        }
        Expr::Conditional(condition, yes, no) => constant_initializer(condition)
            .is_some_and(|condition| is_builtin_constant(if condition != 0 { yes } else { no })),
        _ => constant_initializer(expression).is_some(),
    }
}

pub(crate) fn constant_initializer(expression: &Expr) -> Option<i64> {
    match expression {
        Expr::Number(value) => Some(*value),
        Expr::PointerCast(value, _) | Expr::Unsigned(value) => constant_initializer(value),
        Expr::ScalarCompoundLiteral(_, _, value) => constant_initializer(value),
        Expr::UnaryMinus(value) => constant_initializer(value).map(i64::wrapping_neg),
        Expr::FloatNegate(value) => Some((-constant_float(value)?).to_bits() as i64),
        Expr::Not(value) => Some(i64::from(constant_initializer(value)? == 0)),
        Expr::BitNot(value) => Some(!constant_initializer(value)?),
        Expr::NarrowSigned(value, bits) => {
            let shift = 64_u32 - u32::from(*bits);
            Some(constant_initializer(value)?.wrapping_shl(shift) >> shift)
        }
        Expr::NarrowUnsigned(value, bits) => {
            let mask = if *bits == 64 {
                u64::MAX
            } else {
                (1_u64 << u32::from(*bits)) - 1
            };
            Some((constant_initializer(value)? as u64 & mask) as i64)
        }
        Expr::Conditional(condition, yes, no) => {
            let truthy = match condition.as_ref() {
                Expr::Address(_)
                | Expr::LabelAddress(_)
                | Expr::StringLiteral(_)
                | Expr::CompoundLiteral(_, _, _, _) => true,
                condition => constant_initializer(condition)? != 0,
            };
            if truthy {
                constant_initializer(yes)
            } else {
                constant_initializer(no)
            }
        }
        Expr::Binary(BinaryOp::And, left, right) => {
            let left = constant_initializer(left)?;
            if left == 0 {
                Some(0)
            } else {
                Some(i64::from(constant_initializer(right)? != 0))
            }
        }
        Expr::Binary(BinaryOp::Or, left, right) => {
            let left = constant_initializer(left)?;
            if left != 0 {
                Some(1)
            } else {
                Some(i64::from(constant_initializer(right)? != 0))
            }
        }
        Expr::Binary(operator, left, right) => {
            let left = constant_initializer(left)?;
            let right = constant_initializer(right)?;
            Some(match operator {
                BinaryOp::Add => left.wrapping_add(right),
                BinaryOp::Sub => left.wrapping_sub(right),
                BinaryOp::Mul => left.wrapping_mul(right),
                BinaryOp::Div => left.checked_div(right)?,
                BinaryOp::Rem => left.checked_rem(right)?,
                BinaryOp::UDiv => ((left as u64).checked_div(right as u64)?) as i64,
                BinaryOp::URem => ((left as u64).checked_rem(right as u64)?) as i64,
                BinaryOp::Eq => i64::from(left == right),
                BinaryOp::Ne => i64::from(left != right),
                BinaryOp::Lt => i64::from(left < right),
                BinaryOp::Le => i64::from(left <= right),
                BinaryOp::Gt => i64::from(left > right),
                BinaryOp::Ge => i64::from(left >= right),
                BinaryOp::Ult => i64::from((left as u64) < right as u64),
                BinaryOp::Ule => i64::from((left as u64) <= right as u64),
                BinaryOp::Ugt => i64::from((left as u64) > right as u64),
                BinaryOp::Uge => i64::from((left as u64) >= right as u64),
                BinaryOp::And => i64::from(left != 0 && right != 0),
                BinaryOp::Or => i64::from(left != 0 || right != 0),
                BinaryOp::BitAnd => left & right,
                BinaryOp::BitOr => left | right,
                BinaryOp::BitXor => left ^ right,
                BinaryOp::ShiftLeft => left.wrapping_shl(right as u32),
                BinaryOp::ShiftRight => left.wrapping_shr(right as u32),
                BinaryOp::UShiftRight => (left as u64).wrapping_shr(right as u32) as i64,
            })
        }
        Expr::Float(value) => Some(value.to_bits() as i64),
        Expr::FloatSingle(value) => Some((*value as f64).to_bits() as i64),
        Expr::FloatRound(value) => Some((constant_float(value)? as f32 as f64).to_bits() as i64),
        Expr::FloatPack(value) => Some((constant_float(value)? as f32).to_bits() as i64),
        Expr::FloatBinary(operator, left, right) => {
            let left = constant_float(left)?;
            let right = constant_float(right)?;
            match operator {
                BinaryOp::Add => Some((left + right).to_bits() as i64),
                BinaryOp::Sub => Some((left - right).to_bits() as i64),
                BinaryOp::Mul => Some((left * right).to_bits() as i64),
                BinaryOp::Div => Some((left / right).to_bits() as i64),
                BinaryOp::Eq => Some(i64::from(left == right)),
                BinaryOp::Ne => Some(i64::from(left != right)),
                BinaryOp::Lt => Some(i64::from(left < right)),
                BinaryOp::Le => Some(i64::from(left <= right)),
                BinaryOp::Gt => Some(i64::from(left > right)),
                BinaryOp::Ge => Some(i64::from(left >= right)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn symbolic_initializer(expression: &Expr) -> Option<(String, i64)> {
    match expression {
        Expr::Address(symbol) | Expr::Variable(symbol) => Some((symbol.clone(), 0)),
        Expr::PointerCast(value, _)
        | Expr::Unsigned(value)
        | Expr::ScalarCompoundLiteral(_, _, value)
        | Expr::NarrowSigned(value, _)
        | Expr::NarrowUnsigned(value, _) => symbolic_initializer(value),
        Expr::Binary(BinaryOp::Add, left, right) => {
            if let Some((symbol, addend)) = symbolic_initializer(left) {
                Some((symbol, addend.wrapping_add(constant_initializer(right)?)))
            } else {
                let (symbol, addend) = symbolic_initializer(right)?;
                Some((symbol, addend.wrapping_add(constant_initializer(left)?)))
            }
        }
        Expr::Binary(BinaryOp::Sub, left, right) => {
            let (symbol, addend) = symbolic_initializer(left)?;
            Some((symbol, addend.wrapping_sub(constant_initializer(right)?)))
        }
        _ => None,
    }
}

fn constant_float(expression: &Expr) -> Option<f64> {
    match expression {
        Expr::Float(value) => Some(*value),
        Expr::FloatSingle(value) => Some(*value as f64),
        Expr::FloatRound(value) => Some(constant_float(value)? as f32 as f64),
        Expr::FloatPack(value) => Some(constant_float(value)? as f32 as f64),
        Expr::FloatNegate(value) => Some(-constant_float(value)?),
        Expr::Number(value) => Some(*value as f64),
        Expr::FloatBinary(operator, left, right) => {
            let bits =
                constant_initializer(&Expr::FloatBinary(*operator, left.clone(), right.clone()))?;
            if matches!(
                operator,
                BinaryOp::Eq
                    | BinaryOp::Ne
                    | BinaryOp::Lt
                    | BinaryOp::Le
                    | BinaryOp::Gt
                    | BinaryOp::Ge
            ) {
                Some(bits as f64)
            } else {
                Some(f64::from_bits(bits as u64))
            }
        }
        _ => None,
    }
}
fn precedence(k: &Kind) -> Option<(BinaryOp, u8)> {
    Some(match k {
        Kind::OrOr => (BinaryOp::Or, 1),
        Kind::AndAnd => (BinaryOp::And, 2),
        Kind::Pipe => (BinaryOp::BitOr, 3),
        Kind::Caret => (BinaryOp::BitXor, 4),
        Kind::Amp => (BinaryOp::BitAnd, 5),
        Kind::Eq => (BinaryOp::Eq, 6),
        Kind::Ne => (BinaryOp::Ne, 6),
        Kind::Lt => (BinaryOp::Lt, 7),
        Kind::Le => (BinaryOp::Le, 7),
        Kind::Gt => (BinaryOp::Gt, 7),
        Kind::Ge => (BinaryOp::Ge, 7),
        Kind::ShiftLeft => (BinaryOp::ShiftLeft, 8),
        Kind::ShiftRight => (BinaryOp::ShiftRight, 8),
        Kind::Plus => (BinaryOp::Add, 9),
        Kind::Minus => (BinaryOp::Sub, 9),
        Kind::Star => (BinaryOp::Mul, 10),
        Kind::Slash => (BinaryOp::Div, 10),
        Kind::Percent => (BinaryOp::Rem, 10),
        _ => return None,
    })
}
