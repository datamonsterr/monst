use sha2::{Digest, Sha256};
use tree_sitter::{Node, Parser};

use crate::{
    Diagnostic, Error, Link, RepoPath, Source, SpecId, Symbol, SymbolKind, Target, valid_handle,
};

/// Parsed declarations, attributed links, and unresolved tags in one Rust file.
#[derive(Debug, Default)]
pub struct RustIndex {
    pub symbols: Vec<Symbol>,
    pub links: Vec<Link>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Read Rust declarations and immediately preceding source comments.
///
/// # Errors
///
/// Returns an error if tree-sitter cannot initialize or parse the source.
pub fn index_rust(
    path: &RepoPath,
    source: &str,
    revision: Option<&str>,
    resolve: impl Fn(&str) -> Option<SpecId>,
) -> Result<RustIndex, Error> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_rust::LANGUAGE.into())?;
    let tree = parser.parse(source, None).ok_or(Error::Parse)?;
    let mut indexed = Indexer {
        path,
        source,
        revision,
        resolve,
        output: RustIndex::default(),
    };
    indexed.visit(tree.root_node());
    Ok(indexed.output)
}

struct Indexer<'a, R> {
    path: &'a RepoPath,
    source: &'a str,
    revision: Option<&'a str>,
    resolve: R,
    output: RustIndex,
}

impl<'a, R: Fn(&str) -> Option<SpecId>> Indexer<'a, R> {
    fn visit(&mut self, parent: Node<'_>) {
        let mut cursor = parent.walk();
        let mut comments = Vec::new();
        let mut last_non_comment = None;
        let mut attached_through = None;
        for node in parent.named_children(&mut cursor) {
            let start = node.start_position().row;
            let end = node.end_position().row;
            if attached_through.is_some_and(|row| start > row + 1) {
                comments.clear();
            }
            match node.kind() {
                "line_comment" | "block_comment" => {
                    let text = self.text(node);
                    if last_non_comment == Some(start)
                        || text.starts_with("//!")
                        || text.starts_with("/*!")
                    {
                        comments.clear();
                    } else {
                        comments.push(node);
                    }
                }
                "attribute_item" => last_non_comment = Some(end),
                "macro_invocation" | "macro_definition" => {
                    self.declaration(node, &comments);
                    comments.clear();
                    last_non_comment = Some(end);
                }
                _ => {
                    self.declaration(node, &comments);
                    self.visit(node);
                    comments.clear();
                    last_non_comment = Some(end);
                }
            }
            attached_through = Some(end);
        }
    }

    fn declaration(&mut self, node: Node<'_>, comments: &[Node<'_>]) {
        let Some(kind) = declaration_kind(node.kind()) else {
            return;
        };
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let symbol = Symbol {
            path: self.path.clone(),
            name: self.text(name).to_owned(),
            kind,
            start_line: node.start_position().row + 1,
            end_line: node.end_position().row + 1,
            content_hash: hex::encode(Sha256::digest(self.text(node))),
        };
        for comment in comments {
            self.attribute(*comment, &symbol);
        }
        self.output.symbols.push(symbol);
    }

    fn attribute(&mut self, comment: Node<'_>, symbol: &Symbol) {
        let start_line = comment.start_position().row + 1;
        for (offset, text) in self.text(comment).lines().enumerate() {
            let mut words = text
                .split(|ch: char| ch.is_whitespace() || matches!(ch, '/' | '*'))
                .filter(|word| !word.is_empty())
                .peekable();
            while let Some(word) = words.next() {
                if word != "@spec" {
                    continue;
                }
                let value = words
                    .next_if(|next| *next != "@spec")
                    .unwrap_or_default()
                    .trim_matches(|ch| matches!(ch, ',' | ';' | ')' | ']' | '}'));
                if let Some(id) = valid_handle(value).then(|| (self.resolve)(value)).flatten() {
                    let revision = self.revision.map(str::to_owned);
                    self.output.links.extend([
                        Link {
                            spec_id: id.clone(),
                            source: Source::SymbolTag,
                            target: Target::Symbol {
                                symbol: symbol.clone(),
                            },
                            revision: revision.clone(),
                        },
                        Link {
                            spec_id: id,
                            source: Source::SymbolTag,
                            target: Target::File {
                                path: symbol.path.clone(),
                            },
                            revision,
                        },
                    ]);
                } else {
                    self.output.diagnostics.push(Diagnostic {
                        source: Source::SymbolTag,
                        location: self.path.as_str().to_owned(),
                        line: Some(start_line + offset),
                        value: value.to_owned(),
                        message: if valid_handle(value) {
                            "unknown spec handle"
                        } else {
                            "malformed spec tag"
                        }
                        .to_owned(),
                    });
                }
            }
        }
    }

    fn text(&self, node: Node<'_>) -> &'a str {
        self.source.get(node.byte_range()).unwrap_or_default()
    }
}

fn declaration_kind(kind: &str) -> Option<SymbolKind> {
    Some(match kind {
        "mod_item" => SymbolKind::Module,
        "function_item" | "function_signature_item" => SymbolKind::Function,
        "struct_item" => SymbolKind::Struct,
        "enum_item" => SymbolKind::Enum,
        "union_item" => SymbolKind::Union,
        "trait_item" => SymbolKind::Trait,
        "type_item" | "associated_type" => SymbolKind::Type,
        "const_item" => SymbolKind::Constant,
        "static_item" => SymbolKind::Static,
        "macro_definition" => SymbolKind::Macro,
        _ => return None,
    })
}
