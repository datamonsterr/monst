use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use monst_domain::spec::SpecGraph;
use monst_proto::spec::{SpecHandle, SpecId, SpecKind, SpecNode};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::Deserialize;

use crate::{StoreError, source_error};

#[derive(Deserialize)]
struct Frontmatter {
    id: String,
    handle: String,
    kind: SpecKind,
    status: String,
    parent_id: Option<String>,
}

pub(crate) struct Document {
    pub(crate) nodes: Vec<SpecNode>,
    pub(crate) task_ends: HashMap<SpecId, usize>,
    pub(crate) body_offset: usize,
}

struct Heading {
    level: HeadingLevel,
    range: Range<usize>,
    text: String,
}

struct Section {
    handle: SpecHandle,
    title: String,
    range: Range<usize>,
}

/// Parse the bytes of one authored document into typed nodes.
///
/// # Errors
///
/// Reports invalid UTF-8, YAML metadata, Markdown headings, IDs or local section
/// placement with the source path. Use [`parse_documents`] to validate cross-document edges.
pub fn parse_document(path: &Path, input: &[u8]) -> Result<Vec<SpecNode>, StoreError> {
    Ok(read_document(path, input)?.nodes)
}

/// Parse a set of authored documents and validate the complete hierarchy.
///
/// # Errors
///
/// Reports invalid source or graph structure, including duplicate identities and missing parents.
pub fn parse_documents<'a>(
    documents: impl IntoIterator<Item = (&'a Path, &'a [u8])>,
) -> Result<SpecGraph, StoreError> {
    let mut nodes = Vec::new();
    for (path, input) in documents {
        nodes.extend(parse_document(path, input)?);
    }
    Ok(SpecGraph::new(nodes)?)
}

pub(crate) fn read_document(path: &Path, input: &[u8]) -> Result<Document, StoreError> {
    let text = std::str::from_utf8(input)
        .map_err(|error| source_error(path, format!("invalid UTF-8: {error}")))?;
    let (metadata, offset) = metadata(path, text)?;
    let body = &text[offset..];
    let heading_list = headings(body);
    let mut heading_list = heading_list.iter();

    let Some(heading) = heading_list
        .next()
        .filter(|value| value.level == HeadingLevel::H1)
    else {
        return Err(source_error(path, "missing level-one document heading"));
    };
    let mut root = root_node(path, &metadata, heading)?;
    let mut sections = Vec::new();
    if root.kind == SpecKind::Tech {
        for heading in heading_list {
            if let Some(section) = spec_section(path, heading)? {
                sections.push(section);
            }
        }
    }
    let root_end = sections
        .first()
        .map_or(body.len(), |section| section.range.start);
    root.body = authored_body(&body[heading.range.end..root_end]).into();
    read_sections(root, &sections, body, offset)
}

fn metadata(path: &Path, text: &str) -> Result<(Frontmatter, usize), StoreError> {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return Err(source_error(path, "missing YAML frontmatter"));
    };
    if first.trim_start_matches('\u{feff}').trim_end() != "---" {
        return Err(source_error(
            path,
            "expected YAML frontmatter beginning with ---",
        ));
    }
    let mut offset = first.len();
    for line in lines {
        if line.trim_end() == "---" {
            let fields = serde_saphyr::from_str(&text[first.len()..offset])
                .map_err(|error| source_error(path, format!("YAML frontmatter: {error}")))?;
            return Ok((fields, offset + line.len()));
        }
        offset += line.len();
    }
    Err(source_error(
        path,
        "missing closing --- for YAML frontmatter",
    ))
}

fn root_node(
    path: &Path,
    metadata: &Frontmatter,
    heading: &Heading,
) -> Result<SpecNode, StoreError> {
    let id = metadata
        .id
        .parse()
        .map_err(|error| source_error(path, format!("id: {error}")))?;
    let handle: SpecHandle = metadata
        .handle
        .parse()
        .map_err(|error| source_error(path, format!("handle: {error}")))?;
    let status = metadata
        .status
        .parse()
        .map_err(|error| source_error(path, format!("status: {error}")))?;
    let parent_id: Option<SpecId> = metadata
        .parent_id
        .as_deref()
        .map(str::parse)
        .transpose()
        .map_err(|error| source_error(path, format!("parent_id: {error}")))?;
    match (metadata.kind, &parent_id) {
        (SpecKind::Tech, None) => {
            return Err(source_error(path, "tech frontmatter is missing parent_id"));
        }
        (SpecKind::Epic, Some(_)) => {
            return Err(source_error(path, "epic frontmatter must omit parent_id"));
        }
        (SpecKind::Epic | SpecKind::Tech, _) => {}
        _ => return Err(source_error(path, "document kind must be epic or tech")),
    }
    if handle.kind() != metadata.kind {
        return Err(source_error(
            path,
            format!("handle {handle} disagrees with kind {}", metadata.kind),
        ));
    }
    let (heading_handle, title) = heading_parts(&heading.text);
    if handle.as_str() != heading_handle || title.is_empty() {
        return Err(source_error(
            path,
            format!("expected a level-one heading with {handle} followed by a title"),
        ));
    }
    Ok(SpecNode {
        id,
        handle,
        kind: metadata.kind,
        status,
        title: title.into(),
        body: String::new(),
        path: path.to_owned(),
        parent_id,
    })
}

