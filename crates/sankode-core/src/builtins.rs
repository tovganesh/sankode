//! Names that every program can use without declaring them.

/// They come before functions of the same name.
pub const BUILTIN_FUNCTIONS: [&str; 33] = [
    "अंशाङ्क",
    "घाताङ्क",
    "न्यूनतम",
    "पूर्णाङ्क",
    "महत्तम",
    "मुद्रय",
    "रेलू",
    "लॉग",
    "वर्गमूल",
    "संख्या_पाठ",
    "संचिका_पठ",
    "संचिका_लिख",
    "संचिका_लेख",
    "संचिका_विद्यते",
    "सूची_दैर्घ्यम्",
    "सूची_संयोग",
    "सूची_संयोजय",
    "सूची_सृज",
    "सूत्र_अंश",
    "सूत्र_दैर्घ्यम्",
    "सूत्र_रूप",
    "सूत्र_वर्ण",
    "सूत्र_विभाजय",
    // Conversions have the names of the types.
    "पूर्ण८",
    "पूर्ण१६",
    "पूर्ण३२",
    "पूर्ण६४",
    "अपू८",
    "अपू१६",
    "अपू३२",
    "अपू६४",
    "अंश३२",
    "अंश६४",
];

/// The smallest and largest value of the integer type `name`, or `None` for other
/// types. Integers are stored in 64 signed bits, which also caps अपू६४.
pub fn integer_range(name: &str) -> Option<(i64, i64)> {
    Some(match name {
        "पूर्ण८" => (i8::MIN.into(), i8::MAX.into()),
        "पूर्ण१६" => (i16::MIN.into(), i16::MAX.into()),
        "पूर्ण३२" => (i32::MIN.into(), i32::MAX.into()),
        "पूर्ण६४" => (i64::MIN, i64::MAX),
        "अपू८" => (0, u8::MAX.into()),
        "अपू१६" => (0, u16::MAX.into()),
        "अपू३२" => (0, u32::MAX.into()),
        "अपू६४" => (0, i64::MAX),
        _ => return None,
    })
}

/// The built-in types that can have methods. Smaller numbers use those of
/// पूर्ण६४ and अंश६४, because values do not record their size.
pub const BUILTIN_TYPES_WITH_METHODS: [&str; 4] = ["पूर्ण६४", "अंश६४", "सूत्र", "द्वैध"];

pub const BUILTIN_TYPES: [&str; 17] = [
    "पूर्ण८",
    "पूर्ण१६",
    "पूर्ण३२",
    "पूर्ण६४",
    "पूर्ण",
    "अपू८",
    "अपू१६",
    "अपू३२",
    "अपू६४",
    "अंश३२",
    "अंश६४",
    "अंश",
    "द्वैध",
    "वर्ण",
    "सूत्र",
    "रिक्त",
    "सूची",
];
