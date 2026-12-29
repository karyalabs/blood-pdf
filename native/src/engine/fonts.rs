//! The computer's own fonts, for letters that neither the file nor the fonts built in have. Only the program that uses the engine knows
//! where to look for them.
use hayro_interpret::InterpreterSettings;
use hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery, Script};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Finds the first of several font files, whose names are split by `|`.
pub type Finder = fn(&str) -> Option<FontData>;

static FINDER: OnceLock<Finder> = OnceLock::new();
/// What was found, by the place in [`FILES`]. A font stays, as it is likely to be wanted again; it is a mapped file, not a copy, where the
/// system can do that.
static FOUND: Mutex<Option<HashMap<usize, Option<FontData>>>> = Mutex::new(None);

/// Has every document look for fonts with `finder`. The first one stays.
pub fn look_with(finder: Finder) { let _ = FINDER.set(finder); }

pub fn settings() -> InterpreterSettings {
    let mut settings = InterpreterSettings::default();
    let built_in = settings.font_resolver.clone();
    settings.font_resolver = Arc::new(move |query| match query {
        FontQuery::Fallback(q) if q.script.is_some() => Some((find(slot(q))?, 0)),
        _ => built_in(query),
    });
    settings
}

fn find(slot: usize) -> Option<FontData> {
    let finder = FINDER.get()?;
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    found.get_or_insert_default().entry(slot).or_insert_with(|| finder(FILES[slot])).clone()
}

fn slot(q: &FallbackFontQuery) -> usize {
    let family = if q.is_fixed_pitch { 8 } else if q.is_serif { 4 } else { 0 };
    match q.script {
        Some(Script::Japanese) => 12,
        Some(Script::Simplified) => 13,
        Some(Script::Traditional) => 14,
        Some(Script::Korean) => 15,
        _ => family + usize::from(q.is_bold) + 2 * usize::from(q.is_italic),
    }
}

/// File names, best first, on macOS, Windows, Linux and Android: sans-serif, serif and typewriter fonts, each plain, bold, italic and both,
/// then Japanese, simplified and traditional Chinese, and Korean.
const FILES: [&str; 16] = [
    "Arial.ttf|LiberationSans-Regular.ttf|NimbusSans-Regular.otf|NimbusSans-Regular.t1|Roboto-Regular.ttf|DejaVuSans.ttf",
    "Arial Bold.ttf|arialbd.ttf|LiberationSans-Bold.ttf|NimbusSans-Bold.otf|NimbusSans-Bold.t1|DejaVuSans-Bold.ttf|Roboto-Regular.ttf",
    "Arial Italic.ttf|ariali.ttf|LiberationSans-Italic.ttf|NimbusSans-Italic.otf|NimbusSans-Italic.t1|DejaVuSans-Oblique.ttf|DejaVuSans.ttf|Roboto-Regular.ttf",
    "Arial Bold Italic.ttf|arialbi.ttf|LiberationSans-BoldItalic.ttf|NimbusSans-BoldItalic.otf|NimbusSans-BoldItalic.t1|DejaVuSans-BoldOblique.ttf|DejaVuSans-Bold.ttf|Roboto-Regular.ttf",
    "Times New Roman.ttf|times.ttf|LiberationSerif-Regular.ttf|NimbusRoman-Regular.otf|NimbusRoman-Regular.t1|NotoSerif-Regular.ttf|DejaVuSerif.ttf",
    "Times New Roman Bold.ttf|timesbd.ttf|LiberationSerif-Bold.ttf|NimbusRoman-Bold.otf|NimbusRoman-Bold.t1|NotoSerif-Bold.ttf|DejaVuSerif-Bold.ttf",
    "Times New Roman Italic.ttf|timesi.ttf|LiberationSerif-Italic.ttf|NimbusRoman-Italic.otf|NimbusRoman-Italic.t1|NotoSerif-Italic.ttf|DejaVuSerif.ttf",
    "Times New Roman Bold Italic.ttf|timesbi.ttf|LiberationSerif-BoldItalic.ttf|NimbusRoman-BoldItalic.otf|NimbusRoman-BoldItalic.t1|NotoSerif-BoldItalic.ttf|DejaVuSerif-Bold.ttf",
    "Courier New.ttf|cour.ttf|LiberationMono-Regular.ttf|NimbusMonoPS-Regular.otf|NimbusMonoPS-Regular.t1|DroidSansMono.ttf|DejaVuSansMono.ttf",
    "Courier New Bold.ttf|courbd.ttf|LiberationMono-Bold.ttf|NimbusMonoPS-Bold.otf|NimbusMonoPS-Bold.t1|DejaVuSansMono-Bold.ttf|DroidSansMono.ttf",
    "Courier New Italic.ttf|couri.ttf|LiberationMono-Italic.ttf|NimbusMonoPS-Italic.otf|NimbusMonoPS-Italic.t1|DejaVuSansMono.ttf|DroidSansMono.ttf",
    "Courier New Bold Italic.ttf|courbi.ttf|LiberationMono-BoldItalic.ttf|NimbusMonoPS-BoldItalic.otf|NimbusMonoPS-BoldItalic.t1|DejaVuSansMono-Bold.ttf|DroidSansMono.ttf",
    "Hiragino Sans GB.ttc|YuGothR.ttc|meiryo.ttc|msgothic.ttc|NotoSansCJK-Regular.ttc|NotoSansCJKjp-Regular.otf|ipaexg.ttf|ipag.ttf|wqy-zenhei.ttc|DroidSansFallbackFull.ttf|DroidSansFallback.ttf|Arial Unicode.ttf",
    "Hiragino Sans GB.ttc|STHeiti Light.ttc|msyh.ttc|simsun.ttc|NotoSansCJK-Regular.ttc|NotoSansCJKsc-Regular.otf|wqy-microhei.ttc|wqy-zenhei.ttc|DroidSansFallbackFull.ttf|DroidSansFallback.ttf|Arial Unicode.ttf",
    "STHeiti Light.ttc|msjh.ttc|mingliu.ttc|NotoSansCJK-Regular.ttc|NotoSansCJKtc-Regular.otf|wqy-microhei.ttc|wqy-zenhei.ttc|DroidSansFallbackFull.ttf|DroidSansFallback.ttf|Arial Unicode.ttf",
    "AppleSDGothicNeo.ttc|malgun.ttf|gulim.ttc|NotoSansCJK-Regular.ttc|NotoSansCJKkr-Regular.otf|NanumGothic.ttf|UnDotum.ttf|wqy-zenhei.ttc|DroidSansFallbackFull.ttf|Arial Unicode.ttf",
];
