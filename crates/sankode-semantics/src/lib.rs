pub mod typecheck;
pub mod types;

pub use typecheck::{FuncSignature, TypeChecker, TypeError, TypedProgram, VarInfo};
pub use types::Type;
