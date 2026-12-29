use crate::meanings::refused_parts;
use crate::types::Type;
use sankode_core::{BUILTIN_TYPES, BUILTIN_TYPES_WITH_METHODS, Origin, Sign,
    BinaryOp, Branch, ConstantDecl, Expr, ExprKind, FunctionDecl, ImplBlock, Program, Repeated, Span, Statement, TopLevelItem,
    TraitDecl, TypeAnnotation, UnaryOp,
};
use sankode_eval::{constant_values, ConstantError, Value};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum TypeError {
    #[error("प्रकारभेदः (Type mismatch): अपेक्षितः '{expected}', किन्तु प्राप्तः '{found}' at {span}")]
    Mismatch {
        expected: String,
        found: String,
        span: Span,
    },
    #[error("अज्ञातः चरः (Undefined variable) '{name}' at {span}")]
    UndefinedVar { name: String, span: Span },
    #[error("अज्ञाता क्रिया (Undefined function) '{name}' at {span}")]
    UndefinedFunc { name: String, span: Span },
    #[error("तर्कसंख्यादोषः (Argument count mismatch): अपेक्षिताः {expected}, किन्तु प्राप्ताः {found} at {span}")]
    ArgCountMismatch {
        expected: usize,
        found: usize,
        span: Span,
    },
    #[error("अविकार्यचरस्य परिवर्तनम् अमान्यम् (Cannot mutate immutable variable) '{name}' at {span}")]
    CannotMutateImmutable { name: String, span: Span },
    #[error("अज्ञाता संरचना (Undefined struct) '{name}' at {span}")]
    UndefinedStruct { name: String, span: Span },
    #[error("अज्ञातः प्रकारः (Unknown type) '{name}' at {span}")]
    UndefinedType { name: String, span: Span },
    #[error("अज्ञातं क्षेत्रम् (Undefined field) '{field}' in struct '{struct_name}' at {span}")]
    UndefinedField { struct_name: String, field: String, span: Span },
    #[error("अज्ञाता विधिः (Undefined method) '{method}' for struct '{struct_name}' at {span}")]
    UndefinedMethod { struct_name: String, method: String, span: Span },
    #[error("अनुपस्थितं क्षेत्रम् (Missing field) '{field}' in struct '{struct_name}' at {span}")]
    MissingStructField { struct_name: String, field: String, span: Span },
    #[error("प्रतिदानाभावः (Missing return): क्रिया '{name}' सर्वेषु मार्गेषु '{expected}' न प्रतिददाति (not every path returns a value) at {span}")]
    MissingReturn { name: String, expected: String, span: Span },
    #[error("सीमातिक्रमः (Literal out of range): '{value}' '{ty}' प्रकारे न माति (does not fit) at {span}")]
    LiteralOutOfRange { value: String, ty: String, span: Span },
    #[error("अज्ञातः विकल्पः (Unknown choice) '{enum_name}.{choice}' at {span}")]
    UndefinedChoice { enum_name: String, choice: String, span: Span },
    #[error("शाखाभावः (Missing branch): '{enum_name}' इत्यस्य {missing}, अन्यथा वा अपेक्षितम् (add these choices or an अन्यथा) at {span}")]
    MissingBranch { enum_name: String, missing: String, span: Span },
    #[error("विधयः अनुपस्थिताः (Missing methods): '{target}' इत्यस्मिन् '{of}' गुणस्य {missing} अपेक्षितम् (add these methods) at {span}")]
    MissingMethods { target: String, of: String, missing: String, span: Span },
    #[error("विधिः '{method}' गुणे '{of}' नास्ति (The trait has no such method, write it in a विधान without the trait) at {span}")]
    NotInTrait { method: String, of: String, span: Span },
    #[error("विधिः '{method}' '{target}' इत्यस्य द्विः दत्ता (The type gets this method twice) at {span}")]
    MethodTwice { target: String, method: String, span: Span },
    #[error("'{target}' ऋणं धारयति, अतः गुणः न शक्यते (A type that contains references cannot have a trait) at {span}")]
    TraitWithReferences { target: String, span: Span },
    #[error("विधानदोषः: '{name}' प्रकाराय विधयः न दीयन्ते; ते संरचना-विकल्पेभ्यः पूर्ण६४-अंश६४-सूत्र-द्वैधेभ्यः च दीयन्ते (Methods can be given to structures, enums, पूर्ण६४, अंश६४, सूत्र and द्वैध, but not to '{name}') at {span}")]
    NoMethodsForType { name: String, span: Span },
    #[error("विधानदोषः: '{name}' प्रकारस्य मानं स्वस्थाने न परिवर्तते, अतः 'चलऋण स्व' न शक्यते (A value of type '{name}' is never changed in place, so its methods cannot take चलऋण स्व) at {span}")]
    ChangesBuiltin { name: String, span: Span },
    #[error("प्रकारभेदः (Type mismatch): अङ्गप्रकारः लेखनीयः, यथा 'सूची[{element}]' (A list holds such values only if it names their type) at {span}")]
    UnnamedElements { element: String, span: Span },
    #[error("{0}")]
    Constant(#[from] ConstantError),
    #[error("'अर्थ {sign}' इत्यनेन क्रिया सकृद् एव न चलेत्, अतः तस्याः फलाय पूर्वं नाम देयम् (With this meaning a call in the expression may not run exactly once; give it a name first) at {span}")]
    MeaningRepeats { sign: String, span: Span },
}

/// An expression that the checker refused, and that a dialect can give a meaning to.
#[derive(Debug)]
pub struct Refusal {
    pub sign: Sign,
    /// The types of the parts that the parameters of a meaning stand for.
    pub types: Vec<Type>,
    pub span: Span,
    pub parts: Vec<Span>,
    /// Only to be compared, because the expression may be gone.
    pub(crate) place: *const Expr,
}

#[derive(Debug, Clone)]
pub struct VarInfo {
    pub ty: Type,
    pub is_mut: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructInfo {
    pub name: String,
    pub fields: HashMap<String, Type>,
    pub field_order: Vec<String>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EnumInfo {
    pub is_plain: bool,
    /// Each choice with its fields, all in the order they are declared.
    pub choices: Vec<(String, Vec<(String, Type)>)>,
}

type Enums = HashMap<String, EnumInfo>;

/// The fields of a choice, or `None` if there is no such choice.
fn choice_fields<'e>(enums: &'e Enums, enum_name: &str, choice: &str) -> Option<&'e [(String, Type)]> {
    enums.get(enum_name)?.choices.iter().find(|(name, _)| name == choice).map(|(_, fields)| &fields[..])
}

/// The type an annotation stands for, with the enums and traits among the names found.
fn annotated_type(ann: &TypeAnnotation, enums: &Enums, traits: &HashSet<String>) -> Type {
    fn resolve(ty: Type, enums: &Enums, traits: &HashSet<String>) -> Type {
        let inside = |inner: Box<Type>| Box::new(resolve(*inner, enums, traits));
        match ty {
            Type::Struct(name) if traits.contains(&name) => Type::Trait(name),
            Type::Struct(name) => match enums.get(&name) {
                Some(info) => Type::Enum { name, is_plain: info.is_plain },
                None => Type::Struct(name),
            },
            Type::Reference(inner) => Type::Reference(inside(inner)),
            Type::MutReference(inner) => Type::MutReference(inside(inner)),
            Type::Soochi(inner) => Type::Soochi(inside(inner)),
            other => other,
        }
    }
    resolve(Type::from_annotation(ann), enums, traits)
}

#[derive(Debug, Clone)]
pub struct FuncSignature {
    pub params: Vec<Type>,
    pub return_type: Type,
    pub span: Span,
}

pub struct TypeChecker {
    functions: HashMap<String, FuncSignature>,
    builtins: HashSet<String>,
    structs: HashMap<String, StructInfo>,
    enums: Enums,
    traits: HashSet<String>,
    /// Each type with a trait it has.
    has_trait: HashSet<(String, String)>,
    methods: HashMap<(String, String), FuncSignature>,
    scopes: Vec<HashMap<String, VarInfo>>,
    current_return_type: Type,
    types: HashMap<*const Expr, Type>,
    /// The refused expression behind the error that ended the check.
    pub(crate) refusal: Option<Refusal>,
    /// Where expressions begin that a meaning has replaced as a whole. The program can
    /// still use them as conditions, which is not the doing of the meaning.
    pub(crate) replaced: HashSet<usize>,
}

/// Whether a value of type `ty` can contain a reference. A सूची of unnamed type
/// never does, because it holds only plain values and strings.
fn holds_references(ty: &Type, structs: &HashMap<String, StructInfo>, enums: &Enums) -> bool {
    fn visit<'a>(
        ty: &'a Type,
        structs: &'a HashMap<String, StructInfo>,
        enums: &'a Enums,
        seen: &mut HashSet<&'a str>,
    ) -> bool {
        match ty {
            Type::Reference(_) | Type::MutReference(_) => true,
            Type::Soochi(element) => visit(element, structs, enums, seen),
            Type::Struct(name) => {
                seen.insert(name)
                    && structs.get(name).is_some_and(|info| info.fields.values().any(|field| visit(field, structs, enums, seen)))
            }
            Type::Enum { name, .. } => {
                seen.insert(name)
                    && enums.get(name).is_some_and(|info| {
                        let mut fields = info.choices.iter().flat_map(|(_, fields)| fields);
                        fields.any(|(_, field)| visit(field, structs, enums, seen))
                    })
            }
            _ => false,
        }
    }
    visit(ty, structs, enums, &mut HashSet::new())
}

