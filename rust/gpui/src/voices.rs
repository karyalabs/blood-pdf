//! The voices that the system has, for reading aloud: `say` on macOS, Windows' own speech, and Speech Dispatcher or eSpeak on Linux. They
//! run on this computer, and the text goes to them through a pipe: not through a shell, and not where other programs could list it.
//! A host with voices of its own implements [`Speaker`].

use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Mutex, MutexGuard, OnceLock},
    time::Duration,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    pub name: String,
    /// Such as `en-US`.
    pub lang: String,
}

/// Something to say.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Speech {
    /// On one line.
    pub text: String,
    /// The name of the voice that the reader chose. It counts as long as it speaks the text's language.
    pub voice: Option<String>,
    /// Such as `en-US` or `hi`; empty when nobody knows.
    pub lang: String,
    /// 1 is how fast the system speaks by itself.
    pub speed: f32,
}

/// Dropping it ends what is being said.
pub trait Speaking: Send {}

/// What reads aloud. Its calls are quick; the work is done elsewhere.
pub trait Speaker: Send + Sync {
    /// The voices there are. May take a while, so not for the thread that draws a window.
    fn voices(&self) -> Vec<Voice>;
    /// Says `speech`, and calls `done` from any thread once all of it was heard, or with why it could not be. What was said before is over,
    /// or comes to its end first.
    fn speak(&self, speech: Speech, done: Box<dyn FnOnce(Result<(), String>) + Send>) -> Box<dyn Speaking>;
}

/// The system's own voices.
#[derive(Default, Clone)]
pub struct SystemVoices(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// Only one thread speaks at a time. On Windows the program that speaks stays, since it takes long to start.
    turn: Mutex<Option<Helper>>,
    voices: OnceLock<Vec<Voice>>,
    program: OnceLock<Option<Program>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Program { Say, Windows, Dispatcher, Espeak(&'static str) }

/// What is being said, for the thread that waits for its end and for whoever ends it.
#[derive(Default)]
struct Current {
    stop: AtomicBool,
    /// The program at it, and whether a service speaks for it.
    child: Mutex<Option<(Child, bool)>>,
}

impl Current {
    fn child(&self) -> MutexGuard<'_, Option<(Child, bool)>> { self.child.lock().unwrap_or_else(|e| e.into_inner()) }

    /// At once, not when the thread next looks: the app may be about to quit.
    fn end(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let mut slot = self.child();
        let Some((mut child, service)) = slot.take() else { return };
        let _ = child.kill();
        let _ = child.wait();
        // The service would go on. The thread waits until it has been told, so that this does not end what is said next.
        if service { *slot = quiet("spd-say").arg("-S").stdout(Stdio::null()).spawn().ok().map(|c| (c, false)); }
    }

    /// `None` when it was ended.
    fn wait(&self) -> io::Result<Option<(ExitStatus, Child)>> {
        loop {
            let mut slot = self.child();
            if self.stop.load(Ordering::Relaxed) {
                let telling = slot.take();
                drop(slot);
                if let Some((mut child, _)) = telling { let _ = child.wait(); }
                return Ok(None);
            }
            let Some((child, _)) = &mut *slot else { return Ok(None) };
            if let Some(status) = child.try_wait()? { return Ok(slot.take().map(|c| (status, c.0))); }
            drop(slot);
            std::thread::sleep(LOOK);
        }
    }
}

struct Stop(Arc<Current>);

impl Speaking for Stop {}

impl Drop for Stop {
    fn drop(&mut self) { self.0.end(); }
}

/// How often a thread that waits looks whether it should stop.
const LOOK: Duration = Duration::from_millis(15);

impl Speaker for SystemVoices {
    fn voices(&self) -> Vec<Voice> { self.0.voices().clone() }

    fn speak(&self, speech: Speech, done: Box<dyn FnOnce(Result<(), String>) + Send>) -> Box<dyn Speaking> {
        let (current, shared) = (Arc::<Current>::default(), self.0.clone());
        let stop = Stop(current.clone());
        std::thread::spawn(move || done(shared.speak(&speech, &current).map_err(|e| e.to_string())));
        Box::new(stop)
    }
}

impl Shared {
    fn program(&self) -> Option<Program> {
        *self.program.get_or_init(|| {
            if cfg!(target_os = "macos") { return Some(Program::Say); }
            if cfg!(windows) { return Some(Program::Windows); }
            let there = |name: &str| quiet(name).arg("--version").stdout(Stdio::null()).status().is_ok_and(|s| s.success());
            if there("spd-say") { return Some(Program::Dispatcher); }
            ["espeak-ng", "espeak"].into_iter().find(|p| there(p)).map(Program::Espeak)
        })
    }

    fn voices(&self) -> &Vec<Voice> {
        self.voices.get_or_init(|| {
            let ask = |mut c: Command| c.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            let with = |name: &str, args: &[&str]| { let mut c = quiet(name); c.args(args); c };
            let mut all = match self.program() {
                Some(Program::Say) => of_say(&ask(with("say", &["-v", "?"]))),
                Some(Program::Windows) => of_windows(&ask(with("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", LIST]))),
                Some(Program::Dispatcher) => of_dispatcher(&ask(with("spd-say", &["-L"]))),
                Some(Program::Espeak(name)) => of_espeak(&ask(with(name, &["--voices"]))),
                None => Vec::new(),
            };
            // Voices for fun would else be the first that a language has.
            all.sort_by_key(|v| ODD.contains(&v.name.as_str()));
            all
        })
    }

    fn speak(&self, speech: &Speech, now: &Current) -> io::Result<()> {
        let mut helper = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        if now.stop.load(Ordering::Relaxed) { return Ok(()); }
        let program = self.program().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "this system has no program that reads aloud, such as spd-say or espeak-ng"))?;
        let voice = pick(self.voices(), speech.voice.as_deref(), &speech.lang, own_language());
        if program == Program::Windows {
            return say_with_helper(&mut helper, || quiet("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", SPEAK]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn(), &order(speech, voice), &now.stop);
        }
        let mut text = plain(&speech.text, program);
        text.push('\n');
        let pipe = {
            let mut slot = now.child();
            if now.stop.load(Ordering::Relaxed) { return Ok(()); }
            let mut child = command(program, speech, voice).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
            let pipe = child.stdin.take();
            *slot = Some((child, program == Program::Dispatcher));
            pipe
        };
        // A program that refuses may not read it. What it says then matters more.
        if let Some(mut pipe) = pipe { let _ = pipe.write_all(text.as_bytes()); }
        match now.wait()? {
            Some((status, mut child)) if !status.success() => {
                let mut said = String::new();
                if let Some(pipe) = child.stderr.take() { let _ = BufReader::new(pipe).read_line(&mut said); }
                Err(io::Error::other(if said.trim().is_empty() { "the system's voice failed".to_string() } else { said.trim().to_string() }))
            }
            _ => Ok(()),
        }
    }
}