fn headings(body: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    let mut depth = 0;
    let mut active = None;
    for (event, range) in parser(body).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if let Tag::Heading { level, .. } = tag
                    && depth == 0
                {
                    active = Some(Heading {
                        level,
                        range,
                        text: String::new(),
                    });
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth -= 1;
                if matches!(tag, TagEnd::Heading(_))
                    && depth == 0
                    && let Some(mut heading) = active.take()
                {
                    heading.range.end = heading.range.end.max(range.end);
                    headings.push(heading);
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some(heading) = &mut active {
                    heading.text.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(heading) = &mut active {
                    heading.text.push(' ');
                }
            }
            _ => {}
        }
    }
    headings
}

fn parser(body: &str) -> Parser<'_> {
    Parser::new_ext(
        body,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
}

fn heading_parts(heading: &str) -> (&str, &str) {
    let heading = heading.trim();
    heading
        .split_once(char::is_whitespace)
        .map_or((heading, ""), |(handle, title)| (handle, title.trim()))
}

fn spec_section(path: &Path, heading: &Heading) -> Result<Option<Section>, StoreError> {
    let (word, title) = heading_parts(&heading.text);
    let mut parts = word.split('.');
    let starts_with_epic = parts.next().is_some_and(|part| {
        part.as_bytes().first() == Some(&b'E')
            && part.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
    });
    if !starts_with_epic {
        return Ok(None);
    }
    let (segment, prefix, kind) = match heading.level {
        HeadingLevel::H2 => (parts.nth(1), "T", SpecKind::Task),
        HeadingLevel::H3 => (parts.nth(2), "AC", SpecKind::Criterion),
        _ => return Ok(None),
    };
    if !segment.is_some_and(|part| part.starts_with(prefix)) {
        return Ok(None);
    }
    let handle: SpecHandle = word
        .parse()
        .map_err(|error| source_error(path, format!("section heading {word:?}: {error}")))?;
    if handle.kind() != kind || title.is_empty() {
        return Err(source_error(
            path,
            format!("{word}: expected a {kind} handle followed by a title"),
        ));
    }
    Ok(Some(Section {
        handle,
        title: title.into(),
        range: heading.range.clone(),
    }))
}

fn read_sections(
    root: SpecNode,
    sections: &[Section],
    body: &str,
    offset: usize,
) -> Result<Document, StoreError> {
    let mut task = None::<(&Section, SpecId)>;
    let mut task_ends = HashMap::new();
    let mut nodes = Vec::with_capacity(sections.len() + 1);
    for (index, section) in sections.iter().enumerate() {
        let end = sections
            .get(index + 1)
            .map_or(body.len(), |next| next.range.start);
        let content = &body[section.range.end..end];
        let (id, content) = section_id(&root.path, &section.handle, content)?;
        let kind = section.handle.kind();
        let parent_id = if kind == SpecKind::Task {
            if let Some((_, previous)) = task.replace((section, id.clone())) {
                task_ends.insert(previous, offset + section.range.start);
            }
            parent_id(&root.path, &section.handle, &root.handle, &root.id)?
        } else {
            let Some((parent, parent_id_value)) = task.as_ref() else {
                return Err(source_error(
                    &root.path,
                    format!(
                        "{}: criterion has no preceding task heading",
                        section.handle
                    ),
                ));
            };
            parent_id(&root.path, &section.handle, &parent.handle, parent_id_value)?
        };
        nodes.push(SpecNode {
            id,
            handle: section.handle.clone(),
            kind,
            status: root.status.clone(),
            title: section.title.clone(),
            body: authored_body(content).into(),
            path: root.path.clone(),
            parent_id: Some(parent_id),
        });
    }
    if let Some((_, id)) = task {
        task_ends.insert(id, offset + body.len());
    }
    nodes.insert(0, root);
    Ok(Document {
        nodes,
        task_ends,
        body_offset: offset,
    })
}

fn parent_id(
    path: &Path,
    child: &SpecHandle,
    parent: &SpecHandle,
    id: &SpecId,
) -> Result<SpecId, StoreError> {
    if child.parent().as_ref() == Some(parent) {
        Ok(id.clone())
    } else {
        Err(source_error(
            path,
            format!("{child}: handle hierarchy disagrees with parent {parent}"),
        ))
    }
}