/// A program that passed the type checker, with what the checker found out.
pub struct TypedProgram<'a> {
    pub program: &'a Program,
    // Keyed by address: `program` stays borrowed, so its expressions cannot move.
    types: HashMap<*const Expr, Type>,
    functions: HashMap<String, FuncSignature>,
    builtins: HashSet<String>,
    structs: HashMap<String, StructInfo>,
    enums: Enums,
    traits: HashSet<String>,
    methods: HashMap<(String, String), FuncSignature>,
}

impl TypedProgram<'_> {
    pub fn type_of(&self, expr: &Expr) -> &Type {
        self.types.get(&(expr as *const Expr)).unwrap_or(&Type::Unknown)
    }

    /// The signature of a function of the program, or `None` for a built-in.
    pub fn function(&self, name: &str) -> Option<&FuncSignature> {
        if self.builtins.contains(name) {
            return None;
        }
        self.functions.get(name)
    }

    pub fn method(&self, structure: &str, name: &str) -> Option<&FuncSignature> {
        self.methods.get(&(structure.to_string(), name.to_string()))
    }

    pub fn field(&self, structure: &str, name: &str) -> Option<&Type> {
        self.structs.get(structure)?.fields.get(name)
    }

    pub fn holds_references(&self, ty: &Type) -> bool {
        holds_references(ty, &self.structs, &self.enums)
    }

    /// The fields of a choice of an enum, in the order they are declared.
    pub fn choice_fields(&self, enum_name: &str, choice: &str) -> &[(String, Type)] {
        choice_fields(&self.enums, enum_name, choice).unwrap_or(&[])
    }

    pub fn annotated_type(&self, ann: &TypeAnnotation) -> Type {
        annotated_type(ann, &self.enums, &self.traits)
    }

    /// The type of a variable declared with this annotation and first value.
    pub fn variable_type(&self, ann: Option<&TypeAnnotation>, init: &Expr) -> Type {
        let init = self.type_of(init);
        ann.map_or_else(|| init.clone(), |ann| named_elements(self.annotated_type(ann), init))
    }
}

/// The type of a variable declared as `declared`. If that is a सूची of unnamed
/// element type, its first value may name it.
fn named_elements(declared: Type, init: &Type) -> Type {
    match (&declared, init) {
        (Type::SoochiAny, Type::Soochi(element)) if !element.is_plain() && !element.is_reference() => init.clone(),
        _ => declared,
    }
}

/// The error for a value of type `found` where one of type `expected` is needed.
fn mismatch(expected: &Type, found: &Type, span: Span) -> TypeError {
    let unnamed = |list: &Type, other: &Type| match (list, other) {
        (Type::SoochiAny, Type::Soochi(element)) if !element.is_plain() && !element.is_reference() => Some(element.to_string()),
        _ => None,
    };
    let element = match (expected, found) {
        (Type::Unknown, found) if !found.is_plain() && !found.is_reference() => Some(found.to_string()),
        (Type::MutReference(a), Type::MutReference(b)) => unnamed(a, b).or_else(|| unnamed(b, a)),
        (a, b) => unnamed(a, b),
    };
    match element {
        Some(element) => TypeError::UnnamedElements { element, span },
        None => TypeError::Mismatch { expected: expected.to_string(), found: found.to_string(), span },
    }
}

/// A method of `owner` as its callers see it. स्व and ऋण स्व are the same to them.
fn promise(signature: &FuncSignature, name: &str, owner: &str) -> String {
    let params = signature.params.iter().enumerate().map(|(i, ty)| match ty {
        Type::MutReference(_) if i == 0 && ty.name_for_methods() == Some(owner) => "चलऋण स्व".to_string(),
        _ if i == 0 && ty.name_for_methods() == Some(owner) => "स्व".to_string(),
        other => other.to_string(),
    });
    format!("{}({}) -> {}", name, params.collect::<Vec<_>>().join(", "), signature.return_type)
}

/// The type a reference points to, or the type itself.
fn referent(ty: Type) -> Type {
    match ty {
        Type::Reference(inner) | Type::MutReference(inner) => *inner,
        other => other,
    }
}

/// Whether `expected` is the type for calculations with the smaller type `actual`.
fn widens(expected: &Type, actual: &Type) -> bool {
    expected != actual && *expected == actual.clone().widened()
}

/// The value of an integer literal, with its sign if it has one.
fn integer_literal(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::DevanagariInteger(value, _) => Some(i128::from(*value)),
        ExprKind::Unary { op: UnaryOp::Neg, expr: inner } => match &inner.kind {
            ExprKind::DevanagariInteger(value, _) => Some(-i128::from(*value)),
            _ => None,
        },
        _ => None,
    }
}

/// Checks that an integer fits in the integer type `ty`.
fn require_in_range(value: i128, ty: &Type, span: Span) -> Result<(), TypeError> {
    match ty.integer_range() {
        Some((low, high)) if value < low || value > high => {
            let digits: String = value
                .unsigned_abs()
                .to_string()
                .bytes()
                .map(|b| char::from_u32('०' as u32 + u32::from(b - b'0')).unwrap())
                .collect();
            Err(TypeError::LiteralOutOfRange {
                value: if value < 0 { format!("-{}", digits) } else { digits },
                ty: ty.to_string(),
                span,
            })
        }
        _ => Ok(()),
    }
}

/// Whether running these statements always ends in a `प्रति`.
fn always_returns(body: &[Statement]) -> bool {
    body.iter().any(|stmt| match stmt {
        Statement::Return { .. } => true,
        Statement::If { then_branch, else_branch: Some(else_branch), .. } => {
            always_returns(then_branch) && always_returns(else_branch)
        }
        // A परीक्ष्य without अन्यथा has a branch for every choice.
        Statement::Match { branches, otherwise, .. } => {
            branches.iter().all(|branch| always_returns(&branch.body)) && otherwise.as_ref().map_or(true, |body| always_returns(body))
        }
        // Only a return or a भङ्ग leaves this loop.
        Statement::While { condition, body, .. } => {
            matches!(condition.kind, ExprKind::BoolLiteral(true)) && !has_break(body)
        }
        _ => false,
    })
}

/// Whether a `भङ्ग` in these statements leaves the loop they are the body of.
fn has_break(body: &[Statement]) -> bool {
    body.iter().any(|stmt| match stmt {
        Statement::Break { .. } => true,
        Statement::If { then_branch, else_branch, .. } => {
            has_break(then_branch) || else_branch.as_ref().is_some_and(|body| has_break(body))
        }
        Statement::Match { branches, otherwise, .. } => {
            branches.iter().any(|branch| has_break(&branch.body)) || otherwise.as_ref().is_some_and(|body| has_break(body))
        }
        _ => false,
    })
}