/// A program without a window of its own, that gets nothing to read.
fn quiet(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(name);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

/// What to run for all but Windows.
fn command(program: Program, speech: &Speech, voice: Option<&Voice>) -> Command {
    let speed = if speech.speed.is_finite() { speech.speed.clamp(0.25, 4.0) } else { 1.0 };
    let words = ((175.0 * speed).round() as u32).to_string();
    // The language, if it is made of nothing but what those are made of: it comes from the document.
    let lang = Some(speech.lang.as_str()).filter(|l| !l.is_empty() && l.len() < 24 && l.starts_with(|c: char| c.is_ascii_alphabetic()) && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    match program {
        Program::Say | Program::Windows => {
            let mut c = quiet("say");
            if let Some(v) = voice { c.args(["-v", &v.name]); }
            // Its own speed is the voice's, so it is only told another one.
            if (speed - 1.0).abs() > 0.01 { c.args(["-r", &words]); }
            c.args(["-f", "-"]);
            c
        }
        Program::Dispatcher => {
            let mut c = quiet("spd-say");
            // From -100 to 100, which come out as 0.45 and 2.6 times the usual speed with eSpeak.
            let rate = 100.0 * speed.ln() / if speed > 1.0 { 2.6f32.ln() } else { 2.2f32.ln() };
            c.args(["-w", "-e", "-r", &(rate.clamp(-100.0, 100.0).round() as i32).to_string()]);
            if let Some(l) = voice.map(|v| v.lang.as_str()).or(lang) { c.args(["-l", l]); }
            if let Some(v) = voice { c.args(["-y", &v.name]); }
            c
        }
        Program::Espeak(name) => {
            let mut c = quiet(name);
            c.args(["--stdin", "-s", &words]);
            if let Some(l) = voice.map(|v| v.lang.as_str()).or(lang) { c.args(["-v", l]); }
            c
        }
    }
}

/// The text on one line, without what a program would take for a command.
fn plain(text: &str, program: Program) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    // `say` has commands between two brackets, and Speech Dispatcher's pipe takes lines with this at their start.
    if program == Program::Say { text.replace("[[", "[ [") } else if program == Program::Dispatcher { text.trim_start_matches(['!', ' ']).to_string() } else { text }
}

/// The voice for a text in `lang`: the one that was chosen if it speaks that, else the first that does. `None` leaves it to the system,
/// which knows best for its own language and for a text in none that anyone knows.
fn pick<'a>(voices: &'a [Voice], chosen: Option<&str>, lang: &str, own: &str) -> Option<&'a Voice> {
    let chosen = chosen.and_then(|name| voices.iter().find(|v| v.name == name));
    if lang.is_empty() || chosen.is_some_and(|v| same_language(&v.lang, lang)) { return chosen; }
    if chosen.is_none() && same_language(lang, own) { return None; }
    let exact = voices.iter().find(|v| v.lang.replace('_', "-").eq_ignore_ascii_case(lang));
    exact.or_else(|| voices.iter().find(|v| same_language(&v.lang, lang))).or(chosen)
}

