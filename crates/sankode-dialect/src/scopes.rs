//! Finds the declaration of every variable in a file.

use sankode_core::{Token, TokenKind};
use sankode_modules::SourceFile;
use sankode_parser::{names_in, Role};
use std::collections::HashMap;

pub struct Scopes {
    pub roles: Vec<Role>,
    /// For each token that names a variable, the token that declares it.
    pub declared_at: Vec<Option<usize>>,
    /// Declarations like मान x = x + १।, where one name stands for two variables.
    pub unclear: Vec<usize>,
}

pub fn name_of(token: &Token) -> Option<&str> {
    match &token.kind {
        TokenKind::Identifier(name) => Some(name),
        _ => None,
    }
}

impl Scopes {
    pub fn of(file: &SourceFile) -> Scopes {
        let tokens = &file.tokens;
        let roles = names_in(tokens);
        let statements = &file.records.statements;
        // Where the first statement in a statement begins, or else its end.
        let mut headers: HashMap<usize, usize> = statements.iter().map(|stmt| (stmt.tokens.start, stmt.tokens.end)).collect();
        for stmt in statements {
            if let Some(parent) = stmt.parent {
                let end = headers.get_mut(&statements[parent].tokens.start).expect("every statement is in the map");
                *end = (*end).min(stmt.tokens.start);
            }
        }
        let blocks: Vec<usize> = statements
            .iter()
            .filter(|stmt| stmt.is_use && tokens[stmt.tokens.end - 1].kind == TokenKind::Iti)
            .map(|stmt| stmt.tokens.start)
            .collect();

        let mut declared_at = vec![None; tokens.len()];
        let mut unclear = Vec::new();
        let mut scopes: Vec<HashMap<&str, usize>> = vec![HashMap::new()];
        for (i, token) in tokens.iter().enumerate() {
            match &token.kind {
                TokenKind::Kriya => {
                    let (params, has_body) = signature(tokens, i);
                    if has_body {
                        scopes.push(params.into_iter().filter_map(|at| name_of(&tokens[at]).map(|name| (name, at))).collect());
                    }
                }
                TokenKind::Vidhana | TokenKind::Guna | TokenKind::Samracana | TokenKind::Vikalpa => scopes.push(HashMap::new()),
                TokenKind::Yadi | TokenKind::Yavat | TokenKind::Pratyeka | TokenKind::Pariksya => scopes.push(HashMap::new()),
                TokenKind::Anyatha | TokenKind::AnyathaYadi => scopes.last_mut().expect("the file has a scope").clear(),
                TokenKind::Iti if scopes.len() > 1 => {
                    scopes.pop();
                }
                TokenKind::Identifier(name) => {
                    if blocks.contains(&i) {
                        scopes.push(HashMap::new());
                    }
                    let is_branch = roles[i] == Role::Other && matches!(tokens[i + 1].kind, TokenKind::Identifier(_)) && name == "यदा";
                    if is_branch {
                        scopes.last_mut().expect("the file has a scope").clear();
                    }
                    if roles[i] == Role::Declared {
                        scopes.last_mut().expect("the file has a scope").insert(name, i);
                        let start = if i > 0 && tokens[i - 1].kind == TokenKind::Vikarya { i - 2 } else { i.saturating_sub(1) };
                        if let Some(end) = headers.get(&start) {
                            if (i + 1..*end).any(|at| roles[at] == Role::Variable && name_of(&tokens[at]) == Some(name)) {
                                unclear.push(i);
                            }
                        }
                    }
                    if roles[i] != Role::Other {
                        declared_at[i] = scopes.iter().rev().find_map(|scope| scope.get(name.as_str()).copied());
                    }
                }
                _ => {}
            }
        }
        Scopes { roles, declared_at, unclear }
    }
}

/// The tokens of the parameters of the function at `start`, and whether it has a body,
/// which a method of a गुण may lack.
fn signature(tokens: &[Token], start: usize) -> (Vec<usize>, bool) {
    let kind = |i: usize| tokens.get(i).map(|token| &token.kind);
    let mut params = Vec::new();
    let mut i = start + 2;
    while i < tokens.len() && kind(i) != Some(&TokenKind::RParen) {
        if name_of(&tokens[i]).is_some() && kind(i + 1) == Some(&TokenKind::Colon) {
            params.push(i);
        }
        i += 1;
    }
    i += 1;
    if kind(i) == Some(&TokenKind::Arrow) {
        i += 1;
        while matches!(kind(i), Some(TokenKind::Rna | TokenKind::CalaRna)) {
            i += 1;
        }
        i += 1;
        while matches!(kind(i), Some(TokenKind::Dot | TokenKind::LBracket)) {
            let is_list = kind(i) == Some(&TokenKind::LBracket);
            i += 1;
            while is_list && i < tokens.len() && kind(i) != Some(&TokenKind::RBracket) {
                i += 1;
            }
            i += 1;
        }
    }
    (params, kind(i) != Some(&TokenKind::Danda))
}
