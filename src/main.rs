mod convert;
mod export;
mod world;

use std::{fs, io};

use anyhow::{Context, Result};
use mdbook_renderer::RenderContext;
use serde::Deserialize;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Config {
  pub pdf: bool,
  pub custom_template: Option<String>,
  pub section_number: bool,
  pub chapter_no_pagebreak: bool,
  pub rust_book: bool,
  pub enable_math: bool,
}

fn main() -> Result<()> {
  tracing_subscriber::registry()
    .with(
      tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "mdbook_typst_pdf=info,typst=error".into()),
    )
    .with(tracing_subscriber::fmt::layer())
    .init();

  let ctx = RenderContext::from_json(io::stdin().lock())?;
  render(&ctx)
}

fn render(ctx: &RenderContext) -> Result<()> {
  let cfg: Config = ctx.config.get("output.typst-pdf")?.unwrap_or_default();
  let template = if let Some(custom_template) = &cfg.custom_template {
    let path = ctx.root.join(custom_template);
    fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?
  } else {
    include_str!("assets/template.typ").to_owned()
  };

  let typst = convert::convert_typst(ctx, &cfg, &template)?;
  let title = ctx.config.book.title.as_deref().unwrap_or("book");
  let input = ctx.destination.join(title).with_extension("typ");
  fs::create_dir_all(&ctx.destination)?;
  fs::write(&input, typst).with_context(|| format!("failed to write {}", input.display()))?;

  if cfg.pdf {
    export::export_pdf(&input)?;
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use mdbook_renderer::book::{Book, BookItem, Chapter, SectionNumber};
  use mdbook_renderer::config::Config as MdConfig;
  use std::path::Path;

  fn context(root: &Path, markdown: &str) -> RenderContext {
    let mut config = MdConfig::default();
    config.book.title = Some("测试".into());
    config.set("output.typst-pdf.rust-book", true).unwrap();
    let mut book = Book::new();
    book.push_item(Chapter::new(
      "Example",
      markdown.into(),
      "example.md",
      vec![],
    ));
    RenderContext::new(root, book, config, root.join("out"))
  }

  #[test]
  fn writes_typst_without_requesting_pdf() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut ctx = context(dir.path(), "# Example\n\nText");
    ctx.config.book.language = Some("zh-CN".into());
    render(&ctx)?;
    let source = fs::read_to_string(ctx.destination.join("测试.typ"))?;
    assert!(source.contains("Text"));
    assert!(source.contains(r#"lang: "zh""#));
    assert!(!ctx.destination.join("测试.pdf").exists());
    Ok(())
  }

  #[test]
  fn reports_missing_template_placeholder() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let ctx = context(dir.path(), "# Heading");
    let error = convert::convert_typst(&ctx, &Config::default(), "short").unwrap_err();
    assert!(error.to_string().contains("MDBOOK_TYPST_PDF_PLACEHOLDER"));
    Ok(())
  }

  #[test]
  fn chapter_bookmarks_share_the_visible_heading_and_its_fragment() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut ctx = context(dir.path(), "# Parent\n\n# Interlude\n");
    let BookItem::Chapter(parent) = &mut ctx.book.items[0] else {
      unreachable!();
    };
    parent.number = Some(SectionNumber::new([1]));
    let mut child = Chapter::new(
      r#"Summary "one" #1"#,
      "### Visible `code`\n\n[Chapter](child.md) and [heading](#visible-code)".into(),
      "child.md",
      vec!["Example".into()],
    );
    child.number = Some(SectionNumber::new([1, 1]));
    parent.sub_items.push(child.into());
    ctx.config.set("output.typst-pdf.pdf", true)?;
    ctx
      .config
      .set("output.typst-pdf.chapter-no-pagebreak", true)?;
    ctx
      .config
      .set("output.typst-pdf.custom-template", "test.typ")?;

    for numbered in [false, true] {
      ctx
        .config
        .set("output.typst-pdf.section-number", numbered)?;
      let prefix = if numbered { "1.1. " } else { "" };
      let template = r#"
#show heading: it => block[Custom #it.body]
#show raw: it => [#metadata(it.text) <visible-code>#it]
/**** MDBOOK_TYPST_PDF_PLACEHOLDER ****/
#context {
  let hs = query(heading)
  assert.eq(hs.map(h => h.level), (1, 2, 2))
  assert.eq(hs.map(h => h.depth), (1, 1, 3))
  assert.eq(hs.map(h => h.bookmarked), (true, false, true))
  assert.eq(hs.map(h => h.outlined), (true, false, true))
  let child = hs.last()
  assert.eq(child.body.text, "PREFIXSummary \"one\" #1")
  assert.eq(query(<visible-code>).map(m => m.value), ("code",))
  assert.eq(child.label, <child.html-visible-code>)
  assert.eq(child.location().position(), locate(<child.html>).position())
}
"#;
      fs::write(
        dir.path().join("test.typ"),
        template.replace("PREFIX", prefix),
      )?;
      render(&ctx)?;
    }
    Ok(())
  }

  #[test]
  fn preserves_translated_listings_and_ferris_legend() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let ctx = context(
      dir.path(),
      r#"<span class="filename">文件名：src/main.rs</span>

```rust
fn main() {}
```

<span class="caption">示例 1-1：调用 `main`</span>

| Ferris | 含义 |
| --- | --- |
| <img class="ferris-explain" alt="问号" src="icon.svg" /> | 无法编译 |
"#,
    );
    fs::create_dir_all(ctx.source_dir())?;
    fs::write(ctx.source_dir().join("icon.svg"), "<svg/>")?;
    render(&ctx)?;
    let source = fs::read_to_string(ctx.destination.join("测试.typ"))?;
    assert!(source.contains("[文件名：src/main.rs]"));
    assert!(source.contains("#block(width: 100%, sticky: true)[\n```rust"));
    assert!(source.contains(r#"[示例 1-1：调用 #raw("main")/**/]"#));
    assert!(source.contains("table.header("));
    assert!(source.contains(r#"image("icon.svg", width: 75pt, alt: "问号")"#));
    Ok(())
  }

  #[test]
  fn localizes_rust_book_listings_from_language() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut ctx = context(
      dir.path(),
      r#"<Listing number="16-7" caption='发送 `"hi"`' file-name="src/main.rs">

```rust
fn main() {}
```

</Listing>"#,
    );
    ctx.config.book.language = Some("zh-CN".into());
    render(&ctx)?;
    let typ = fs::read_to_string(ctx.destination.join("测试.typ"))?;
    assert!(typ.contains("文件名：src/main.rs"));
    assert!(typ.contains("示例 16-7：发送 #raw("));
    assert!(!typ.contains("Listing "));
    Ok(())
  }

  #[test]
  fn compiles_rust_book_with_local_assets_and_links() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut ctx = context(
      dir.path(),
      r#"# Example

<a id="old-name"></a>

## New name

[Old](example.md#old-name) and [std](../std/index.html#modules)

<Listing number="1-1" file-name="src/main.rs" caption="Print `Hello`">

```rust
# fn hidden() {}
fn main() {}
```

</Listing>

<figure>

<img src="img/test.svg" style="width: 50%;" />

<figcaption>图 1-1：`Box` 和 <code>Vec&lt;T&gt;</code></figcaption>

</figure>

<pre><code>match <em>VALUE</em> {
    <em>PATTERN</em> =&gt; <em>RESULT</em>
}</code></pre>
"#,
    );
    fs::create_dir_all(ctx.source_dir().join("img"))?;
    fs::write(
      ctx.source_dir().join("img/test.svg"),
      r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#,
    )?;
    fs::write(
      dir.path().join("custom.typ"),
      "#set text(font: \"Libertinus Serif\")\n/**** MDBOOK_TYPST_PDF_PLACEHOLDER ****/",
    )?;
    ctx
      .config
      .set("output.typst-pdf.custom-template", "custom.typ")?;
    ctx.config.set("output.typst-pdf.pdf", true)?;
    render(&ctx)?;
    let typ = fs::read_to_string(ctx.destination.join("测试.typ"))?;
    assert!(typ.contains("Filename: src/main.rs"));
    assert!(typ.contains(r#"Listing 1-1: Print #raw("Hello")"#));
    assert!(typ.contains(r#"#link("https://doc.rust-lang.org/std/index.html#modules")"#));
    assert!(typ.contains(r#"#link(label("example.html-old-name"))"#));
    assert!(!typ.contains("hidden()"));
    assert!(typ.contains(r#"image("img/test.svg", width: 50%)"#));
    assert!(typ.contains(r#"图 1-1：#raw("Box")/**/ 和 #raw("Vec<T>")"#));
    assert!(typ.contains("match VALUE {\n    PATTERN => RESULT\n}"));
    assert!(fs::read(ctx.destination.join("测试.pdf"))?.starts_with(b"%PDF-"));
    Ok(())
  }
}