pub(crate) fn same_language(a: &str, b: &str) -> bool {
    let first = |s: &str| {
        let first = s.split(['-', '_', '.']).next().unwrap_or("").to_ascii_lowercase();
        // Older or wider names of the same.
        match first.as_str() { "cmn" => "zh".into(), "iw" => "he".into(), "nb" => "no".into(), "in" => "id".into(), _ => first }
    };
    !a.is_empty() && first(a) == first(b)
}

/// The language that the system's own voice speaks, as far as that can be told.
pub(crate) fn own_language() -> &'static str {
    static OWN: OnceLock<String> = OnceLock::new();
    OWN.get_or_init(|| {
        if cfg!(target_os = "macos") { return quiet("defaults").args(["read", "-g", "AppleLocale"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default(); }
        ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| v.len() > 1 && v != "POSIX" && !v.starts_with("C."))).unwrap_or_default()
    })
}

/// Voices of macOS that sing, laugh or whisper.
const ODD: [&str; 18] = [
    "Albert", "Bad News", "Bahh", "Bells", "Boing", "Bubbles", "Cellos", "Good News", "Jester", "Organ", "Superstar", "Trinoids", "Whisper", "Wobble", "Zarvox", "Fred", "Junior",
    "Ralph",
];

/// Lines such as `Bad News   en_US   # Hello! My name is Bad News.`
fn of_say(list: &str) -> Vec<Voice> {
    list.lines().filter_map(|l| {
        let (name, lang) = l.split('#').next()?.trim_end().rsplit_once(char::is_whitespace)?;
        Some(Voice { name: name.trim().into(), lang: lang.replace('_', "-") }).filter(|v| !v.name.is_empty())
    }).collect()
}

/// A title, then the name, the language and the variant, each with blanks before it. The variants are the same voices in other pitches.
fn of_dispatcher(list: &str) -> Vec<Voice> {
    list.lines().skip(1).filter_map(|l| {
        let (rest, _) = l.trim().rsplit_once(char::is_whitespace)?;
        let (name, lang) = rest.trim().rsplit_once(char::is_whitespace)?;
        Some(Voice { name: name.trim().into(), lang: lang.into() }).filter(|v| !v.name.contains('+'))
    }).collect()
}

/// A title, then a priority, the language, age and gender, the name and more.
fn of_espeak(list: &str) -> Vec<Voice> {
    list.lines().skip(1).filter_map(|l| { let mut w = l.split_whitespace().skip(1); Some(Voice { lang: w.next()?.into(), name: w.nth(1)?.replace('_', " ") }) }).collect()
}

/// The language and the name, both packed.
fn of_windows(list: &str) -> Vec<Voice> {
    list.lines().filter_map(|l| { let (lang, name) = l.trim().split_once(' ')?; Some(Voice { lang: unpack(lang)?, name: unpack(name)? }) }).collect()
}