fn section_id<'a>(
    path: &Path,
    handle: &SpecHandle,
    content: &'a str,
) -> Result<(SpecId, &'a str), StoreError> {
    let mut events = parser(content).into_offset_iter();
    let invalid = || {
        source_error(
            path,
            format!(
                "{handle}: expected a standalone **ID** paragraph with an inline-code ULID immediately after the heading"
            ),
        )
    };
    let (
        Some((Event::Start(Tag::Paragraph), range)),
        Some((Event::Start(Tag::Strong), _)),
        Some((Event::Text(label), _)),
        Some((Event::End(TagEnd::Strong), _)),
        Some((Event::Text(gap), _)),
        Some((Event::Code(value), _)),
        Some((Event::End(TagEnd::Paragraph), _)),
    ) = (
        events.next(),
        events.next(),
        events.next(),
        events.next(),
        events.next(),
        events.next(),
        events.next(),
    )
    else {
        return Err(invalid());
    };
    if !content[..range.start].chars().all(char::is_whitespace)
        || label.as_ref() != "ID"
        || !gap.chars().all(char::is_whitespace)
    {
        return Err(invalid());
    }
    let id = value
        .parse()
        .map_err(|error| source_error(path, format!("{handle} id: {error}")))?;
    Ok((id, &content[range.end..]))
}

pub(crate) fn authored_body(content: &str) -> &str {
    let mut offset = 0;
    let mut start = None;
    let mut end = 0;
    for line in content.split_inclusive('\n') {
        if !line.trim().is_empty() {
            start.get_or_insert(offset);
            end = offset + line.trim_end_matches(['\r', '\n']).len();
        }
        offset += line.len();
    }
    start.map_or("", |start| &content[start..end])
}

pub(crate) fn ends_with_open_fence(body: &str) -> bool {
    let mut depth = 0usize;
    let mut active = None::<Range<usize>>;
    let mut last_fenced = None::<Range<usize>>;
    for (event, range) in parser(body).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && matches!(tag, Tag::CodeBlock(CodeBlockKind::Fenced(_))) {
                    active = Some(range);
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth -= 1;
                if matches!(tag, TagEnd::CodeBlock)
                    && depth == 0
                    && let Some(mut fenced) = active.take()
                {
                    fenced.end = fenced.end.max(range.end);
                    last_fenced = Some(fenced);
                }
            }
            _ => {}
        }
    }
    let Some(range) = last_fenced else {
        return false;
    };
    if !body[range.end..].trim().is_empty() {
        return false;
    }
    !is_closed_fence(&body[range.start..range.end])
}

fn is_closed_fence(block: &str) -> bool {
    let block = block.strip_suffix('\n').unwrap_or(block);
    let block = block.strip_suffix('\r').unwrap_or(block);
    let Some((first, rest)) = block.split_once('\n') else {
        return false;
    };
    let Some((fence_char, open_len, _)) = parse_fence_prefix(first.trim_end_matches('\r')) else {
        return false;
    };
    let last = rest
        .rsplit('\n')
        .next()
        .unwrap_or(rest)
        .trim_end_matches('\r');
    let Some((close_char, close_len, tail)) = parse_fence_prefix(last) else {
        return false;
    };
    close_char == fence_char
        && close_len >= open_len
        && tail.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
}

fn parse_fence_prefix(line: &str) -> Option<(u8, usize, &str)> {
    let indent = line
        .bytes()
        .take(3)
        .take_while(|byte| *byte == b' ')
        .count();
    let after_indent = &line[indent..];
    let fence_char = *after_indent.as_bytes().first()?;
    if !matches!(fence_char, b'`' | b'~') {
        return None;
    }
    let len = after_indent
        .bytes()
        .take_while(|byte| *byte == fence_char)
        .count();
    if len < 3 {
        return None;
    }
    Some((fence_char, len, &after_indent[len..]))
}

#[cfg(test)]
mod tests {
    use super::ends_with_open_fence;

    #[test]
    fn detects_only_top_level_unclosed_fenced_code_blocks_at_eof() {
        assert!(ends_with_open_fence("# Title\n\n```rust\nlet x = 1;"));
        assert!(ends_with_open_fence("# Title\n\n~~~\nhello\n\n"));
        assert!(ends_with_open_fence("# Title\n\n````md\n```\n"));
        assert!(ends_with_open_fence(
            "# Title\r\n\r\n```rust\r\nlet x = 1;\r\n"
        ));
        assert!(!ends_with_open_fence(
            "# Title\n\n```rust\nlet x = 1;\n```\n\n"
        ));
        assert!(!ends_with_open_fence(
            "# Title\r\n\r\n```rust\r\nlet x = 1;\r\n```\r\n"
        ));
        assert!(!ends_with_open_fence("# Title\n\n> ```rust\n> let x = 1;"));
        assert!(!ends_with_open_fence(
            "# Title\n\n- item\n\n  ```rust\n  let x = 1;"
        ));
    }
}