impl TypeChecker {
    pub fn new() -> Self {
        let mut functions = HashMap::new();
        // Built-in मुद्रय takes arbitrary printable arguments and returns रिक्त
        functions.insert(
            "मुद्रय".to_string(),
            FuncSignature {
                params: Vec::new(),
                return_type: Type::Rikta,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूची_सृज".to_string(),
            FuncSignature {
                params: vec![Type::Purna64, Type::Unknown],
                return_type: Type::SoochiAny,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूची_दैर्घ्यम्".to_string(),
            FuncSignature {
                params: vec![Type::SoochiAny],
                return_type: Type::Purna64,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूची_संयोजय".to_string(),
            FuncSignature {
                params: vec![Type::SoochiAny, Type::Unknown],
                return_type: Type::Rikta,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूत्र_दैर्घ्यम्".to_string(),
            FuncSignature {
                params: vec![Type::Sutra],
                return_type: Type::Purna64,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूत्र_वर्ण".to_string(),
            FuncSignature {
                params: vec![Type::Sutra, Type::Purna64],
                return_type: Type::Sutra,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूत्र_अंश".to_string(),
            FuncSignature {
                params: vec![Type::Sutra, Type::Purna64, Type::Purna64],
                return_type: Type::Sutra,
                span: Span::default(),
            },
        );
        functions.insert(
            "लॉग".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "रेलू".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "महत्तम".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64, Type::Ansha64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "न्यूनतम".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64, Type::Ansha64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "घाताङ्क".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "वर्गमूल".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "पूर्णाङ्क".to_string(),
            FuncSignature {
                params: vec![Type::Ansha64],
                return_type: Type::Purna64,
                span: Span::default(),
            },
        );
        functions.insert(
            "अंशाङ्क".to_string(),
            FuncSignature {
                params: vec![Type::Purna64],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "संचिका_पठ".to_string(),
            FuncSignature {
                params: vec![Type::Sutra],
                return_type: Type::Sutra,
                span: Span::default(),
            },
        );
        functions.insert(
            "संचिका_लेख".to_string(),
            FuncSignature {
                params: vec![Type::Sutra, Type::Sutra],
                return_type: Type::Rikta,
                span: Span::default(),
            },
        );
        functions.insert(
            "संचिका_लिख".to_string(),
            FuncSignature {
                params: vec![Type::Sutra, Type::Sutra],
                return_type: Type::Rikta,
                span: Span::default(),
            },
        );
        functions.insert(
            "संचिका_विद्यते".to_string(),
            FuncSignature {
                params: vec![Type::Sutra],
                return_type: Type::Dvaidha,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूत्र_विभाजय".to_string(),
            FuncSignature {
                params: vec![Type::Sutra, Type::Sutra],
                return_type: Type::Soochi(Box::new(Type::Sutra)),
                span: Span::default(),
            },
        );
        functions.insert(
            "सूची_संयोग".to_string(),
            FuncSignature {
                params: vec![Type::SoochiAny, Type::Sutra],
                return_type: Type::Sutra,
                span: Span::default(),
            },
        );
        functions.insert(
            "संख्या_पाठ".to_string(),
            FuncSignature {
                params: vec![Type::Sutra],
                return_type: Type::Ansha64,
                span: Span::default(),
            },
        );
        functions.insert(
            "सूत्र_रूप".to_string(),
            FuncSignature {
                params: vec![Type::Unknown],
                return_type: Type::Sutra,
                span: Span::default(),
            },
        );
        // Conversions, which check that the value fits
        for ty in [
            Type::Purna8,
            Type::Purna16,
            Type::Purna32,
            Type::Purna64,
            Type::Apu8,
            Type::Apu16,
            Type::Apu32,
            Type::Apu64,
            Type::Ansha32,
            Type::Ansha64,
        ] {
            let signature = FuncSignature {
                params: vec![ty.clone().widened()],
                return_type: ty.clone(),
                span: Span::default(),
            };
            functions.insert(ty.to_string(), signature);
        }

        Self {
            builtins: functions.keys().cloned().collect(),
            functions,
            structs: HashMap::new(),
            enums: HashMap::new(),
            traits: HashSet::new(),
            has_trait: HashSet::new(),
            methods: HashMap::new(),
            scopes: vec![HashMap::new()],
            current_return_type: Type::Rikta,
            types: HashMap::new(),
            refusal: None,
            replaced: HashSet::new(),
        }
    }

    /// Keeps which expression is behind the error that follows. The text of a
    /// meaning cannot use other meanings.
    fn refuse(&mut self, expr: &Expr, sign: Sign, types: Vec<Type>) {
        let is_of_program = sign == Sign::Condition && self.replaced.contains(&expr.span.start);
        if matches!(expr.span.origin, Some(Origin::Meaning(_))) && !is_of_program {
            return;
        }
        let parts = refused_parts(expr, &sign).into_iter().map(|part| part.span).collect();
        self.refusal = Some(Refusal { sign, types, span: expr.span, parts, place: expr });
    }

    /// Checks the program and returns it with its types, for later passes.
    pub fn check(mut self, program: &Program) -> Result<TypedProgram<'_>, TypeError> {
        self.check_program(program)?;
        Ok(TypedProgram {
            program,
            types: self.types,
            functions: self.functions,
            builtins: self.builtins,
            structs: self.structs,
            enums: self.enums,
            traits: self.traits,
            methods: self.methods,
        })
    }

    pub(crate) fn annotated_type(&self, ann: &TypeAnnotation) -> Type {
        annotated_type(ann, &self.enums, &self.traits)
    }

    /// The type an annotation in the program stands for. It must exist.
    fn declared_type(&self, ann: &TypeAnnotation, span: Span) -> Result<Type, TypeError> {
        let ty = self.annotated_type(ann);
        let mut part = &ty;
        while let Type::Reference(inner) | Type::MutReference(inner) | Type::Soochi(inner) = part {
            part = inner;
        }
        match part {
            Type::Struct(name) if !self.structs.contains_key(name) => {
                Err(TypeError::UndefinedType { name: name.clone(), span })
            }
            _ => Ok(ty),
        }
    }

    /// Whether a value of type `actual` may be used where `expected` is needed.
    fn accepts(&self, expected: &Type, actual: &Type) -> bool {
        if expected == actual {
            return true;
        }
        match (expected, actual) {
            (Type::Unknown, other) => other.is_plain(),
            // Whether this value may be changed is not known.
            (Type::MutReference(_), Type::Unknown) => false,
            (_, Type::Unknown) => true,
            (Type::SoochiAny, Type::Soochi(element)) => element.is_plain(),
            (Type::Soochi(_), Type::SoochiAny) => true,
            // e.g. सूची[सूची] where सूची[सूची[पूर्ण६४]] is expected
            (Type::Soochi(a), Type::Soochi(b)) if a.is_list() && b.is_list() => self.accepts(a, b),
            // e.g. चलऋण सूची[पूर्ण६४] where चलऋण सूची is expected
            (Type::Reference(a), Type::Reference(b)) => self.accepts(a, b),
            // What is written through the reference must also fit in the type lent.
            (Type::MutReference(a), Type::MutReference(b)) => match (a.as_ref(), b.as_ref()) {
                (Type::SoochiAny, Type::Soochi(element)) | (Type::Soochi(element), Type::SoochiAny) => element.is_plain(),
                (a, b) => a == b || *b == Type::Unknown || self.has_trait(b, a),
            },
            // The value is borrowed for this use.
            (Type::Reference(a), b) => a.as_ref() == b || self.has_trait(b, a),
            // Only plain values and strings are copied out of a reference.
            (a, Type::Reference(b)) => (a == b.as_ref() && (a.is_copy() || *a == Type::Sutra)) || widens(a, b),
            _ => widens(expected, actual) || self.has_trait(actual, expected),
        }
    }

    /// Whether `wanted` is a trait that `ty` has.
    fn has_trait(&self, ty: &Type, wanted: &Type) -> bool {
        match (ty.name_for_methods(), wanted) {
            (Some(name), Type::Trait(wanted)) if !ty.is_reference() => {
                self.has_trait.contains(&(name.to_string(), wanted.clone()))
            }
            _ => false,
        }
    }

    /// Whether a built-in that only looks at its argument can take it.
    fn builtin_accepts(&self, expected: &Type, actual: &Type) -> bool {
        matches!((expected, actual), (Type::Unknown, _) | (Type::SoochiAny, Type::Soochi(_)))
            || self.accepts(expected, actual)
    }

    pub fn check_program(&mut self, program: &Program) -> Result<(), TypeError> {
        // Pass 1: collect enums, traits and structs, by name first because types may use any of them
        for item in &program.items {
            match item {
                TopLevelItem::Enum(declared) => {
                    let info = EnumInfo { is_plain: declared.is_plain(), choices: Vec::new() };
                    self.enums.insert(declared.name.clone(), info);
                }
                TopLevelItem::Struct(declared) => {
                    let name = declared.name.clone();
                    let info = StructInfo { name: name.clone(), fields: HashMap::new(), field_order: Vec::new(), span: declared.span };
                    self.structs.insert(name, info);
                }
                TopLevelItem::Trait(declared) => {
                    self.traits.insert(declared.name.clone());
                }
                _ => {}
            }
        }
        for item in &program.items {
            if let TopLevelItem::Enum(declared) = item {
                let choices = declared.choices.iter().map(|choice| {
                    let fields = choice.fields.iter().map(|field| Ok((field.name.clone(), self.declared_type(&field.type_ann, field.span)?)));
                    Ok((choice.name.clone(), fields.collect::<Result<_, TypeError>>()?))
                });
                let choices = choices.collect::<Result<_, TypeError>>()?;
                self.enums.get_mut(&declared.name).expect("inserted above").choices = choices;
            }
        }
        for item in &program.items {
            if let TopLevelItem::Struct(s) = item {
                let mut fields = HashMap::new();
                let mut field_order = Vec::new();
                for f in &s.fields {
                    let f_ty = self.declared_type(&f.type_ann, f.span)?;
                    fields.insert(f.name.clone(), f_ty);
                    field_order.push(f.name.clone());
                }
                self.structs.insert(
                    s.name.clone(),
                    StructInfo {
                        name: s.name.clone(),
                        fields,
                        field_order,
                        span: s.span,
                    },
                );
            }
        }

        // Pass 2: collect function and method signatures
        for item in &program.items {
            match item {
                TopLevelItem::Function(func) => {
                    let params = func
                        .params
                        .iter()
                        .map(|p| self.declared_type(&p.type_ann, p.span))
                        .collect::<Result<_, _>>()?;
                    let return_type = self.return_type(func)?;

                    self.functions.insert(
                        func.name.clone(),
                        FuncSignature {
                            params,
                            return_type,
                            span: func.span,
                        },
                    );
                }
                TopLevelItem::Trait(declared) => {
                    for method in &declared.methods {
                        let signature = self.method_signature(&declared.name, &method.declared)?;
                        self.methods.insert((declared.name.clone(), method.declared.name.clone()), signature);
                    }
                }
                TopLevelItem::Impl(imp) => {
                    let name = &imp.target;
                    let is_builtin = BUILTIN_TYPES_WITH_METHODS.contains(&name.as_str());
                    if !is_builtin && !self.structs.contains_key(name) && !self.enums.contains_key(name) {
                        let (name, span) = (name.clone(), imp.span);
                        return Err(if BUILTIN_TYPES.contains(&name.as_str()) {
                            TypeError::NoMethodsForType { name, span }
                        } else {
                            TypeError::UndefinedStruct { name, span }
                        });
                    }
                    for method in imp.all_methods() {
                        let signature = self.method_signature(&imp.target, method)?;
                        let changes_it = method.params.iter().any(|param| {
                            param.name == "स्व" && matches!(param.type_ann, TypeAnnotation::MutReference(_))
                        });
                        if is_builtin && changes_it {
                            let is_own = imp.methods.iter().any(|own| own.name == method.name);
                            let span = if is_own { method.span } else { imp.span };
                            return Err(TypeError::ChangesBuiltin { name: name.clone(), span });
                        }
                        if self.methods.insert((imp.target.clone(), method.name.clone()), signature).is_some() {
                            let span = if imp.methods.iter().any(|own| own.name == method.name) { method.span } else { imp.span };
                            return Err(TypeError::MethodTwice { target: imp.target.clone(), method: method.name.clone(), span });
                        }
                    }
                }
                _ => {}
            }
        }

        for item in &program.items {
            if let TopLevelItem::Impl(imp) = item {
                self.check_trait_of(imp, program)?;
            }
        }

        self.check_constants(program)?;

        // Pass 3: check function bodies, impl methods, and top-level statements
        for item in &program.items {
            match item {
                TopLevelItem::Function(func) => self.check_function(func)?,
                TopLevelItem::Impl(imp) => {
                    for method in &imp.methods {
                        self.check_method(&imp.target, method)?;
                    }
                }
                // What a type inherits is checked here, for any type that has the trait.
                TopLevelItem::Trait(declared) => {
                    for method in declared.methods.iter().filter(|method| method.has_body) {
                        self.check_method(&declared.name, &method.declared)?;
                    }
                }
                TopLevelItem::Struct(_) | TopLevelItem::Enum(_) | TopLevelItem::Constant(_) => {}
                TopLevelItem::Statement(stmt) => self.check_statement(stmt)?,
                TopLevelItem::Comment(_) => {}
            }
        }

        Ok(())
    }

    fn return_type(&self, func: &FunctionDecl) -> Result<Type, TypeError> {
        func.return_type.as_ref().map_or(Ok(Type::Rikta), |ann| self.declared_type(ann, func.span))
    }

    fn method_signature(&self, target: &str, method: &FunctionDecl) -> Result<FuncSignature, TypeError> {
        let self_ty = self.annotated_type(&TypeAnnotation::Simple(target.to_string()));
        let params = method.params.iter().map(|param| match &param.type_ann {
            TypeAnnotation::Reference(_) if param.name == "स्व" => Ok(Type::Reference(Box::new(self_ty.clone()))),
            TypeAnnotation::MutReference(_) if param.name == "स्व" => Ok(Type::MutReference(Box::new(self_ty.clone()))),
            _ if param.name == "स्व" => Ok(self_ty.clone()),
            ann => self.declared_type(ann, param.span),
        });
        Ok(FuncSignature {
            params: params.collect::<Result<_, _>>()?,
            return_type: self.return_type(method)?,
            span: method.span,
        })
    }

    /// Checks that a विधान of a trait gives its type what the trait promises.
    fn check_trait_of(&mut self, imp: &ImplBlock, program: &Program) -> Result<(), TypeError> {
        let Some(of) = &imp.of else { return Ok(()) };
        let (target, span) = (&imp.target, imp.span);
        let target_ty = self.annotated_type(&TypeAnnotation::Simple(target.clone()));
        if holds_references(&target_ty, &self.structs, &self.enums) {
            return Err(TypeError::TraitWithReferences { target: target.clone(), span });
        }
        let declared: &TraitDecl = program
            .items
            .iter()
            .find_map(|item| match item {
                TopLevelItem::Trait(declared) if declared.name == *of => Some(declared),
                _ => None,
            })
            .expect("the parser knows every trait");

        for method in &imp.methods {
            let key = |owner: &String| (owner.clone(), method.name.clone());
            let Some(promised) = self.methods.get(&key(of)) else {
                return Err(TypeError::NotInTrait { method: method.name.clone(), of: of.clone(), span: method.span });
            };
            let (promised, given) = (promise(promised, &method.name, of), promise(&self.methods[&key(target)], &method.name, target));
            if promised != given {
                return Err(TypeError::Mismatch { expected: promised, found: given, span: method.span });
            }
        }
        let missing: Vec<&str> = declared
            .methods
            .iter()
            .filter(|method| !method.has_body && imp.methods.iter().all(|own| own.name != method.declared.name))
            .map(|method| method.declared.name.as_str())
            .collect();
        if !missing.is_empty() {
            return Err(TypeError::MissingMethods { target: target.clone(), of: of.clone(), missing: missing.join(", "), span });
        }
        self.has_trait.insert((target.clone(), of.clone()));
        Ok(())
    }

    /// Gives every constant its type. All of them can be used from the start.
    fn check_constants(&mut self, program: &Program) -> Result<(), TypeError> {
        let constants = program.items.iter().filter_map(|item| match item {
            TopLevelItem::Constant(constant) => Some((constant.name.as_str(), constant)),
            _ => None,
        });
        let constants: HashMap<&str, &ConstantDecl> = constants.collect();
        // Each comes after those it needs.
        for (name, value) in constant_values(program)? {
            let constant = constants[name.as_str()];
            // The calculation skips what तथा and अथवा do not need. Its types must fit too.
            let ty = if value.holds_values() {
                self.type_of_first_value(constant.type_ann.as_ref(), &constant.value, constant.span)?
            } else {
                self.check_expr(&constant.value)?;
                self.constant_type(constant, &value)?
            };
            if ty.is_reference() {
                let found = self.check_expr(&constant.value)?;
                return Err(mismatch(&ty, &found, constant.value.span));
            }
            self.define_var(name, ty, false, constant.span);
        }
        Ok(())
    }

    /// The type of a constant that is a plain value or a string.
    fn constant_type(&self, constant: &ConstantDecl, value: &Value) -> Result<Type, TypeError> {
        let found = match value {
            Value::Integer(_) => Type::Purna64,
            Value::Float(_) => Type::Ansha64,
            Value::String(_) => Type::Sutra,
            Value::Bool(_) => Type::Dvaidha,
            _ => unreachable!("the value holds no others"),
        };
        let Some(ann) = &constant.type_ann else { return Ok(found) };
        let expected = self.declared_type(ann, constant.span)?;
        let span = constant.value.span;
        match value {
            Value::Integer(value) if expected.integer_range().is_some() => {
                require_in_range((*value).into(), &expected, span)?;
            }
            _ if expected == found => {}
            _ => {
                return Err(TypeError::Mismatch { expected: expected.to_string(), found: found.to_string(), span });
            }
        }
        Ok(expected)
    }

    fn check_method(&mut self, target: &str, method: &FunctionDecl) -> Result<(), TypeError> {
        let sig = self
            .methods
            .get(&(target.to_string(), method.name.clone()))
            .unwrap()
            .clone();

        self.enter_scope();
        let prev_ret = self.current_return_type.clone();
        self.current_return_type = sig.return_type.clone();

        for (param, ty) in method.params.iter().zip(sig.params.iter()) {
            let is_mut = matches!(ty, Type::MutReference(_));
            self.define_var(param.name.clone(), ty.clone(), is_mut, param.span);
        }

        for stmt in &method.body {
            self.check_statement(stmt)?;
        }

        self.current_return_type = prev_ret;
        self.exit_scope();
        Self::check_returns(method, &sig.return_type)?;

        Ok(())
    }

    fn enter_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn exit_scope(&mut self) {
        self.scopes.pop();
    }

    fn define_var(&mut self, name: String, ty: Type, is_mut: bool, span: Span) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, VarInfo { ty, is_mut, span });
        }
    }

    fn lookup_var(&self, name: &str) -> Option<&VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info);
            }
        }
        None
    }

