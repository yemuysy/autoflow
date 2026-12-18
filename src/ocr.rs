use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
#[cfg(windows)]
use windows::{
    core::{Interface, Result, HSTRING},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat},
    Media::Ocr::OcrEngine,
    Storage::{
        FileAccessMode, StorageFile,
        Streams::{IRandomAccessStream, InMemoryRandomAccessStream},
    },
};

#[cfg(windows)]
fn read_image(engine: &OcrEngine, stream: &IRandomAccessStream) -> Result<String> {
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(stream)?.join()?;
    let max = OcrEngine::MaxImageDimension()?;
    if decoder.PixelWidth()? > max || decoder.PixelHeight()? > max {
        return Ok(String::new());
    }
    let image = decoder
        .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?
        .join()?;
    let lines = engine.RecognizeAsync(&image)?.join()?.Lines()?;
    let mut text = String::new();
    for line in lines {
        text.push_str(&line.Text()?.to_string());
        text.push('\n');
    }
    Ok(text)
}
#[cfg(windows)]
pub fn extract(path: &Path, pdf: bool, stop: &AtomicBool) -> Result<Vec<String>> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
    let engine = Language::CreateLanguage(&HSTRING::from("zh-Hans-CN"))
        .and_then(|l| OcrEngine::TryCreateFromLanguage(&l))
        .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())?;
    if !pdf {
        return Ok(vec![read_image(
            &engine,
            &file.OpenAsync(FileAccessMode::Read)?.join()?,
        )?]);
    }
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let mut pages = Vec::new();
    for i in 0..doc.PageCount()?.min(30) {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let page = doc.GetPage(i)?;
        let stream: IRandomAccessStream = InMemoryRandomAccessStream::new()?.cast()?;
        let options = PdfPageRenderOptions::new()?;
        let size = page.Size()?;
        let scale = (2400.0 / size.Width.max(size.Height)).min(2.5);
        options.SetDestinationWidth((size.Width * scale) as u32)?;
        options.SetDestinationHeight((size.Height * scale) as u32)?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?
            .join()?;
        pages.push(read_image(&engine, &stream)?);
        page.Close()?;
    }
    Ok(pages)
}
#[cfg(not(windows))]
pub fn extract(path: &Path, pdf: bool, stop: &AtomicBool) -> std::io::Result<Vec<String>> {
    use std::process::Command;
    if stop.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }
    let out = if pdf {
        Command::new("pdftotext")
            .args(["-l", "30"])
            .arg(path)
            .arg("-")
            .output()?
    } else {
        Command::new("tesseract")
            .arg(path)
            .args(["stdout", "-l", "chi_sim+eng"])
            .output()?
    };
    if !out.status.success() {
        return Err(std::io::Error::other("ocr"));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\u{c}')
        .take(30)
        .map(String::from)
        .collect())
}
