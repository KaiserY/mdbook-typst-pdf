//! HTML used in the Rust Book and translations, mixed with Markdown events.

use std::fmt::Write;
use std::ops::Range;

use anyhow::Result;
use html5ever::tendril::TendrilSink;
use html5ever::{QualName, local_name, ns, parse_fragment};
use markup5ever_rcdom::{Node, NodeData, RcDom};
use mdbook_renderer::RenderContext;

use super::{copy_asset, escape_typst_text, fence_for, markdown_to_typst, pdf_id};

const CAPTION: &str = "#text(size: 0.9em, weight: \"medium\")[";
const FILENAME: &str = "#block(sticky: true, below: 0.4em)[";
const MONO: &str = "#text(font: \"DejaVu Sans Mono\", size: 0.85em)[";

pub(super) struct Html<'a> {
  ctx: &'a RenderContext,
  rust_book: bool,
  chapter: &'a str,
  listing_caption: Option<String>,
  styled_span: bool,
  last_block: Option<Range<usize>>,
}

impl<'a> Html<'a> {
  pub fn new(ctx: &'a RenderContext, rust_book: bool, chapter: &'a str) -> Self {
    Self {
      ctx,
      rust_book,
      chapter,
      listing_caption: None,
      styled_span: false,
      last_block: None,
    }
  }

  pub fn remember_block(&mut self, range: Range<usize>) {
    self.last_block = Some(range);
  }

  // Keep an immediately preceding code block or image with its caption.
  // The block can still break across pages for longer listings.
  fn start_caption(&mut self, out: &mut String) {
    if let Some(range) = self.last_block.take()
      && out[range.end..].trim().is_empty()
    {
      out.insert_str(range.start, "#block(width: 100%, sticky: true)[\n");
      out.push_str("]\n");
    }
    out.push_str(CAPTION);
  }

  pub fn render(&mut self, out: &mut String, html: &str) -> Result<()> {
    match html.trim() {
      "<sup>" => out.push_str("#super["),
      "</sup>" => out.push(']'),
      "<em>" if self.rust_book => out.push_str("#emph["),
      "<code>" if self.rust_book => out.push_str(MONO),
      "<kbd>" if self.rust_book => {
        write!(
          out,
          "#box(inset: 2pt, radius: 2pt, stroke: 0.5pt + luma(180))[{MONO}"
        )?;
      }
      "</kbd>" if self.rust_book => out.push_str("]]"),
      "</code>" | "</em>" if self.rust_book => out.push(']'),
      "</span>" if self.styled_span => {
        self.styled_span = false;
        out.push(']');
      }
      "</Listing>" if self.rust_book => {
        if let Some(caption) = self.listing_caption.take() {
          self.start_caption(out);
          writeln!(out, "{caption}]\n")?;
        }
      }
      _ => self.fragment(out, html)?,
    }
    Ok(())
  }

  fn fragment(&mut self, out: &mut String, html: &str) -> Result<()> {
    let dom = parse_fragment(
      RcDom::default(),
      Default::default(),
      QualName::new(None, ns!(html), local_name!("body")),
      vec![],
      false,
    )
    .one(html);
    if let Some(root) = dom.document.children.borrow().first() {
      for node in root.children.borrow().iter() {
        self.element(out, node)?;
      }
    }
    Ok(())
  }