    fn check_function(&mut self, func: &FunctionDecl) -> Result<(), TypeError> {
        self.enter_scope();
        let ret_ty = self.return_type(func)?;
        self.current_return_type = ret_ty.clone();

        for param in &func.params {
            let p_ty = self.annotated_type(&param.type_ann);
            let is_mut = matches!(p_ty, Type::MutReference(_));
            self.define_var(param.name.clone(), p_ty, is_mut, param.span);
        }

        for stmt in &func.body {
            self.check_statement(stmt)?;
        }

        self.exit_scope();
        Self::check_returns(func, &ret_ty)
    }

    fn check_returns(func: &FunctionDecl, return_type: &Type) -> Result<(), TypeError> {
        if *return_type == Type::Rikta || always_returns(&func.body) {
            return Ok(());
        }
        Err(TypeError::MissingReturn {
            name: func.name.clone(),
            expected: return_type.to_string(),
            span: func.span,
        })
    }

    /// Checks that the variable or part of a variable named by `place` may be
    /// changed: its variable is विकार्य, or it is reached through a चलऋण.
    fn require_mutable(&mut self, place: &Expr) -> Result<(), TypeError> {
        let immutable = |name: &str| TypeError::CannotMutateImmutable { name: name.to_string(), span: place.span };
        let mut part = place;
        let mut shared = false;
        loop {
            if let ExprKind::Borrow { is_mut, expr: inner } = &part.kind {
                shared |= !is_mut;
                part = inner;
                continue;
            }
            if !shared {
                match self.check_expr(part)? {
                    Type::MutReference(_) => return Ok(()),
                    Type::Reference(_) => shared = true,
                    _ => {}
                }
            }
            match &part.kind {
                ExprKind::FieldAccess { target, .. } | ExprKind::Index { target, .. } => part = target,
                ExprKind::Identifier(name) => {
                    let is_mut = self.lookup_var(name).is_some_and(|info| info.is_mut);
                    return if is_mut && !shared { Ok(()) } else { Err(immutable(name)) };
                }
                _ if shared => return Err(immutable("ऋण")),
                // A value just made by a call or literal belongs to nobody else.
                _ => return Ok(()),
            }
        }
    }

