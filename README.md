# mdbook-typst-pdf

[中文版说明](README-cn.md)

A [mdBook](https://github.com/rust-lang/mdBook) backend for generate pdf (through [typst](https://github.com/typst/typst)).

For now the primary use case is convert [Rust 程序设计语言 简体中文版](https://kaisery.github.io/trpl-zh-cn) to PDF. It should work for other mdbook project, if not welcome to fire an issue.

## `mdBook` version

|`mdbook-typst-pdf`|`mdBook`|
|:-:|:-:|
|`0.8.0`|`0.5.4`|
|`0.7.3`|`0.5.2`|
|`0.7.2`|`0.5.2`|
|`0.7.1`|`0.5.2`|
|`0.7.0`|`0.5.2`|
|`0.6.3`|`0.4.51`|

## Installation

- `cargo install mdbook-typst-pdf`
- Or download from [releases](https://github.com/KaiserY/mdbook-typst-pdf/releases)

## Usage

Add follow `[output.typst-pdf]` section to `book.toml` then `mdbook build`

```toml
[book]
...

[output.html]
...

[output.typst-pdf]
pdf = true # false for generate typ file only
custom-template = "template.typ" # filename for custom typst template for advanced styling
section-number = true # include chapter numbers in the table of contents and PDF bookmarks
chapter-no-pagebreak = true # true for not add pagebreak after chapter
rust-book = true # true for enabling rust book specific parsing
enable-math = true # true for enabling math parsing
```

## Custom template

See [the default template](src/assets/template.typ) for a working example. The renderer recognizes three placeholders.

- `MDBOOK_TYPST_PDF_TITLE` for title
- `MDBOOK_TYPST_PDF_LANGUAGE` for the primary language code from `book.language` (e.g. `zh` for `zh-CN`)
- `/**** MDBOOK_TYPST_PDF_PLACEHOLDER ****/` for content

The first Markdown heading in each chapter is the destination for its PDF
bookmark and table of contents entry. Both use the chapter name and hierarchy
from `SUMMARY.md`. The page keeps the Markdown heading and its inline formatting.
In a custom template, use `heading.where(depth: 2)` to style Markdown
`##` headings or `heading.where(level: 2)` to style the second logical level.
PDF destination names use percent encoding for non-ASCII characters.

## Rust Book

Enable `rust-book = true` for the official Rust Book or its Chinese translation.
The PDF renderer handles `<Listing>` directly, along with translated captions in
`<figcaption>` and `<span class="caption">`. Set `book.language = "zh-CN"`
to generate Chinese filenames and listing labels. The official HTML
preprocessors can keep their default renderer settings.

PDF generation uses Typst's Rust libraries and bundled fonts. Install the
system fonts named in your template for other scripts, including Chinese.
Local images and imports resolve relative to the generated `.typ` file.
Typst package imports are disabled.

## Demo PDF

[Rust 程序设计语言 简体中文版.pdf](https://kaisery.github.io/trpl-zh-cn/Rust%20%E7%A8%8B%E5%BA%8F%E8%AE%BE%E8%AE%A1%E8%AF%AD%E8%A8%80%20%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87%E7%89%88.pdf)

## Related projects

- https://github.com/typst/typst
- https://github.com/rust-lang/mdBook
- https://github.com/lbeckman314/mdbook-latex
- https://github.com/LegNeato/mdbook-typst