  fn element(&mut self, out: &mut String, node: &Node) -> Result<()> {
    let NodeData::Element { name, attrs, .. } = &node.data else {
      return Ok(());
    };
    let attrs = attrs.borrow();
    let attr = |key: &str| {
      attrs
        .iter()
        .find(|a| &*a.name.local == key)
        .map(|a| &*a.value)
    };

    match &*name.local {
      "img" => {
        if let Some(src) = attr("src") {
          let start = out.len();
          copy_asset(self.ctx, src.as_ref(), src.as_ref())?;
          let width = match attr("style").and_then(width_percent) {
            Some(percent) => format!(", width: {percent}%"),
            // The book's CSS gives the Ferris legend a width of 100px.
            None if self.rust_book && attr("class") == Some("ferris-explain") => {
              ", width: 75pt".to_owned()
            }
            None => String::new(),
          };
          let alt = attr("alt")
            .map(|text| format!(", alt: {text:?}"))
            .unwrap_or_default();
          let image = format!("image({src:?}{width}{alt})");
          if self.rust_book && src.ends_with(".svg") && !src.starts_with("img/ferris/") {
            // Graphviz sizes the labels for Times. Typst ignores generic SVG
            // font families and would otherwise use the book's body font.
            writeln!(out, "#figure(text(font: \"Libertinus Serif\", {image}))")?;
          } else {
            writeln!(out, "#figure({image})")?;
          }
          self.remember_block(start..out.len());
        }
      }
      "pre" => {
        let code = text_content(node, false);
        let fence = fence_for(&code);
        writeln!(out, "{fence}\n{}\n{fence}", code.trim_matches('\n'))?;
      }
      "figcaption" => {
        let caption = markdown_to_typst(&text_content(node, true));
        self.start_caption(out);
        writeln!(out, "{}]\n", caption.trim_end())?;
      }
      "figure" => {
        for child in node.children.borrow().iter() {
          self.element(out, child)?;
        }
      }
      _ if !self.rust_book => {}
      "span" => {
        match attr("class") {
          Some("filename" | "file-name") => out.push_str(FILENAME),
          Some("caption") => self.start_caption(out),
          _ => return Ok(()),
        };
        // Inline spans are split into separate events by pulldown-cmark.
        if node.children.borrow().is_empty() {
          self.styled_span = true;
        } else {
          let content = markdown_to_typst(&text_content(node, true));
          writeln!(out, "{}]", content.trim_end())?;
        }
      }
      "listing" => {
        // The official trpl-listing preprocessor skips third-party renderers.
        let (filename, listing, separator) =
          if super::book_language(self.ctx).eq_ignore_ascii_case("zh") {
            ("文件名：", "示例", "：")
          } else {
            ("Filename: ", "Listing", ": ")
          };
        if let Some(file) = attr("file-name") {
          writeln!(
            out,
            "{FILENAME}{}]\n",
            escape_typst_text(&format!("{filename}{file}"))
          )?;
        }
        let caption = attr("caption").map(markdown_to_typst);
        self.listing_caption = match (attr("number"), caption) {
          (Some(n), Some(text)) => Some(format!("{listing} {n}{separator}{}", text.trim_end())),
          (Some(n), None) => Some(format!("{listing} {n}")),
          (None, text) => text,
        };
      }
      "a" => {
        // Preserve links to older section names after a heading is renamed.
        if let Some(id) = attr("id") {
          writeln!(
            out,
            "#metadata(none) #label({:?})",
            pdf_id(&format!("{}.html-{id}", self.chapter))
          )?;
        }
      }
      _ => {}
    }
    Ok(())
  }
}

fn width_percent(style: &str) -> Option<u8> {
  style.split(';').find_map(|rule| {
    let (property, value) = rule.split_once(':')?;
    if property.trim() != "width" {
      return None;
    }
    value
      .trim()
      .strip_suffix('%')?
      .parse()
      .ok()
      .filter(|p| (1..=100).contains(p))
  })
}

/// Captions can mix Markdown with HTML, including entity-escaped generics.
fn text_content(node: &Node, inline: bool) -> String {
  let mut text = String::new();
  for child in node.children.borrow().iter() {
    match &child.data {
      NodeData::Text { contents } => text.push_str(&contents.borrow()),
      NodeData::Element { name, .. } => {
        let marker = match &*name.local {
          "code" if inline => "`",
          "em" if inline => "*",
          "strong" if inline => "**",
          _ => "",
        };
        text.push_str(marker);
        text.push_str(&text_content(child, inline));
        text.push_str(marker);
      }
      _ => {}
    }
  }
  text
}
