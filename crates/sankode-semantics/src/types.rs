use sankode_core::{integer_range, TypeAnnotation};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Purna8,
    Purna16,
    Purna32,
    Purna64,
    Apu8,
    Apu16,
    Apu32,
    Apu64,
    Ansha32,
    Ansha64,
    Dvaidha,
    Varna,
    Sutra, // Owned heap string: Move semantics (non-Copy)!
    Rikta,
    Struct(String),
    /// If no choice has values (`is_plain`), it is copied and compared like a number.
    Enum { name: String, is_plain: bool },
    /// A value of any type that has this trait. It never contains a reference.
    Trait(String),
    Reference(Box<Type>),
    MutReference(Box<Type>),
    Soochi(Box<Type>),
    SoochiAny,
    Unknown,
}

impl Type {
    /// Returns true if this type satisfies Copy semantics (like Rust primitive scalars)
    pub fn is_copy(&self) -> bool {
        match self {
            Type::Purna8
            | Type::Purna16
            | Type::Purna32
            | Type::Purna64
            | Type::Apu8
            | Type::Apu16
            | Type::Apu32
            | Type::Apu64
            | Type::Ansha32
            | Type::Ansha64
            | Type::Dvaidha
            | Type::Varna
            | Type::Rikta
            | Type::Enum { is_plain: true, .. }
            | Type::Reference(_) => true,
            // Sutra, Struct, other enums, MutReference, and Soochi are non-Copy (affine move semantics)
            Type::Sutra
            | Type::Struct(_)
            | Type::Trait(_)
            | Type::Enum { is_plain: false, .. }
            | Type::MutReference(_)
            | Type::Soochi(_)
            | Type::SoochiAny
            | Type::Unknown => false,
        }
    }

    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            Type::Purna8
                | Type::Purna16
                | Type::Purna32
                | Type::Purna64
                | Type::Apu8
                | Type::Apu16
                | Type::Apu32
                | Type::Apu64
        )
    }

    /// The smallest and largest value of an integer type, or `None` for other types.
    pub fn integer_range(&self) -> Option<(i128, i128)> {
        if !self.is_integer() {
            return None;
        }
        integer_range(&self.to_string()).map(|(low, high)| (low.into(), high.into()))
    }

    /// The type that calculations with a value of this type have. The smaller
    /// number types are for storing values.
    pub fn widened(self) -> Type {
        match self {
            Type::Ansha32 => Type::Ansha64,
            ty if ty.is_integer() => Type::Purna64,
            ty => ty,
        }
    }

    /// The type for calculations with what this type holds or points to. Meanings are
    /// given to such types.
    pub fn value(&self) -> Type {
        match self {
            Type::Reference(inner) | Type::MutReference(inner) => inner.value(),
            other => other.clone().widened(),
        }
    }

    /// The type of `ऋण` or `चलऋण` applied to a value of type `inner`. There is no
    /// reference to a reference: borrowing one gives a reference to its value.
    pub fn borrowed(inner: Type, is_mut: bool) -> Self {
        match inner {
            Type::Reference(value) => Type::Reference(value),
            Type::MutReference(value) if is_mut => Type::MutReference(value),
            Type::MutReference(value) => Type::Reference(value),
            value if is_mut => Type::MutReference(Box::new(value)),
            value => Type::Reference(Box::new(value)),
        }
    }

    /// The type of the variable of a प्रत्येक that goes through this type, or
    /// `None` if it cannot.
    pub fn repeated_item(&self) -> Option<Type> {
        match self {
            Type::Reference(inner) | Type::MutReference(inner) => inner.repeated_item(),
            Type::Soochi(item) => Some(item.lent()),
            Type::SoochiAny | Type::Unknown => Some(Type::Unknown),
            _ => None,
        }
    }

    /// The type of the variable that a प्रत्येक or a परीक्ष्य gives to a part of this
    /// type. Numbers, references and strings are copied. The list or the choice
    /// stays the owner of anything else, and lends it.
    pub fn lent(&self) -> Type {
        if self.is_copy() || *self == Type::Sutra {
            self.clone()
        } else {
            Type::borrowed(self.clone(), false)
        }
    }

    /// The name under which the methods of this type are given, also behind a
    /// reference. A small number has those of पूर्ण६४ or अंश६४.
    pub fn name_for_methods(&self) -> Option<&str> {
        match self {
            Type::Struct(name) | Type::Enum { name, .. } | Type::Trait(name) => Some(name),
            Type::Reference(inner) | Type::MutReference(inner) => inner.name_for_methods(),
            ty if ty.is_integer() => Some("पूर्ण६४"),
            Type::Ansha32 | Type::Ansha64 => Some("अंश६४"),
            Type::Sutra => Some("सूत्र"),
            Type::Dvaidha => Some("द्वैध"),
            _ => None,
        }
    }

    /// Whether this is a number, a boolean, a choice without values or a string.
    /// Only these can be in a list whose element type is not named.
    pub fn is_plain(&self) -> bool {
        (self.is_copy() && !self.is_reference()) || matches!(self, Type::Sutra | Type::Unknown)
    }

    pub fn is_list(&self) -> bool {
        matches!(self, Type::Soochi(_) | Type::SoochiAny)
    }

    pub fn is_reference(&self) -> bool {
        matches!(self, Type::Reference(_) | Type::MutReference(_))
    }

    pub fn from_annotation(ann: &TypeAnnotation) -> Self {
        match ann {
            TypeAnnotation::Simple(name) => match name.as_str() {
                "पूर्ण८" => Type::Purna8,
                "पूर्ण१६" => Type::Purna16,
                "पूर्ण३२" => Type::Purna32,
                "पूर्ण६४" | "पूर्ण" => Type::Purna64,
                "अपू८" => Type::Apu8,
                "अपू१६" => Type::Apu16,
                "अपू३२" => Type::Apu32,
                "अपू६४" => Type::Apu64,
                "अंश३२" => Type::Ansha32,
                "अंश६४" | "अंश" => Type::Ansha64,
                "द्वैध" => Type::Dvaidha,
                "वर्ण" => Type::Varna,
                "सूत्र" => Type::Sutra,
                "रिक्त" => Type::Rikta,
                "सूची" => Type::SoochiAny,
                other => Type::Struct(other.to_string()),
            },
            TypeAnnotation::List(inner) => {
                Type::Soochi(Box::new(Self::from_annotation(inner)))
            }
            TypeAnnotation::Reference(inner) => {
                Type::borrowed(Self::from_annotation(inner), false)
            }
            TypeAnnotation::MutReference(inner) => {
                Type::borrowed(Self::from_annotation(inner), true)
            }
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Purna8 => write!(f, "पूर्ण८"),
            Type::Purna16 => write!(f, "पूर्ण१६"),
            Type::Purna32 => write!(f, "पूर्ण३२"),
            Type::Purna64 => write!(f, "पूर्ण६४"),
            Type::Apu8 => write!(f, "अपू८"),
            Type::Apu16 => write!(f, "अपू१६"),
            Type::Apu32 => write!(f, "अपू३२"),
            Type::Apu64 => write!(f, "अपू६४"),
            Type::Ansha32 => write!(f, "अंश३२"),
            Type::Ansha64 => write!(f, "अंश६४"),
            Type::Dvaidha => write!(f, "द्वैध"),
            Type::Varna => write!(f, "वर्ण"),
            Type::Sutra => write!(f, "सूत्र"),
            Type::Rikta => write!(f, "रिक्त"),
            Type::Struct(name) | Type::Enum { name, .. } | Type::Trait(name) => write!(f, "{}", name),
            Type::Reference(inner) => write!(f, "ऋण {}", inner),
            Type::MutReference(inner) => write!(f, "चलऋण {}", inner),
            Type::Soochi(inner) => write!(f, "सूची[{}]", inner),
            Type::SoochiAny => write!(f, "सूची"),
            Type::Unknown => write!(f, "अज्ञात"),
        }
    }
}
