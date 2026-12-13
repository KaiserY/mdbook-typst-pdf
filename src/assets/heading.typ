// Typst builds the outline and PDF bookmarks from the original heading body.
// Substitute the Markdown only while displaying that same heading on the page.
#let mdbook-heading(level, depth, body, id, title: none) = {
  // Compensate for Typst's default heading sizes when SUMMARY.md and Markdown differ.
  let scale(n) = if n == 1 { 1.4 } else if n == 2 { 1.2 } else { 1 }
  show heading: set text(size: scale(depth) / scale(level) * 1em)

  if title == none {
    [#heading(level: level, depth: depth, outlined: false, bookmarked: false, body) #label(id)]
  } else {
    show heading: it => {
      show <mdbook-title>: _ => body
      it
    }
    [#heading(level: level, depth: depth, numbering: none, outlined: true, bookmarked: true)[#text(title)<mdbook-title>] #label(id)]
  }
}