    /// Checks `expr` where a value of type `expected` is needed. An integer
    /// literal takes the expected integer type if its value fits.
    fn check_expr_as(&mut self, expr: &Expr, expected: &Type) -> Result<Type, TypeError> {
        if let (Some(value), Some(_)) = (integer_literal(expr), expected.integer_range()) {
            require_in_range(value, expected, expr.span)?;
            return Ok(expected.clone());
        }
        if let (ExprKind::ArrayLiteral(elements), Type::Soochi(element)) = (&expr.kind, expected) {
            for el in elements {
                self.expect_type(el, element)?;
            }
            self.types.insert(expr, expected.clone());
            return Ok(expected.clone());
        }
        if let (ExprKind::Call { callee, args }, Type::Soochi(element)) = (&expr.kind, expected) {
            if callee == "सूची_सृज" && args.len() == 2 && !holds_references(element, &self.structs, &self.enums) {
                self.expect_type(&args[0], &Type::Purna64)?;
                self.expect_type(&args[1], element)?;
                self.types.insert(expr, expected.clone());
                return Ok(expected.clone());
            }
        }
        self.check_expr(expr)
    }

    /// Checks `expr` and requires a type compatible with `expected`.
    fn expect_type(&mut self, expr: &Expr, expected: &Type) -> Result<Type, TypeError> {
        let found = self.check_expr_as(expr, expected)?;
        if !self.accepts(expected, &found) {
            return Err(mismatch(expected, &found, expr.span));
        }
        Ok(found)
    }

    fn expect_boolean(&mut self, expr: &Expr) -> Result<(), TypeError> {
        let ty = self.check_expr(expr)?;
        match referent(ty.clone()) {
            Type::Dvaidha | Type::Unknown => Ok(()),
            found => {
                self.refuse(expr, Sign::Condition, vec![ty]);
                Err(TypeError::Mismatch {
                    expected: "द्वैध (Boolean)".to_string(),
                    found: found.to_string(),
                    span: expr.span,
                })
            }
        }
    }

    fn expect_index(&mut self, index: &Expr) -> Result<(), TypeError> {
        match self.check_expr(index)? {
            Type::Unknown => Ok(()),
            ty if ty.is_integer() => Ok(()),
            found => Err(TypeError::Mismatch {
                expected: "पूर्ण६४ (Integer index)".to_string(),
                found: found.to_string(),
                span: index.span,
            }),
        }
    }

    /// Checks the first value of a variable or constant against its declared
    /// type, and returns the type that it then has.
    fn type_of_first_value(&mut self, ann: Option<&TypeAnnotation>, init: &Expr, span: Span) -> Result<Type, TypeError> {
        let Some(ann) = ann else { return self.check_expr(init) };
        let expected = self.declared_type(ann, span)?;
        let found = self.check_expr_as(init, &expected)?;
        let known = named_elements(expected, &found);
        if !self.accepts(&known, &found) {
            return Err(mismatch(&known, &found, init.span));
        }
        Ok(known)
    }

