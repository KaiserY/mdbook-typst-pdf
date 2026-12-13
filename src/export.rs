use std::fs;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use chrono::{Datelike, Local, Timelike};
use typst::diag::Warned;
use typst::foundations::Datetime;
use typst_kit::diagnostics::termcolor::{ColorChoice, StandardStream};
use typst_kit::diagnostics::{DiagnosticFormat, emit};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, Timestamp};

use crate::world::BookWorld;

pub fn export_pdf(input: &Path) -> Result<()> {
  let world = BookWorld::new(input)?;
  let start = Instant::now();
  tracing::info!("Starting compilation");

  let Warned { output, warnings } = typst::compile::<PagedDocument>(&world);
  let output = output.and_then(|document| {
    let options = PdfOptions {
      timestamp: local_timestamp(),
      ..Default::default()
    };
    typst_pdf::pdf(&document, &options)
  });

  let errors = output.as_ref().err().into_iter().flatten();
  emit(
    &mut StandardStream::stderr(ColorChoice::Auto),
    &world,
    warnings.iter().chain(errors),
    DiagnosticFormat::Human,
  )
  .context("failed to print Typst diagnostics")?;

  let pdf = output.map_err(|_| anyhow!("failed to compile {}", input.display()))?;
  let path = input.with_extension("pdf");
  fs::write(&path, pdf).with_context(|| format!("failed to write {}", path.display()))?;
  tracing::info!("Compilation succeeded in {:?}", start.elapsed());
  Ok(())
}

fn local_timestamp() -> Option<Timestamp> {
  let now = Local::now();
  let datetime = Datetime::from_ymd_hms(
    now.year(),
    now.month() as u8,
    now.day() as u8,
    now.hour() as u8,
    now.minute() as u8,
    now.second() as u8,
  )?;
  Timestamp::new_local(datetime, now.offset().local_minus_utc() / 60)
}