/// These scripts hold nothing of a document. Texts come and go packed as base64, for which no setting of the console matters.
const LIST: &str = "Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
function p($t) { [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($t)) }
foreach ($v in $s.GetInstalledVoices()) { if ($v.Enabled) { [Console]::Out.WriteLine((p $v.VoiceInfo.Culture.Name) + ' ' + (p $v.VoiceInfo.Name)) } }";
const SPEAK: &str = "Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
$own = $s.Voice.Name
function u($b) { [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($b)) }
while ($null -ne ($l = [Console]::In.ReadLine())) {
  $w = $l.Split(' ')
  try {
    $s.Rate = [int]$w[0]
    if ($w[1] -eq '-') { $s.SelectVoice($own) } else { $s.SelectVoice((u $w[1])) }
    $s.Speak((u $w[2]))
    [Console]::Out.WriteLine('ok')
  } catch { [Console]::Out.WriteLine('no ' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($_.Exception.Message))) }
}";

/// A program that says one line after the other and answers each with `ok` or `no` and why.
struct Helper {
    child: Child,
    pipe: ChildStdin,
    answers: mpsc::Receiver<String>,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The speed from -10, a third, to 10, three times, the voice, and the text.
fn order(speech: &Speech, voice: Option<&Voice>) -> String {
    let rate = (10.0 * speech.speed.max(0.01).ln() / 3f32.ln()).clamp(-10.0, 10.0).round() as i32;
    format!("{rate} {} {}\n", voice.map_or("-".into(), |v| pack(v.name.as_bytes())), pack(speech.text.as_bytes()))
}

fn say_with_helper(slot: &mut Option<Helper>, start: impl Fn() -> io::Result<Child>, order: &str, stop: &AtomicBool) -> io::Result<()> {
    if slot.is_none() {
        let mut child = start()?;
        let (Some(pipe), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return Err(io::Error::other("no pipe")) };
        let (send, answers) = mpsc::channel();
        std::thread::spawn(move || for line in BufReader::new(out).lines().map_while(Result::ok) { if send.send(line).is_err() { break; } });
        *slot = Some(Helper { child, pipe, answers });
    }
    let Some(helper) = slot else { return Ok(()) };
    let sent = helper.pipe.write_all(order.as_bytes()).and_then(|_| helper.pipe.flush());
    let answer = loop {
        if sent.is_err() { break None; }
        match helper.answers.recv_timeout(LOOK) {
            Ok(line) => break Some(line),
            Err(mpsc::RecvTimeoutError::Disconnected) => break None,
            // It cannot hear while it speaks, so stopping it takes another one next time.
            Err(mpsc::RecvTimeoutError::Timeout) if stop.load(Ordering::Relaxed) => { *slot = None; return Ok(()); }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    };
    match answer.as_deref().map(str::trim) {
        Some("ok") => Ok(()),
        Some(why) => Err(io::Error::other(why.strip_prefix("no ").and_then(unpack).unwrap_or_else(|| "the system's voice failed".into()))),
        None => { *slot = None; Err(io::Error::other("the system's voice ended")) }
    }
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64.
fn pack(bytes: &[u8]) -> String {
    bytes.chunks(3).flat_map(|c| {
        let v = c.iter().fold(0u32, |v, &b| v << 8 | u32::from(b)) << (8 * (3 - c.len()));
        (0..4).map(move |i| if i <= c.len() { DIGITS[(v >> (18 - 6 * i)) as usize & 63] as char } else { '=' })
    }).collect()
}

fn unpack(text: &str) -> Option<String> {
    let mut out = Vec::new();
    for c in text.trim_end_matches('=').as_bytes().chunks(4) {
        let mut v = 0u32;
        for &b in c { v = v << 6 | DIGITS.iter().position(|&d| d == b)? as u32; }
        out.extend((v << (6 * (4 - c.len()))).to_be_bytes()[1..c.len()].iter());
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(name: &str, lang: &str) -> Voice { Voice { name: name.into(), lang: lang.into() } }

    #[test]
    fn voices_are_read_from_what_each_program_lists() {
        let say = "Albert              en_US    # Hello! My name is Albert.\nEddy (German (Germany)) de_DE    # Hallo! Ich heiße Eddy.\nMajed               ar_001   # مرحبًا #1\n\n";
        assert_eq!(of_say(say), [voice("Albert", "en-US"), voice("Eddy (German (Germany))", "de-DE"), voice("Majed", "ar-001")]);
        let dispatcher = "   NAME    LANGUAGE   VARIANT\n   Afrikaans    af   none\n  Afrikaans+Adam   af  Adam\n   French (Belgium)   fr-BE   none\n";
        assert_eq!(of_dispatcher(dispatcher), [voice("Afrikaans", "af"), voice("French (Belgium)", "fr-BE")]);
        let espeak = "Pty Language       Age/Gender VoiceName          File                 Other Languages\n 5  en-gb           --/M      English_(Great_Britain) gmw/en  (en 2)\n";
        assert_eq!(of_espeak(espeak), [voice("English (Great Britain)", "en-gb")]);
        assert_eq!(of_windows(&format!("{} {}\r\nnonsense\r\n", pack(b"de-DE"), pack("Hédda".as_bytes()))), [voice("Hédda", "de-DE")]);
        for s in ["", "a", "ab", "abc", "häß 🎈"] { assert_eq!(unpack(&pack(s.as_bytes())).as_deref(), Some(s)); }
        assert_eq!((pack(b"Man"), pack(b"Ma"), unpack("*")), ("TWFu".into(), "TWE=".into(), None));
    }

    #[test]
    fn a_voice_speaks_the_language_of_the_text() {
        let all = [voice("Sam", "en-US"), voice("Dan", "en-GB"), voice("Lekha", "hi-IN")];
        let name = |chosen, lang, own| pick(&all, chosen, lang, own).map(|v| v.name.as_str());
        assert_eq!((name(None, "", "en_US"), name(None, "en-GB", "en_US"), name(None, "hi", "en_US")), (None, None, Some("Lekha")));
        assert_eq!((name(None, "en-GB", "de_DE"), name(None, "en-AU", "de_DE"), name(None, "fr", "de_DE")), (Some("Dan"), Some("Sam"), None));
        assert!(same_language("cmn-latn-pinyin", "zh") && !same_language("", "") && !same_language("en", "es"));
        assert_eq!((name(Some("Dan"), "en-US", "en"), name(Some("Dan"), "hi", "en"), name(Some("Dan"), "fr", "en"), name(Some("Gone"), "", "en")), (Some("Dan"), Some("Lekha"), Some("Dan"), None));
    }

    #[test]
    fn a_text_gives_no_commands() {
        assert_eq!(plain("a [[slnc 5000]] b\nc", Program::Say), "a [ [slnc 5000]] b c");
        assert_eq!(plain("!-!SET SELF RATE 100", Program::Dispatcher), "-!SET SELF RATE 100");
        let args = |p, speech: &Speech, v| command(p, speech, v).get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
        let news = voice("Bad News", "en-US");
        let speech = |lang: &str, speed| Speech { text: "x".into(), lang: lang.into(), speed, voice: None };
        assert_eq!(args(Program::Espeak("espeak-ng"), &speech("de", 2.0), None), "--stdin -s 350 -v de");
        assert_eq!(args(Program::Espeak("espeak-ng"), &speech("-x/../de", 1.0), None), "--stdin -s 175");
        assert_eq!(args(Program::Say, &speech("en", 1.0), Some(&news)), "-v Bad News -f -");
        assert_eq!(args(Program::Dispatcher, &speech("hi", 0.5), None), "-w -e -r -88 -l hi");
        assert_eq!(order(&speech("", 3.0), None), "10 - eA==\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_helper_says_one_after_the_other_and_can_be_stopped() {
        // Stands in for the script that Windows runs: `no` for a certain speed, and a long time for another.
        let start = || Command::new("sh").args(["-c", "while read r v t; do case $r in 1) echo \"no $t\";; 2) sleep 30;; 3) exit;; *) echo ok;; esac; done"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
        let (mut slot, go) = (None, AtomicBool::new(false));
        assert!(say_with_helper(&mut slot, start, "0 - eA==\n", &go).is_ok());
        let first = slot.as_ref().unwrap().child.id();
        assert_eq!(say_with_helper(&mut slot, start, &format!("1 - {}\n", pack(b"no such voice")), &go).unwrap_err().to_string(), "no such voice");
        assert!(say_with_helper(&mut slot, start, "0 - eA==\n", &go).is_ok() && slot.as_ref().unwrap().child.id() == first);
        assert!(say_with_helper(&mut slot, start, "3 - eA==\n", &go).is_err() && slot.is_none());
        std::thread::scope(|s| {
            s.spawn(|| { std::thread::sleep(Duration::from_millis(60)); go.store(true, Ordering::Relaxed) });
            assert!(say_with_helper(&mut slot, start, "2 - eA==\n", &go).is_ok());
        });
        assert!(slot.is_none());
    }
}