    fn check_statement(&mut self, stmt: &Statement) -> Result<(), TypeError> {
        match stmt {
            Statement::VarDecl {
                name,
                is_mut,
                type_ann,
                init,
                span,
            } => {
                let final_ty = self.type_of_first_value(type_ann.as_ref(), init, *span)?;
                self.define_var(name.clone(), final_ty, *is_mut, *span);
                Ok(())
            }
            Statement::Assignment {
                target,
                value,
                span,
            } => {
                let var_info = self
                    .lookup_var(target)
                    .ok_or_else(|| TypeError::UndefinedVar {
                        name: target.clone(),
                        span: *span,
                    })?
                    .clone();

                if !var_info.is_mut {
                    return Err(TypeError::CannotMutateImmutable {
                        name: target.clone(),
                        span: *span,
                    });
                }

                self.expect_type(value, &var_info.ty)?;
                Ok(())
            }
            Statement::FieldAssignment {
                target,
                field,
                value,
                span,
            } => {
                let var_info = self
                    .lookup_var(target)
                    .ok_or_else(|| TypeError::UndefinedVar {
                        name: target.clone(),
                        span: *span,
                    })?
                    .clone();

                if !var_info.is_mut {
                    return Err(TypeError::CannotMutateImmutable {
                        name: target.clone(),
                        span: *span,
                    });
                }

                let struct_name = match &var_info.ty {
                    Type::Struct(name) => name.clone(),
                    Type::MutReference(inner) => match &**inner {
                        Type::Struct(name) => name.clone(),
                        _ => {
                            return Err(TypeError::Mismatch {
                                expected: "संरचना (Struct)".to_string(),
                                found: var_info.ty.to_string(),
                                span: *span,
                            });
                        }
                    },
                    _ => {
                        return Err(TypeError::Mismatch {
                            expected: "संरचना (Struct)".to_string(),
                            found: var_info.ty.to_string(),
                            span: *span,
                        });
                    }
                };

                let s_info = self
                    .structs
                    .get(&struct_name)
                    .ok_or_else(|| TypeError::UndefinedStruct {
                        name: struct_name.clone(),
                        span: *span,
                    })?
                    .clone();

                let expected_field_ty = s_info
                    .fields
                    .get(field)
                    .ok_or_else(|| TypeError::UndefinedField {
                        struct_name: struct_name.clone(),
                        field: field.clone(),
                        span: *span,
                    })?;

                self.expect_type(value, expected_field_ty)?;
                Ok(())
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.expect_boolean(condition)?;

                self.enter_scope();
                for s in then_branch {
                    self.check_statement(s)?;
                }
                self.exit_scope();

                if let Some(else_stmts) = else_branch {
                    self.enter_scope();
                    for s in else_stmts {
                        self.check_statement(s)?;
                    }
                    self.exit_scope();
                }

                Ok(())
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expect_boolean(condition)?;

                self.enter_scope();
                for s in body {
                    self.check_statement(s)?;
                }
                self.exit_scope();

                Ok(())
            }
            Statement::ForEach { name, repeated, body, span } => {
                let item_ty = match repeated {
                    Repeated::List(list) => {
                        let list_ty = self.check_expr(list)?;
                        list_ty.repeated_item().ok_or_else(|| TypeError::Mismatch {
                            expected: "सूची (List)".to_string(),
                            found: list_ty.to_string(),
                            span: list.span,
                        })?
                    }
                    Repeated::Range { start, end } => {
                        self.expect_type(start, &Type::Purna64)?;
                        self.expect_type(end, &Type::Purna64)?;
                        Type::Purna64
                    }
                };

                self.enter_scope();
                self.define_var(name.clone(), item_ty, false, *span);
                for s in body {
                    self.check_statement(s)?;
                }
                self.exit_scope();

                Ok(())
            }
            Statement::Match { value, branches, otherwise, span } => {
                self.check_match(value, branches, otherwise.as_deref(), *span)
            }
            Statement::Break { .. } | Statement::Continue { .. } => Ok(()),
            Statement::Return { value, span } => {
                let val_ty = if let Some(expr) = value {
                    let expected = self.current_return_type.clone();
                    self.check_expr_as(expr, &expected)?
                } else {
                    Type::Rikta
                };

                if !self.accepts(&self.current_return_type, &val_ty) {
                    return Err(mismatch(&self.current_return_type, &val_ty, *span));
                }

                Ok(())
            }
            Statement::IndexAssignment {
                target,
                index,
                value,
                span,
            } => {
                let target_ty = referent(self.check_expr(target)?);
                self.require_mutable(target)?;
                self.expect_index(index)?;
                match target_ty {
                    Type::Soochi(elem_ty) => {
                        self.expect_type(value, &elem_ty)?;
                        Ok(())
                    }
                    Type::SoochiAny | Type::Unknown => {
                        self.expect_type(value, &Type::Unknown)?;
                        Ok(())
                    }
                    other => Err(TypeError::Mismatch {
                        expected: "सूची (List)".to_string(),
                        found: other.to_string(),
                        span: *span,
                    }),
                }
            }
            Statement::Expr(expr) => {
                self.check_expr(expr)?;
                Ok(())
            }
        }
    }

    fn check_match(
        &mut self,
        value: &Expr,
        branches: &[Branch],
        otherwise: Option<&[Statement]>,
        span: Span,
    ) -> Result<(), TypeError> {
        let Type::Enum { name: enum_name, .. } = referent(self.check_expr(value)?) else {
            return Err(TypeError::Mismatch {
                expected: "विकल्प-मानम् (Choice of an enum)".to_string(),
                found: self.check_expr(value)?.to_string(),
                span: value.span,
            });
        };
        for branch in branches {
            let fields = self.fields_of_choice(&enum_name, &branch.choice, branch.span)?;
            if !branch.names.is_empty() && branch.names.len() != fields.len() {
                return Err(TypeError::ArgCountMismatch {
                    expected: fields.len(),
                    found: branch.names.len(),
                    span: branch.span,
                });
            }
            self.enter_scope();
            for (name, (_, ty)) in branch.names.iter().zip(&fields) {
                self.define_var(name.clone(), ty.lent(), false, branch.span);
            }
            for stmt in &branch.body {
                self.check_statement(stmt)?;
            }
            self.exit_scope();
        }

        if let Some(otherwise) = otherwise {
            self.enter_scope();
            for stmt in otherwise {
                self.check_statement(stmt)?;
            }
            self.exit_scope();
            return Ok(());
        }
        let choices = self.enums[&enum_name].choices.iter().map(|(name, _)| name.as_str());
        let missing: Vec<&str> = choices.filter(|name| branches.iter().all(|branch| branch.choice != *name)).collect();
        if missing.is_empty() {
            return Ok(());
        }
        Err(TypeError::MissingBranch { missing: missing.join(", "), enum_name, span })
    }

    fn fields_of_choice(&self, enum_name: &str, choice: &str, span: Span) -> Result<Vec<(String, Type)>, TypeError> {
        choice_fields(&self.enums, enum_name, choice).map(<[_]>::to_vec).ok_or_else(|| TypeError::UndefinedChoice {
            enum_name: enum_name.to_string(),
            choice: choice.to_string(),
            span,
        })
    }

    pub fn check_expr(&mut self, expr: &Expr) -> Result<Type, TypeError> {
        let ty = self.find_type(expr)?;
        self.types.insert(expr, ty.clone());
        Ok(ty)
    }

