use std::path::Path;

use anyhow::{Context, Result};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::datetime::Time;
use typst_kit::diagnostics::DiagnosticWorld;
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::{self, FontStore};

/// The generated Typst file and its assets share the mdBook output directory.
pub struct BookWorld {
  main: FileId,
  library: LazyHash<Library>,
  fonts: FontStore,
  files: FileStore<ProjectFiles>,
  time: Time,
}

impl BookWorld {
  pub fn new(input: &Path) -> Result<Self> {
    let root = input.parent().context("missing Typst project root")?;
    let path = VirtualPath::virtualize(root, input)?;
    let mut fonts = FontStore::new();
    fonts.extend(fonts::system());
    fonts.extend(fonts::embedded());

    Ok(Self {
      main: RootedPath::new(VirtualRoot::Project, path).intern(),
      library: LazyHash::new(Library::default()),
      fonts,
      files: FileStore::new(ProjectFiles(FsRoot::new(root.to_owned()))),
      time: Time::system(),
    })
  }
}

impl World for BookWorld {
  fn library(&self) -> &LazyHash<Library> {
    &self.library
  }

  fn book(&self) -> &LazyHash<FontBook> {
    self.fonts.book()
  }

  fn main(&self) -> FileId {
    self.main
  }

  fn source(&self, id: FileId) -> FileResult<Source> {
    self.files.source(id)
  }

  fn file(&self, id: FileId) -> FileResult<Bytes> {
    self.files.file(id)
  }

  fn font(&self, index: usize) -> Option<Font> {
    self.fonts.font(index)
  }

  fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
    self.time.today(offset)
  }
}

impl DiagnosticWorld for BookWorld {
  fn name(&self, id: FileId) -> String {
    id.vpath().get_without_slash().to_owned()
  }
}

/// Only read local project files. Package imports remain disabled.
struct ProjectFiles(FsRoot);

impl FileLoader for ProjectFiles {
  fn load(&self, id: FileId) -> FileResult<Bytes> {
    match id.root() {
      VirtualRoot::Project => self.0.load(id.vpath()),
      VirtualRoot::Package(_) => Err(FileError::Other(Some(
        "package imports are not supported in this build".into(),
      ))),
    }
  }
}
