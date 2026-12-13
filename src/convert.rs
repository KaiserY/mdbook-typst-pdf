mod html;

use anyhow::Context;
use comrak::Anchorizer;
use mdbook_renderer::RenderContext;
use mdbook_renderer::book::Chapter;
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use crate::Config;

static EMAIL_REGEX: OnceLock<Regex> = OnceLock::new();

#[derive(Debug, PartialEq)]
pub enum EventType {
  CodeBlockIndented,
  CodeBlockFenced(String),
  List,
  NumberedList,
  TableHead,
  Image,
  RemoteImage,
  Heading,
  Admonish(String, String),
}

fn book_language(ctx: &RenderContext) -> &str {
  // mdBook accepts language tags like zh-CN, Typst expects the ISO language code.
  ctx
    .config
    .book
    .language
    .as_deref()
    .and_then(|tag| tag.split(['-', '_']).next())
    .filter(|s| (2..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic()))
    .unwrap_or("en")
}

pub fn convert_typst(
  ctx: &RenderContext,
  cfg: &Config,
  template: &str,
) -> Result<String, anyhow::Error> {
  let title = ctx.config.book.title.as_deref().unwrap_or("book");
  let language = book_language(ctx);
  let template = template
    .replace("MDBOOK_TYPST_PDF_LANGUAGE", language)
    .replace("MDBOOK_TYPST_PDF_TITLE", title);
  let placeholder = "/**** MDBOOK_TYPST_PDF_PLACEHOLDER ****/";
  let (before, after) = template
    .split_once(placeholder)
    .context("missing MDBOOK_TYPST_PDF_PLACEHOLDER in Typst template")?;
  let mut output = format!("{before}{placeholder}\n");
  output.push_str(include_str!("assets/heading.typ"));

  for chapter in ctx.book.chapters() {
    writeln!(output, "{}", convert_content(ctx, cfg, chapter)?)?;
    if !cfg.chapter_no_pagebreak {
      writeln!(output, "#pagebreak(weak: true)")?;
    }
  }
  output.push_str(after);
  Ok(output)
}

