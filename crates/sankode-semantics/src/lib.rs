pub mod meanings;
pub mod typecheck;
pub mod types;

pub use meanings::{give_meanings, Stopped};
pub use typecheck::{FuncSignature, Refusal, TypeChecker, TypeError, TypedProgram, VarInfo};
pub use types::Type;
