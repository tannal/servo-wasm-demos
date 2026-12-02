//! Safe, zero-JS Markdown renderer (`pulldown-cmark` -> native `servo:dom` nodes).

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::servo::dom::document::{self, Element};

pub fn render_markdown_into(parent: &Element, markdown: &str) {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TABLES);

    let parser = Parser::new_ext(markdown, opts);
    let container = match document::create_element("div") {
        Ok(el) => el,
        Err(_) => return,
    };
    container.set_attribute("class", "ds-md");

    let mut stack: Vec<Element> = vec![container];
    let mut in_code_block = false;
    let mut code_buf = String::new();
    let mut code_lang = String::new();

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => push_tag(&mut stack, "p", None),
                Tag::Heading { level, .. } => {
                    let name = match level {
                        HeadingLevel::H1 => "h1",
                        HeadingLevel::H2 => "h2",
                        HeadingLevel::H3 => "h3",
                        HeadingLevel::H4 => "h4",
                        HeadingLevel::H5 => "h5",
                        HeadingLevel::H6 => "h6",
                    };
                    push_tag(&mut stack, name, None);
                },
                Tag::BlockQuote(_) => push_tag(&mut stack, "blockquote", None),
                Tag::List(Some(_)) => push_tag(&mut stack, "ol", None),
                Tag::List(None) => push_tag(&mut stack, "ul", None),
                Tag::Item => push_tag(&mut stack, "li", None),
                Tag::Emphasis => push_tag(&mut stack, "em", None),
                Tag::Strong => push_tag(&mut stack, "strong", None),
                Tag::Strikethrough => push_tag(&mut stack, "del", None),
                Tag::Link { dest_url, .. } => {
                    if let Ok(a) = document::create_element("a") {
                        a.set_attribute("href", &dest_url);
                        a.set_attribute("target", "_blank");
                        a.set_attribute("rel", "noreferrer");
                        if let Some(top) = stack.last() {
                            top.append_child(&a);
                        }
                        stack.push(a);
                    }
                },
                Tag::CodeBlock(kind) => {
                    in_code_block = true;
                    code_buf.clear();
                    code_lang = match kind {
                        CodeBlockKind::Fenced(info) => info
                            .split_whitespace()
                            .next()
                            .unwrap_or("text")
                            .to_string(),
                        CodeBlockKind::Indented => "text".to_string(),
                    };
                },
                Tag::Table(_) => push_tag(&mut stack, "table", None),
                Tag::TableHead => push_tag(&mut stack, "thead", None),
                Tag::TableRow => push_tag(&mut stack, "tr", None),
                Tag::TableCell => push_tag(&mut stack, "td", None),
                _ => {},
            },
            Event::End(end) => match end {
                TagEnd::CodeBlock => {
                    in_code_block = false;
                    if let (Some(top), Ok(wrap), Ok(head), Ok(pre), Ok(code)) = (
                        stack.last(),
                        document::create_element("div"),
                        document::create_element("div"),
                        document::create_element("pre"),
                        document::create_element("code"),
                    ) {
                        wrap.set_attribute("class", "ds-codeblock");
                        head.set_attribute("class", "ds-codeblock-head");
                        head.set_text_content(if code_lang.is_empty() {
                            "code"
                        } else {
                            &code_lang
                        });
                        code.set_text_content(&code_buf);
                        pre.append_child(&code);
                        wrap.append_child(&head);
                        wrap.append_child(&pre);
                        top.append_child(&wrap);
                    }
                    code_buf.clear();
                },
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::List(_)
                | TagEnd::Item
                | TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Table
                | TagEnd::TableHead
                | TagEnd::TableRow
                | TagEnd::TableCell => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                },
                _ => {},
            },
            Event::Text(text) => {
                if in_code_block {
                    code_buf.push_str(&text);
                } else if let (Some(top), Ok(node)) =
                    (stack.last(), document::create_text_node(&text))
                {
                    top.append_child(&node);
                }
            },
            Event::Code(inline) => {
                if let (Some(top), Ok(code)) = (stack.last(), document::create_element("code")) {
                    code.set_text_content(&inline);
                    top.append_child(&code);
                }
            },
            Event::SoftBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else if let (Some(top), Ok(node)) = (stack.last(), document::create_text_node(" "))
                {
                    top.append_child(&node);
                }
            },
            Event::HardBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else if let (Some(top), Ok(br)) = (stack.last(), document::create_element("br")) {
                    top.append_child(&br);
                }
            },
            Event::Rule => {
                if let (Some(top), Ok(hr)) = (stack.last(), document::create_element("hr")) {
                    top.append_child(&hr);
                }
            },
            _ => {},
        }
    }

    if let Some(root) = stack.into_iter().next() {
        parent.append_child(&root);
    }
}

fn push_tag(stack: &mut Vec<Element>, tag: &str, class: Option<&str>) {
    if let Ok(el) = document::create_element(tag) {
        if let Some(c) = class {
            el.set_attribute("class", c);
        }
        if let Some(top) = stack.last() {
            top.append_child(&el);
        }
        stack.push(el);
    }
}
