//! Takes what is in areas out of page 1 and saves a new file. The arguments are those of `karya-pdf edit`, so that
//! `tools/check_redaction.py --binary` runs with it: `redact edit OUT unlock cover=none redact=1:L,T,R,B FILE`.
use karya_pdf_native::{NewFile, Rect};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, _, out, .., marks, file] = &args[..] else { panic!("redact edit OUT redact=1:LEFT,TOP,RIGHT,BOTTOM FILE") };
    let v: Vec<f32> = marks.trim_start_matches("redact=1:").split(',').map(|n| n.parse().expect("a number")).collect();
    let areas: Vec<Rect> = v.chunks_exact(4).map(|v| Rect { x0: v[0], y0: v[1], x1: v[2], y1: v[3] }).collect();
    let fail = |why: String| -> ! {
        eprintln!("{why}");
        std::process::exit(1)
    };
    let pdf = Pdf::new(std::fs::read(file).expect("a file to read")).unwrap_or_else(|e| fail(format!("{e:?}")));
    let new = NewFile::new().all(&pdf).unlock().redact(&pdf, 0, &areas, None, &InterpreterSettings::default()).save().unwrap_or_else(|e| fail(format!("{e:?}")));
    std::fs::write(out, new).expect("a place to write to");
}