    fn find_type(&mut self, expr: &Expr) -> Result<Type, TypeError> {
        match &expr.kind {
            ExprKind::DevanagariInteger(_, _) => Ok(Type::Purna64),
            ExprKind::DevanagariFloat(_, _) => Ok(Type::Ansha64),
            ExprKind::StringLiteral(_) => Ok(Type::Sutra),
            ExprKind::BoolLiteral(_) => Ok(Type::Dvaidha),
            ExprKind::ArrayLiteral(elements) => {
                if elements.is_empty() {
                    Ok(Type::SoochiAny)
                } else {
                    let first_ty = self.check_expr(&elements[0])?;
                    for el in &elements[1..] {
                        let el_ty = self.check_expr(el)?;
                        if !self.accepts(&first_ty, &el_ty) {
                            return Err(mismatch(&first_ty, &el_ty, el.span));
                        }
                    }
                    Ok(Type::Soochi(Box::new(first_ty)))
                }
            }
            ExprKind::Index { target, index } => {
                let target_ty = referent(self.check_expr(target)?);
                self.expect_index(index)?;
                match target_ty {
                    Type::Soochi(elem_ty) => Ok(*elem_ty),
                    Type::SoochiAny => Ok(Type::Unknown),
                    Type::Sutra => Ok(Type::Sutra),
                    other => Err(TypeError::Mismatch {
                        expected: "सूची वा सूत्र (List or String)".to_string(),
                        found: other.to_string(),
                        span: target.span,
                    }),
                }
            }
            ExprKind::Identifier(name) => {
                let info = self
                    .lookup_var(name)
                    .ok_or_else(|| TypeError::UndefinedVar {
                        name: name.clone(),
                        span: expr.span,
                    })?;
                Ok(info.ty.clone())
            }
            ExprKind::Unary { op, expr: inner } => {
                if *op == UnaryOp::Not {
                    self.expect_boolean(inner)?;
                    return Ok(Type::Dvaidha);
                }
                let inner_ty = self.check_expr(inner)?;
                match op {
                    UnaryOp::Neg => {
                        let wide = inner_ty.clone().widened();
                        if wide == Type::Purna64 || wide == Type::Ansha64 {
                            Ok(wide)
                        } else {
                            Err(TypeError::Mismatch {
                                expected: "संख्या (Number)".to_string(),
                                found: inner_ty.to_string(),
                                span: expr.span,
                            })
                        }
                    }
                    UnaryOp::Not => unreachable!("handled above"),
                }
            }
            ExprKind::Borrow { is_mut, expr: inner } => {
                let inner_ty = self.check_expr(inner)?;
                if *is_mut {
                    self.require_mutable(inner)?;
                }
                Ok(Type::borrowed(inner_ty, *is_mut))
            }
            ExprKind::Binary { left, op: BinaryOp::And | BinaryOp::Or, right } => {
                self.expect_boolean(left)?;
                self.expect_boolean(right)?;
                Ok(Type::Dvaidha)
            }
            ExprKind::Binary { left, op, right } => {
                let mut l_ty = self.check_expr(left)?;
                let mut r_ty = self.check_expr(right)?;
                let is_comparison = !matches!(
                    op,
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod
                );
                // A literal may be compared with a value of any integer type.
                if is_comparison && integer_literal(right).is_some() {
                    r_ty = self.check_expr_as(right, &l_ty)?;
                } else if is_comparison && integer_literal(left).is_some() {
                    l_ty = self.check_expr_as(left, &r_ty)?;
                }

                let (l_wide, r_wide) = (l_ty.clone().widened(), r_ty.clone().widened());
                let same_numbers = l_wide == r_wide && (l_wide == Type::Purna64 || l_wide == Type::Ansha64);
                match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                        if same_numbers || l_ty == Type::Unknown || r_ty == Type::Unknown {
                            Ok(if l_ty != Type::Unknown { l_wide } else { r_wide })
                        } else if *op == BinaryOp::Add && (l_ty == Type::Sutra || r_ty == Type::Sutra) {
                            Ok(Type::Sutra)
                        } else {
                            self.refuse(expr, Sign::Operator(*op), vec![l_ty.clone(), r_ty.clone()]);
                            Err(TypeError::Mismatch {
                                expected: format!("समाना संख्या (Compatible numbers), किन्तु '{}' एवं '{}'", l_ty, r_ty),
                                found: format!("{} {:?}", l_ty, op),
                                span: expr.span,
                            })
                        }
                    }
                    BinaryOp::Equal | BinaryOp::NotEqual => {
                        let (l, r) = (referent(l_ty.clone()).widened(), referent(r_ty.clone()).widened());
                        let has_values = |ty: &Type| matches!(ty, Type::Enum { is_plain: false, .. } | Type::Trait(_));
                        if !has_values(&l) && !has_values(&r) && (self.accepts(&l, &r) || self.accepts(&r, &l)) {
                            Ok(Type::Dvaidha)
                        } else {
                            self.refuse(expr, Sign::Operator(*op), vec![l_ty.clone(), r_ty.clone()]);
                            Err(TypeError::Mismatch {
                                expected: format!("समानप्रकारौ (Matching types), किन्तु '{}' एवं '{}'", l_ty, r_ty),
                                found: format!("{} == {}", l_ty, r_ty),
                                span: expr.span,
                            })
                        }
                    }
                    BinaryOp::Less | BinaryOp::LessEq | BinaryOp::Greater | BinaryOp::GreaterEq => {
                        if same_numbers || l_ty == Type::Unknown || r_ty == Type::Unknown {
                            Ok(Type::Dvaidha)
                        } else {
                            self.refuse(expr, Sign::Operator(*op), vec![l_ty.clone(), r_ty.clone()]);
                            Err(TypeError::Mismatch {
                                expected: "तुलनीया संख्या (Comparable numbers)".to_string(),
                                found: format!("{} एवं {}", l_ty, r_ty),
                                span: expr.span,
                            })
                        }
                    }
                    BinaryOp::And | BinaryOp::Or => unreachable!("handled above"),
                }
            }
            ExprKind::Call { callee, args } => {
                if callee == "मुद्रय" {
                    // मुद्रय accepts any arguments
                    for arg in args {
                        self.check_expr(arg)?;
                    }
                    return Ok(Type::Rikta);
                }

                let sig = self
                    .functions
                    .get(callee)
                    .ok_or_else(|| TypeError::UndefinedFunc {
                        name: callee.clone(),
                        span: expr.span,
                    })?
                    .clone();

                if sig.params.len() != args.len() {
                    return Err(TypeError::ArgCountMismatch {
                        expected: sig.params.len(),
                        found: args.len(),
                        span: expr.span,
                    });
                }

                let mut first_item = None;
                if callee == "सूची_संयोजय" {
                    self.require_mutable(&args[0])?;
                    let element = match referent(self.check_expr(&args[0])?) {
                        Type::Soochi(element) => *element,
                        _ => Type::Unknown,
                    };
                    self.expect_type(&args[1], &element)?;
                } else if callee == "सूची_सृज" {
                    let item = self.check_expr(&args[1])?;
                    if holds_references(&item, &self.structs, &self.enums) {
                        return Err(mismatch(&Type::Unknown, &item, args[1].span));
                    }
                    first_item = Some(item);
                }

                let is_builtin = self.builtins.contains(callee);
                // The conversions are the only built-ins that return a smaller type.
                if let (true, Some(value)) = (is_builtin && sig.return_type.is_integer(), args.first().and_then(integer_literal)) {
                    require_in_range(value, &sig.return_type, expr.span)?;
                }
                for (param_ty, arg_expr) in sig.params.iter().zip(args.iter()) {
                    let arg_ty = self.check_expr_as(arg_expr, param_ty)?;
                    let accepted = if is_builtin {
                        self.builtin_accepts(param_ty, &referent(arg_ty.clone()))
                    } else {
                        self.accepts(param_ty, &arg_ty)
                    };
                    if !accepted {
                        return Err(mismatch(param_ty, &arg_ty, arg_expr.span));
                    }
                }

                Ok(match first_item {
                    Some(item) if !item.is_plain() => Type::Soochi(Box::new(item)),
                    _ => sig.return_type,
                })
            }
            ExprKind::FieldAccess { target, field } => {
                let target_ty = self.check_expr(target)?;
                let struct_name = match &target_ty {
                    Type::Struct(name) => name.clone(),
                    Type::Reference(inner) | Type::MutReference(inner) => match &**inner {
                        Type::Struct(name) => name.clone(),
                        _ => {
                            return Err(TypeError::Mismatch {
                                expected: "संरचना (Struct)".to_string(),
                                found: target_ty.to_string(),
                                span: expr.span,
                            });
                        }
                    },
                    _ => {
                        return Err(TypeError::Mismatch {
                            expected: "संरचना (Struct)".to_string(),
                            found: target_ty.to_string(),
                            span: expr.span,
                        });
                    }
                };

                let s_info = self
                    .structs
                    .get(&struct_name)
                    .ok_or_else(|| TypeError::UndefinedStruct {
                        name: struct_name.clone(),
                        span: expr.span,
                    })?;

                let field_ty = s_info
                    .fields
                    .get(field)
                    .ok_or_else(|| TypeError::UndefinedField {
                        struct_name: struct_name.clone(),
                        field: field.clone(),
                        span: expr.span,
                    })?;

                Ok(field_ty.clone())
            }
            ExprKind::MethodCall {
                target,
                method,
                args,
            } => {
                let target_ty = self.check_expr(target)?;
                let Some(struct_name) = target_ty.name_for_methods().map(str::to_string) else {
                    let error = TypeError::Mismatch {
                        expected: "संरचना (Struct)".to_string(),
                        found: target_ty.to_string(),
                        span: expr.span,
                    };
                    let mut types = vec![target_ty];
                    for arg in args {
                        types.push(self.check_expr(arg)?);
                    }
                    self.refuse(expr, Sign::Method(method.clone()), types);
                    return Err(error);
                };

                let sig = self
                    .methods
                    .get(&(struct_name.clone(), method.clone()))
                    .ok_or_else(|| TypeError::UndefinedMethod {
                        struct_name: struct_name.clone(),
                        method: method.clone(),
                        span: expr.span,
                    })?
                    .clone();

                // Method params include 'self' as param 0
                if sig.params.is_empty() {
                    return Err(TypeError::ArgCountMismatch {
                        expected: 1,
                        found: 0,
                        span: expr.span,
                    });
                }

                let self_param_ty = &sig.params[0];
                if let Type::MutReference(_) = self_param_ty {
                    self.require_mutable(target)?;
                }

                // Check remaining args against params[1..]
                let method_args_expected = sig.params.len() - 1;
                if method_args_expected != args.len() {
                    return Err(TypeError::ArgCountMismatch {
                        expected: method_args_expected,
                        found: args.len(),
                        span: expr.span,
                    });
                }

                for (param_ty, arg_expr) in sig.params[1..].iter().zip(args.iter()) {
                    let arg_ty = self.check_expr_as(arg_expr, param_ty)?;
                    if !self.accepts(param_ty, &arg_ty) {
                        return Err(mismatch(param_ty, &arg_ty, arg_expr.span));
                    }
                }

                Ok(sig.return_type)
            }
            ExprKind::Choice { enum_name, choice, fields } => {
                let declared = self.fields_of_choice(enum_name, choice, expr.span)?;
                let full_name = format!("{}.{}", enum_name, choice);
                for (name, value) in fields {
                    let Some((_, ty)) = declared.iter().find(|(field, _)| field == name) else {
                        return Err(TypeError::UndefinedField {
                            struct_name: full_name,
                            field: name.clone(),
                            span: value.span,
                        });
                    };
                    self.expect_type(value, ty)?;
                }
                if let Some((missing, _)) = declared.iter().find(|(field, _)| fields.iter().all(|(name, _)| name != field)) {
                    return Err(TypeError::MissingStructField {
                        struct_name: full_name,
                        field: missing.clone(),
                        span: expr.span,
                    });
                }
                Ok(self.annotated_type(&TypeAnnotation::Simple(enum_name.clone())))
            }
            ExprKind::StructInit { name, fields } => {
                let s_info = self
                    .structs
                    .get(name)
                    .ok_or_else(|| TypeError::UndefinedStruct {
                        name: name.clone(),
                        span: expr.span,
                    })?
                    .clone();

                let mut provided_fields = HashMap::new();
                for (f_name, f_expr) in fields {
                    let expected_ty = s_info
                        .fields
                        .get(f_name)
                        .ok_or_else(|| TypeError::UndefinedField {
                            struct_name: name.clone(),
                            field: f_name.clone(),
                            span: f_expr.span,
                        })?;

                    let f_ty = self.expect_type(f_expr, expected_ty)?;
                    provided_fields.insert(f_name.clone(), f_ty);
                }

                for expected_f in &s_info.field_order {
                    if !provided_fields.contains_key(expected_f) {
                        return Err(TypeError::MissingStructField {
                            struct_name: name.clone(),
                            field: expected_f.clone(),
                            span: expr.span,
                        });
                    }
                }

                Ok(Type::Struct(name.clone()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankode_core::{BUILTIN_FUNCTIONS, BUILTIN_TYPES};
    use sankode_lexer::Lexer;
    use sankode_parser::Parser;

    #[test]
    fn test_valid_types() {
        let code = r#"
क्रिया फिबोनाची(संख्या: पूर्ण६४) -> पूर्ण६४
    यदि संख्या <= १
        प्रति संख्या।
    इति
    प्रति फिबोनाची(संख्या - १) + फिबोनाची(संख्या - २)।
इति

क्रिया मुख्य() -> रिक्त
    मान परिणाम: पूर्ण६४ = फिबोनाची(१०)।
    मुद्रय("परिणाम = ", परिणाम)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut checker = TypeChecker::new();
        assert!(checker.check_program(&program).is_ok());
    }

    #[test]
    fn test_type_mismatch_detected() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान क: पूर्ण६४ = "सङ्केतः"।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut checker = TypeChecker::new();
        let err = checker.check_program(&program).unwrap_err();
        match err {
            TypeError::Mismatch { expected, found, .. } => {
                assert_eq!(expected, "पूर्ण६४");
                assert_eq!(found, "सूत्र");
            }
            _ => panic!("Expected TypeMismatch error"),
        }
    }

    #[test]
    fn test_cannot_mutate_immutable() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान क = १०।
    क = २०।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut checker = TypeChecker::new();
        let err = checker.check_program(&program).unwrap_err();
        match err {
            TypeError::CannotMutateImmutable { name, .. } => {
                assert_eq!(name, "क");
            }
            _ => panic!("Expected CannotMutateImmutable error"),
        }
    }

    #[test]
    fn test_struct_typecheck() {
        let code = r#"
संरचना बिन्दु
    क्ष: अंश६४।
    य: अंश६४।
इति

विधान बिन्दु
    क्रिया दूरता(स्व) -> अंश६४
        प्रति स्व.क्ष + स्व.य।
    इति

    क्रिया स्थानान्तरय(चलऋण स्व, अक्ष: अंश६४, अय: अंश६४) -> रिक्त
        स्व.क्ष = स्व.क्ष + अक्ष।
        स्व.य = स्व.य + अय।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान विकार्य ब = बिन्दु(क्ष: ३.०, य: ४.०)।
    मान द: अंश६४ = ब.दूरता()।
    ब.स्थानान्तरय(१.०, २.०)।
    ब.क्ष = ५.०।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut checker = TypeChecker::new();
        assert!(checker.check_program(&program).is_ok());
    }

    #[test]
    fn test_array_and_indexing_typecheck() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान विकार्य सारणी = [१०, २०, ३०]।
    मान प्रथम: पूर्ण६४ = सारणी[०]।
    सारणी[१] = ५०।
    मान आकार: पूर्ण६४ = सूची_दैर्घ्यम्(सारणी)।
    सूची_संयोजय(सारणी, १००)।
    मान नूतना: सूची = सूची_सृज(१०, ०)।
    मान वाक्य: सूत्र = "नमस्ते"।
    मान दैर्घ्य: पूर्ण६४ = सूत्र_दैर्घ्यम्(वाक्य)।
    मान वर्णः: सूत्र = सूत्र_वर्ण(वाक्य, ०)।
    मान घा: अंश६४ = घाताङ्क(१.०)।
    मान लॉ: अंश६४ = लॉग(२.०)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut checker = TypeChecker::new();
        assert!(checker.check_program(&program).is_ok());
    }

