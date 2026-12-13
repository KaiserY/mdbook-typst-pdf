#let body-size = 11pt
#set text(
  size: body-size,
  lang: "MDBOOK_TYPST_PDF_LANGUAGE",
  font: (
    "Noto Sans",
    "Noto Sans SC",
    "Noto Sans CJK KR",
    "Noto Sans Thai",
    "Noto Sans Arabic",
    "Noto Sans Hebrew",
    "Noto Sans Devanagari",
    "Noto Color Emoji",
  ),
)

// Keep spacing tied to the Markdown depth when the bookmark level differs.
#show heading: set block(above: 1.44 * body-size, below: 0.75 * body-size)
#show heading.where(depth: 1): set block(above: 1.8 * body-size)

#show link: underline

#show raw.where(block: true): block.with(
  width: 100%,
  fill: luma(240),
  inset: 10pt,
  radius: 4pt,
)

#show quote.where(block: true): block.with(
  width: 100%,
  fill: rgb("#f1f6f9"),
  inset: 10pt,
  radius: 4pt,
)

#set page(
  header: context {
    if counter(page).get().first() > 1 [
      MDBOOK_TYPST_PDF_TITLE
    ]
  },
  footer: context {
    if counter(page).get().first() > 1 [
      #counter(page).display(
        "1/1",
        both: true,
      )
    ]
  },
)

#align(center, text(17pt)[
  *MDBOOK_TYPST_PDF_TITLE*
])

#pagebreak()
#outline(depth: 2, indent: 1em)
#pagebreak()

/**** MDBOOK_TYPST_PDF_PLACEHOLDER ****/