fn convert_content(
  ctx: &RenderContext,
  cfg: &Config,
  ch: &Chapter,
) -> Result<String, anyhow::Error> {
  let label_path = ch.source_path.as_deref().context("source_path not found")?;
  let label = label_path
    .file_stem()
    .and_then(|f| f.to_str())
    .context("label not found")?;
  let chapter_rel_dir = label_path.parent();
  let mut content_str = String::new();
  let mut html = html::Html::new(ctx, cfg.rust_book, label);
  let mut html_block = String::new();

  let mut heading = String::new();
  let mut first_heading = true;
  let chapter_level = ch.parent_names.len() + 1;
  // Typst considers even unbookmarked headings when finding the parent of
  // the next bookmark. Keep them below any chapter that has children.
  let min_section_level = chapter_level + usize::from(!ch.sub_items.is_empty());

  let mut options = Options::ENABLE_SMART_PUNCTUATION
    | Options::ENABLE_STRIKETHROUGH
    | Options::ENABLE_FOOTNOTES
    | Options::ENABLE_TASKLISTS
    | Options::ENABLE_TABLES;

  if cfg.enable_math {
    options |= Options::ENABLE_MATH;
  }

  let parser = Parser::new_ext(&ch.content, options);

  let mut event_stack = Vec::new();

  let email_regex: &Regex = EMAIL_REGEX
    .get_or_init(|| Regex::new(r"(?i)^\w+([\.-]?\w+)*@\w+([\.-]?\w+)*(.\w{2,3})+$").unwrap());

  let mut anchorizer = Anchorizer::new();
  let mut admonish_body = String::new();
  let mut code_body = String::new();

  for event in parser {
    match event {
      Event::Start(Tag::Heading { level, .. }) => {
        event_stack.push(EventType::Heading);

        heading.clear();

        let depth = level as usize;
        if first_heading {
          let title = match &ch.number {
            Some(number) if cfg.section_number => format!("{number} {}", ch.name),
            _ => ch.name.clone(),
          };
          write!(
            content_str,
            "#mdbook-heading({chapter_level}, {depth}, title: {title:?}, ["
          )?;
        } else {
          let level = depth.max(min_section_level);
          write!(content_str, "#mdbook-heading({level}, {depth}, [")?;
        }
      }
      Event::End(TagEnd::Heading(_)) => {
        event_stack.pop();
        let id = pdf_id(&format!("{label}.html-{}", anchorizer.anchorize(&heading)));
        write!(content_str, "], {id:?})")?;
        if first_heading {
          write!(
            content_str,
            " #label({:?})",
            pdf_id(&format!("{label}.html"))
          )?;
          first_heading = false;
        }
        writeln!(content_str)?;
      }
      Event::Start(Tag::Emphasis) => write!(content_str, "#emph[")?,
      Event::End(TagEnd::Emphasis) => write!(content_str, "]/**/")?,
      Event::Start(Tag::Strong) => write!(content_str, "#strong[")?,
      Event::End(TagEnd::Strong) => write!(content_str, "]/**/")?,
      Event::Start(Tag::Strikethrough) => write!(content_str, "#strong[")?,
      Event::End(TagEnd::Strikethrough) => write!(content_str, "]/**/")?,
      Event::Start(Tag::BlockQuote(_)) => write!(content_str, "#quote(block: true)[")?,
      Event::End(TagEnd::BlockQuote(_)) => writeln!(content_str, "]")?,
      Event::Start(Tag::List(None)) => {
        event_stack.push(EventType::List);
      }
      Event::Start(Tag::List(Some(_))) => {
        event_stack.push(EventType::NumberedList);
      }
      Event::End(TagEnd::List(_)) => {
        event_stack.pop();
      }
      Event::Start(Tag::Item) => match event_stack.last() {
        Some(EventType::List) => write!(content_str, "- ")?,
        Some(EventType::NumberedList) => write!(content_str, "+ ")?,
        _ => write!(content_str, "- ")?,
      },
      Event::End(TagEnd::Item) => writeln!(content_str)?,
      Event::Start(Tag::Paragraph) => (),
      Event::End(TagEnd::Paragraph) => write!(content_str, "\n\n")?,
      Event::Start(Tag::Link { dest_url, .. }) => {
        if dest_url.starts_with("http://") || dest_url.starts_with("https://") {
          write!(content_str, "#link({:?})[", dest_url.as_ref())?;
        } else if email_regex.is_match(&dest_url) {
          write!(content_str, "#link(\"mailto:{}\")[", dest_url)?;
        } else if cfg.rust_book {
          write!(content_str, "#link({})[", rust_book_link(label, &dest_url))?;
        } else {
          write!(
            content_str,
            "#link({:?})[",
            normalize_relative_link(chapter_rel_dir, &dest_url)
          )?;
        }
      }
      Event::End(TagEnd::Link) => write!(content_str, "]")?,
      Event::Start(Tag::Table(align)) => {
        let typst_align = align
          .iter()
          .map(|a| match a {
            Alignment::None => "auto",
            Alignment::Left => "left + horizon",
            Alignment::Center => "center + horizon",
            Alignment::Right => "right + horizon",
          })
          .collect::<Vec<&str>>()
          .join(", ");

        writeln!(
          content_str,
          "#table(\n  columns: {},\n  inset: 10pt,\n  align: ({}),\n  ",
          align.len(),
          typst_align
        )?
      }
      Event::End(TagEnd::Table) => writeln!(content_str, ")")?,
      Event::Start(Tag::TableHead) => {
        writeln!(content_str, "table.header(")?;
        event_stack.push(EventType::TableHead);
      }
      Event::End(TagEnd::TableHead) => {
        writeln!(content_str, "),")?;
        event_stack.pop();
      }
      Event::Start(Tag::TableRow) => (),
      Event::End(TagEnd::TableRow) => (),
      Event::Start(Tag::TableCell) => {
        content_str.push('[');
        if event_stack.last() == Some(&EventType::TableHead) {
          content_str.push_str("#strong[");
        }
      }
      Event::End(TagEnd::TableCell) => {
        if event_stack.last() == Some(&EventType::TableHead) {
          content_str.push(']');
        }
        writeln!(content_str, "],")?;
      }
      Event::Start(Tag::Image { dest_url, .. }) => {
        if dest_url.starts_with("http://") || dest_url.starts_with("https://") {
          event_stack.push(EventType::RemoteImage);
          continue;
        }

        event_stack.push(EventType::Image);

        let output_path = normalize_output_path(chapter_rel_dir, &dest_url);
        let src_path = Path::new(dest_url.as_ref());
        let source = if ctx.source_dir().join(src_path).exists() {
          src_path.to_owned()
        } else {
          chapter_rel_dir.unwrap_or(Path::new("")).join(src_path)
        };
        copy_asset(ctx, &source, &output_path)?;

        write!(
          content_str,
          "#figure(\n  image(\"{}\")\n)",
          output_path.display()
        )?
      }
      Event::End(TagEnd::Image) => match event_stack.pop() {
        Some(EventType::Image) => writeln!(content_str)?,
        Some(EventType::RemoteImage) => (),
        _ => (),
      },
      Event::Start(Tag::CodeBlock(ref lang)) => match lang {
        CodeBlockKind::Indented => {
          event_stack.push(EventType::CodeBlockIndented);
          code_body.clear();
        }
        CodeBlockKind::Fenced(lang) => {
          if lang.starts_with("admonish") {
            let (admonish_type, title) = parse_admonish_info(lang);
            event_stack.push(EventType::Admonish(admonish_type, title));
            admonish_body.clear();
            continue;
          }

          event_stack.push(EventType::CodeBlockFenced(lang.to_string()));
          code_body.clear();
        }
      },
      Event::End(TagEnd::CodeBlock) => {
        let start = content_str.len();
        match event_stack.last() {
          Some(EventType::Admonish(admonish_type, title)) => {
            let (fill, accent) = admonish_colors(admonish_type);
            let body = markdown_to_typst(admonish_body.trim());

            let title_display = if title.is_empty() {
              capitalize(admonish_type)
            } else {
              escape_typst_text(title)
            };

            writeln!(
              content_str,
              "#block(\n  width: 100%,\n  fill: rgb(\"{}\"),\n  inset: 10pt,\n  radius: 4pt,\n  stroke: (left: 3pt + rgb(\"{}\")),\n)[\n  #text(fill: rgb(\"{}\"), weight: \"bold\")[{}]\n\n{}]",
              fill,
              accent,
              accent,
              title_display,
              body.trim_end(),
            )?;

            event_stack.pop();
            continue;
          }
          Some(EventType::CodeBlockIndented) => {
            let fence = fence_for(&code_body);
            writeln!(content_str, "{}", fence)?;
            content_str.push_str(&code_body);
            writeln!(content_str, "{}", fence)?;
          }
          Some(EventType::CodeBlockFenced(lang)) => {
            let fence = fence_for(&code_body);
            let langs: Vec<&str> = lang.split(',').collect();
            let lang_label = langs.first().copied().unwrap_or("");

            let mut ferris_prefix = String::new();
            let mut ferris_suffix = String::new();

            for l in langs.iter().skip(1) {
              match l {
                &"does_not_compile" | &"not_desired_behavior" | &"panics" => {
                  let ferris_src_path = format!("img/ferris/{}.svg", l);

                  let path = Path::new(&ferris_src_path);
                  copy_asset(ctx, path, path)?;

                  ferris_prefix = "#columns(1)[\n".to_string();
                  ferris_suffix = format!(
                    "\n#place(\n  top + right,\n  figure(\n    image(\"{}\", width: 10%)\n  )\n)\n]",
                    ferris_src_path
                  );
                }
                _ => (),
              }
            }

            writeln!(content_str, "{}{}{}", ferris_prefix, fence, lang_label)?;
            content_str.push_str(&code_body);
            writeln!(content_str, "{}{}", fence, ferris_suffix)?;
          }
          _ => writeln!(content_str, "````")?,
        }

        html.remember_block(start..content_str.len());
        event_stack.pop();
      }
      Event::Code(t) => {
        if event_stack.contains(&EventType::Heading) {
          heading.push_str(&t);
        }

        write!(
          content_str,
          r#"#raw("{}")/**/"#,
          t.replace('\\', r#"\\"#).replace('"', r#"\""#)
        )?;
      }
      Event::Html(t) => html_block.push_str(&t),
      Event::End(TagEnd::HtmlBlock) => {
        html.render(&mut content_str, &html_block)?;
        html_block.clear();
      }
      Event::InlineHtml(t) => html.render(&mut content_str, &t)?,
      Event::InlineMath(t) => {
        if looks_like_non_math(t.trim()) {
          write!(content_str, "\\${}\\$", escape_typst_text(t.trim()))?;
        } else {
          writeln!(content_str, "${}$", t.trim())?;
        }
      }
      Event::DisplayMath(t) => {
        if looks_like_non_math(t.trim()) {
          write!(content_str, "\\${}\\$", escape_typst_text(t.trim()))?;
        } else {
          writeln!(content_str, "$  {}  $", t.trim())?;
        }
      }
      Event::Text(t) => {
        if event_stack.contains(&EventType::Heading) {
          heading.push_str(&t);
        }

        match event_stack.last() {
          Some(EventType::Admonish(_, _)) => {
            admonish_body.push_str(&t);
            continue;
          }
          Some(EventType::CodeBlockIndented) => code_body.push_str(&t),
          Some(EventType::CodeBlockFenced(_)) => {
            if cfg.rust_book {
              code_body.push_str(&strip_rust_book_hidden_lines(&t))
            } else {
              code_body.push_str(&t)
            }
          }
          Some(EventType::Image) => write!(content_str, "/* {} */", t)?,
          _ => content_str.push_str(&escape_typst_text(&t)),
        }
      }
      Event::SoftBreak => writeln!(content_str)?,
      _ => (),
    }
  }

  Ok(content_str)
}

fn copy_asset(ctx: &RenderContext, source: &Path, output: &Path) -> anyhow::Result<()> {
  anyhow::ensure!(
    output
      .components()
      .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
    "invalid asset path {}",
    output.display()
  );
  let dest = ctx.destination.join(output);
  fs::create_dir_all(dest.parent().context("destination not found")?)?;
  fs::copy(ctx.source_dir().join(source), &dest)
    .with_context(|| format!("failed to copy {}", source.display()))?;
  Ok(())
}

// Typst writes heading labels into the PDF name tree. PDFium cannot reliably
// resolve raw UTF-8 names there. Use the same ASCII key for links and targets.
fn pdf_id(id: &str) -> String {
  const ESCAPED: &AsciiSet = &CONTROLS.add(b'%');
  utf8_percent_encode(id, ESCAPED).to_string()
}

fn rust_book_link(chapter: &str, url: &str) -> String {
  // The official book lives under doc.rust-lang.org/book/, next to
  // the standard library, the Reference, and other Rust documentation.
  if let Some(path) = url.strip_prefix("../") {
    return format!("\"https://doc.rust-lang.org/{path}\"");
  }
  let (file, fragment) = url.split_once('#').unwrap_or((url, ""));
  let mut id = if file.is_empty() {
    format!("{chapter}.html")
  } else if let Some(stem) = file.strip_suffix(".md") {
    format!("{stem}.html")
  } else {
    file.to_owned()
  };
  if !fragment.is_empty() {
    id.push('-');
    id.push_str(&percent_decode_str(fragment).decode_utf8_lossy());
  }
  format!("label({:?})", pdf_id(&id))
}

fn fence_for(body: &str) -> String {
  let mut max_run = 0usize;
  let mut current = 0usize;
  for c in body.chars() {
    if c == '`' {
      current += 1;
      if current > max_run {
        max_run = current;
      }
    } else {
      current = 0;
    }
  }
  "`".repeat(max_run.max(2) + 1)
}

fn escape_typst_text(text: &str) -> String {
  let mut transformed_text = String::with_capacity(text.len());
  for ch in text.chars() {
    match ch {
      '#' | '$' | '`' | '*' | '_' | '<' | '>' | '@' => {
        transformed_text.push('\\');
        transformed_text.push(ch);
      }
      _ => transformed_text.push(ch),
    }
  }

  transformed_text
}

fn admonish_colors(admonish_type: &str) -> (&str, &str) {
  match admonish_type {
    "note" => ("#e8f4fd", "#448aff"),
    "info" | "abstract" => ("#e0f7fa", "#00b8d4"),
    "tip" => ("#e0f2f1", "#00bfa5"),
    "success" | "question" => ("#e6f6e6", "#00c853"),
    "warning" => ("#fff8e1", "#ff9100"),
    "reference" => ("#fdf6e3", "#e8a317"),
    "danger" | "failure" => ("#fde8e8", "#ff1744"),
    "bug" => ("#fce4ec", "#f50057"),
    "example" => ("#f3e5f5", "#7c4dff"),
    "quote" => ("#f5f5f5", "#9e9e9e"),
    _ => ("#f5f5f5", "#9e9e9e"),
  }
}

fn parse_admonish_info(info: &str) -> (String, String) {
  let without_prefix = info.strip_prefix("admonish").unwrap_or(info).trim();

  let (admonish_type, rest) = match without_prefix.split_once(' ') {
    Some((t, r)) => (t, r),
    None => (without_prefix, ""),
  };

  let title = if let Some(after) = rest.strip_prefix("title=\"") {
    after.strip_suffix('"').unwrap_or(after).to_string()
  } else {
    String::new()
  };

  (admonish_type.to_string(), title)
}

fn capitalize(s: &str) -> String {
  let mut chars = s.chars();
  match chars.next() {
    None => String::new(),
    Some(c) => c.to_uppercase().to_string() + chars.as_str(),
  }
}

fn markdown_to_typst(markdown: &str) -> String {
  let parser = Parser::new_ext(
    markdown,
    Options::ENABLE_SMART_PUNCTUATION | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES,
  );

  let mut output = String::new();

  for event in parser {
    match event {
      Event::Start(Tag::Paragraph) => (),
      Event::End(TagEnd::Paragraph) => output.push_str("\n\n"),
      Event::Start(Tag::Emphasis) => output.push_str("#emph["),
      Event::End(TagEnd::Emphasis) => output.push_str("]/**/"),
      Event::Start(Tag::Strong) => output.push_str("#strong["),
      Event::End(TagEnd::Strong) => output.push_str("]/**/"),
      Event::Start(Tag::Link { dest_url, .. }) => {
        write!(output, "#link(\"{}\")[", dest_url).unwrap();
      }
      Event::End(TagEnd::Link) => output.push(']'),
      Event::Start(Tag::List(None)) => (),
      Event::Start(Tag::List(Some(_))) => (),
      Event::End(TagEnd::List(_)) => (),
      Event::Start(Tag::Item) => output.push_str("  - "),
      Event::End(TagEnd::Item) => output.push('\n'),
      Event::Code(t) => {
        write!(
          output,
          r#"#raw("{}")/**/"#,
          t.replace('\\', r#"\\"#).replace('"', r#"\""#)
        )
        .unwrap();
      }
      Event::Text(t) => output.push_str(&escape_typst_text(&t)),
      Event::SoftBreak => output.push('\n'),
      Event::HardBreak => output.push_str("\\\n"),
      _ => (),
    }
  }

  output
}

fn looks_like_non_math(text: &str) -> bool {
  text.contains('"')
    || text.contains('\'')
    || text.contains(';')
    || text.contains("${")
    || text.contains("sprintf")
    || text.contains("file_name")
    || text.contains("index)")
    || text.contains("slide_time")
}

fn strip_rust_book_hidden_lines(block: &str) -> String {
  let mut output = String::with_capacity(block.len());

  for line in block.split_inclusive('\n') {
    let (line, newline) = match line.strip_suffix('\n') {
      Some(line) => (line, "\n"),
      None => (line, ""),
    };

    if line == "#" || line.starts_with("# ") {
      continue;
    }

    if let Some(unescaped) = line.strip_prefix("##") {
      output.push('#');
      output.push_str(unescaped);
    } else {
      output.push_str(line);
    }

    output.push_str(newline);
  }

  output
}

fn normalize_relative_link(chapter_rel_dir: Option<&Path>, dest_url: &str) -> String {
  let normalized = normalize_output_path(chapter_rel_dir, dest_url);
  let normalized = normalized.to_string_lossy();

  if let Some((path, fragment)) = dest_url.split_once('#') {
    if path.ends_with(".md") {
      let normalized_path = normalized_output_path_str(chapter_rel_dir, path);
      format!(
        "{}.html-{}",
        &normalized_path[..normalized_path.len() - 3],
        fragment
      )
    } else {
      format!("{}-{}", normalized, fragment)
    }
  } else if let Some(stripped) = normalized.strip_suffix(".md") {
    format!("{stripped}.html")
  } else {
    normalized.into_owned()
  }
}

fn normalize_output_path(chapter_rel_dir: Option<&Path>, target: &str) -> PathBuf {
  let base = if Path::new(target).is_absolute() {
    PathBuf::new()
  } else {
    chapter_rel_dir.map(Path::to_path_buf).unwrap_or_default()
  };

  normalize_join(base.join(target))
}

fn normalized_output_path_str(chapter_rel_dir: Option<&Path>, target: &str) -> String {
  normalize_output_path(chapter_rel_dir, target)
    .to_string_lossy()
    .into_owned()
}

fn normalize_join(path: PathBuf) -> PathBuf {
  let mut normalized = PathBuf::new();

  for component in path.components() {
    match component {
      Component::CurDir => (),
      Component::ParentDir => {
        normalized.pop();
      }
      Component::Normal(part) => normalized.push(part),
      Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
      Component::RootDir => (),
    }
  }

  normalized
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn non_ascii_heading_links_use_the_same_pdf_name_as_the_target() {
    let id = pdf_id("ch01.html-安装");
    assert_eq!(id, "ch01.html-%E5%AE%89%E8%A3%85");
    assert_eq!(rust_book_link("ch01", "#安装"), format!("label({id:?})"));
    assert_eq!(
      rust_book_link("ch02", "ch01.md#%E5%AE%89%E8%A3%85"),
      format!("label({id:?})")
    );
    assert_ne!(pdf_id(&id), id);
  }

  #[test]
  fn strips_hidden_rust_book_lines() {
    let input = "# #[derive(Debug)]\n# struct Point;\n#\np1.distance(&p2);\n";
    let expected = "p1.distance(&p2);\n";

    assert_eq!(strip_rust_book_hidden_lines(input), expected);
  }

  #[test]
  fn unescapes_visible_hash_lines() {
    let input = "##[derive(Debug)]\n## heading\n";
    let expected = "#[derive(Debug)]\n# heading\n";

    assert_eq!(strip_rust_book_hidden_lines(input), expected);
  }

  #[test]
  fn test_admonish_colors() {
    assert_eq!(admonish_colors("note"), ("#e8f4fd", "#448aff"));
    assert_eq!(admonish_colors("info"), ("#e0f7fa", "#00b8d4"));
    assert_eq!(admonish_colors("abstract"), ("#e0f7fa", "#00b8d4"));
    assert_eq!(admonish_colors("tip"), ("#e0f2f1", "#00bfa5"));
    assert_eq!(admonish_colors("success"), ("#e6f6e6", "#00c853"));
    assert_eq!(admonish_colors("question"), ("#e6f6e6", "#00c853"));
    assert_eq!(admonish_colors("warning"), ("#fff8e1", "#ff9100"));
    assert_eq!(admonish_colors("reference"), ("#fdf6e3", "#e8a317"));
    assert_eq!(admonish_colors("danger"), ("#fde8e8", "#ff1744"));
    assert_eq!(admonish_colors("bug"), ("#fce4ec", "#f50057"));
    assert_eq!(admonish_colors("failure"), ("#fde8e8", "#ff1744"));
    assert_eq!(admonish_colors("example"), ("#f3e5f5", "#7c4dff"));
    assert_eq!(admonish_colors("quote"), ("#f5f5f5", "#9e9e9e"));
    assert_eq!(admonish_colors("custom"), ("#f5f5f5", "#9e9e9e"));
  }

  #[test]
  fn test_parse_admonish_info_type_only() {
    let (t, title) = parse_admonish_info("admonish tip");
    assert_eq!(t, "tip");
    assert_eq!(title, "");
  }

  #[test]
  fn test_parse_admonish_info_with_title() {
    let (t, title) = parse_admonish_info(r#"admonish reference title="Reading Assignment""#);
    assert_eq!(t, "reference");
    assert_eq!(title, "Reading Assignment");
  }

  #[test]
  fn test_capitalize() {
    assert_eq!(capitalize("tip"), "Tip");
    assert_eq!(capitalize("warning"), "Warning");
    assert_eq!(capitalize(""), "");
  }

  #[test]
  fn test_markdown_to_typst_paragraph() {
    let output = markdown_to_typst("Hello **world**");
    assert!(output.contains("Hello"));
    assert!(output.contains("#strong[world]"));
  }

  #[test]
  fn test_markdown_to_typst_code() {
    let output = markdown_to_typst("Use `foo()` here");
    assert!(output.contains(r#"#raw("foo()")"#));
    assert!(output.contains("Use"));
    assert!(output.contains("here"));
  }

  #[test]
  fn test_markdown_to_typst_link() {
    let output = markdown_to_typst("[link](https://example.com)");
    assert!(output.contains(r#"#link("https://example.com")[link]"#));
  }

  #[test]
  fn test_fence_for_no_backticks() {
    assert_eq!(fence_for(""), "```");
    assert_eq!(fence_for("plain text"), "```");
  }

  #[test]
  fn test_fence_for_three_backticks() {
    assert_eq!(fence_for("```rust\nfn main() {}\n```"), "````");
  }

  #[test]
  fn test_fence_for_four_backticks() {
    assert_eq!(fence_for(r#"let s = "````rust\nx\n````";"#), "`````");
  }

  #[test]
  fn test_fence_for_five_backticks() {
    assert_eq!(fence_for("`````"), "``````");
  }

  #[test]
  fn test_fence_for_short_runs_still_use_minimum_three() {
    assert_eq!(fence_for("`a` `b` `c`"), "```");
    assert_eq!(fence_for("`` x `` `` y ``"), "```");
  }

  #[test]
  fn test_markdown_to_typst_list() {
    let output = markdown_to_typst("- one\n- two\n");
    assert!(output.contains("- one"));
    assert!(output.contains("- two"));
  }
}