    #[test]
    fn test_file_io_and_string_utils_typecheck() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    संचिका_लेख("परीक्षण.पाठ", "नमस्ते जगत्")।
    मान अस्ति: द्वैध = संचिका_विद्यते("परीक्षण.पाठ")।
    मान पाठ: सूत्र = संचिका_पठ("परीक्षण.पाठ")।
    मान भागाः: सूची = सूत्र_विभाजय(पाठ, " ")।
    मान संयुक्तम्: सूत्र = सूची_संयोग(भागाः, "-")।
    मान संख्या: अंश६४ = संख्या_पाठ("१२.३४")।
    मान सं_सूत्र: सूत्र = सूत्र_रूप(संख्या)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut checker = TypeChecker::new();
        assert!(checker.check_program(&program).is_ok());
    }

    #[test]
    fn test_relu_typecheck() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान ऋ = ०.० - ३.०।
    मान रे: अंश६४ = रेलू(ऋ)।
    मान म: अंश६४ = महत्तम(रे, ५.०)।
    मान न: अंश६४ = न्यूनतम(रे, ५.०)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut tc = TypeChecker::new();
        assert!(tc.check_program(&program).is_ok());
    }

    /// Modules rely on these lists to tell built-in names from their own.
    #[test]
    fn the_lists_of_built_in_names_are_complete() {
        assert_eq!(TypeChecker::new().builtins, BUILTIN_FUNCTIONS.iter().map(|name| name.to_string()).collect());
        for name in BUILTIN_TYPES {
            let ty = Type::from_annotation(&TypeAnnotation::Simple(name.to_string()));
            assert!(!matches!(ty, Type::Struct(_)), "{}", name);
        }
    }
}
