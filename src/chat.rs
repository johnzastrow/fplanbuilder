//! Plan assistant: turns a plain-language description into plan objects with an AI.
//!
//! Two ways to reach an AI, tried in this order when set to Automatic:
//! 1. Claude Code installed on this computer (`claude -p`, using its existing sign-in).
//! 2. The Anthropic API, with a key from the ANTHROPIC_API_KEY environment variable.
//!
//! The AI's reply is untrusted data: it is only ever parsed as plan objects (typed JSON), every
//! value is clamped by `Obj::sanitize`, and sizes are capped. Nothing in it is executed.
//!
//! The request is partly untrusted too: names and notes in it may come from someone else's plan or
//! gallery. So Claude Code is started without any tools or MCP servers, and can only answer.

use crate::model::{Gallery, Obj, Plan};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

pub const TIMEOUT: Duration = Duration::from_secs(240);
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
const MAX_PLAN_CHARS: usize = 300_000;
pub const MAX_AI_OBJECTS: usize = 5000;
const DEFAULT_MODEL: &str = "claude-sonnet-5-5";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backend {
    Auto,
    ClaudeCode,
    ApiKey,
}

impl Backend {
    pub const ALL: [Backend; 3] = [Backend::Auto, Backend::ClaudeCode, Backend::ApiKey];
    pub fn label(self) -> &'static str {
        match self {
            Backend::Auto => "Automatic",
            Backend::ClaudeCode => "Claude Code",
            Backend::ApiKey => "Anthropic API key",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Who {
    Person,
    Assistant,
    Note,
}

#[derive(Clone)]
pub struct Message {
    pub who: Who,
    pub text: String,
}

/// What the AI sends back.
pub struct Reply {
    pub message: String,
    pub mode: String,
    pub objects: Vec<Obj>,
    /// How many objects could not be understood and were left out.
    pub unreadable: usize,
}

/// The same, before each object has been looked at.
#[derive(Deserialize)]
struct RawReply {
    #[serde(default)]
    message: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    objects: Vec<Value>,
}

/// Read one object from the AI, filling in the usual value for a minor setting it left out.
/// Places and sizes are never guessed.
fn read_object(mut v: Value) -> Option<Obj> {
    let usual = match v.get("type")?.as_str()? {
        "Room" => json!({"wall": 200, "name": "", "show_area": true}),
        "Wall" => json!({"thickness": 100}),
        "Door" => json!({"wall": 200, "angle": 0, "style": "Single", "hinge_right": false, "swing_out": false, "sweep": 90}),
        "Window" => json!({"wall": 200, "angle": 0, "panes": 2, "double_glazed": true}),
        "Fixture" => json!({"angle": 0, "shape": "Rect", "name": ""}),
        "Label" => json!({"size": 300}),
        _ => return None,
    };
    let fields = v.as_object_mut()?;
    for (key, value) in usual.as_object()? {
        fields.entry(key.as_str()).or_insert_with(|| value.clone());
    }
    let mut o: Obj = serde_json::from_value(v).ok()?;
    o.sanitize();
    Some(o)
}

pub type Outcome = Result<(Reply, &'static str), String>;

/// Find the Claude Code program. Desktop apps often start with a short PATH, so the usual
/// install places are checked too. FPLAN_CLAUDE overrides.
pub fn find_claude() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("FPLAN_CLAUDE") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let exe = if cfg!(windows) { "claude.exe" } else { "claude" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        for d in [".claude/local", ".local/bin", ".npm-global/bin", ".bun/bin", ".volta/bin", "bin"] {
            dirs.push(home.join(d));
        }
        if cfg!(windows) {
            dirs.push(home.join("AppData").join("Roaming").join("npm"));
        }
    }
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(d));
    }
    let names: &[&str] = if cfg!(windows) { &[exe, "claude.cmd"] } else { &[exe] };
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

pub fn has_api_key() -> bool {
    std::env::var("ANTHROPIC_API_KEY").map(|k| !k.trim().is_empty()).unwrap_or(false)
}

/// Which way will actually be used for a chosen backend, or why none can be.
pub fn resolve(b: Backend) -> Result<Backend, String> {
    let cc = find_claude().is_some();
    let key = has_api_key();
    match b {
        Backend::ClaudeCode if cc => Ok(Backend::ClaudeCode),
        Backend::ClaudeCode => Err("Claude Code was not found on this computer. Install it, or switch to an API key.".into()),
        Backend::ApiKey if key => Ok(Backend::ApiKey),
        Backend::ApiKey => Err("No API key found. Set ANTHROPIC_API_KEY in your environment and restart the app.".into()),
        Backend::Auto if cc => Ok(Backend::ClaudeCode),
        Backend::Auto if key => Ok(Backend::ApiKey),
        Backend::Auto => Err(
            "No AI is available: install Claude Code (and sign in), or set ANTHROPIC_API_KEY, then restart the app.".into(),
        ),
    }
}

const RULES: &str = r#"You are the plan assistant inside Floor Plan Builder, a simple 2D floor plan editor.
Turn the person's request into building objects for the plan.

Coordinates are millimetres. X grows to the right, Y grows DOWN (screen style). Angles are degrees, clockwise on screen.
Object kinds (JSON; the "type" field picks the kind):
- Room: {"type":"Room","pos":{"x":0,"y":0},"size":{"x":4000,"y":3000},"wall":200,"name":"Bedroom","show_area":true}
  "pos" is the top-left corner of the room's wall centre-line rectangle. Walls run centred on the outline, so rooms
  that share an edge share one wall: make neighbouring rooms touch exactly (same edge coordinate, no gaps, no overlaps).
- Wall: {"type":"Wall","a":{"x":0,"y":0},"b":{"x":3000,"y":0},"thickness":100}
- Door: {"type":"Door","pos":{"x":1500,"y":0},"width":900,"wall":200,"angle":0,"style":"Single","hinge_right":false,"swing_out":false,"sweep":90}
  "pos" is the centre of the opening ON a wall centre line (a room edge or a wall). "angle" is the wall direction:
  0 on a room's top edge, 90 on its right edge, 180 on its bottom edge, 270 on its left edge. With those angles
  swing_out=false opens into that room. "wall" must equal that wall's thickness. style: "Single", "Double", "Sliding" or "Opening".
- Window: {"type":"Window","pos":{"x":2000,"y":0},"width":1200,"wall":200,"angle":0,"panes":2,"double_glazed":true}
  Same placement rules as doors. Put windows on outside walls.
- Fixture (furniture and fittings): {"type":"Fixture","pos":{"x":0,"y":0},"size":{"x":1600,"y":2000},"angle":0,"shape":"Rect","name":"Bed"}
  "pos" is the centre. shape: "Rect", "Rounded" or "Ellipse" (a circle when both sizes are equal). "radius" optionally sets the corners of a "Rounded" one; keep existing ones. Keep furniture inside rooms, clear of door swings, and
  away from the middle of each room, where the room's name and area are written (put beds and sofas against walls).
- Label: {"type":"Label","pos":{"x":0,"y":0},"text":"Note","size":300}

Heights are optional, in millimetres; give them only when the person does: Room "height" (ceiling), Door "height",
Window "height" and "sill", Fixture "height" and "raise" (off the floor). Where a ceiling is not flat along a wall, the Room has "ceilings":[{"wall":0,"left":1200,"right":2400,
"breaks":[{"at":900,"height":2400}]}] (wall 0 top, 1 right, 2 bottom, 3 left; left and right are corner heights as
seen facing the wall from inside; "at" is measured from the left corner).
Keep any heights and ceilings already in the plan.

Typical sizes: outer walls 200, inner walls 100, doors 800-900 (front door 1000), windows 1000-2000, room walls 200.
Keep a door or window at least 100 mm from the room corners. Every room should be reachable through a door.

Reply with ONLY one JSON object and nothing else (no code fences, no text before or after):
{"message":"one or two plain sentences for the person about what you did","mode":"replace","objects":[ ... ]}
Use "mode":"replace" with the complete plan when building a new plan or changing, moving or removing anything
already there. Use "mode":"add" with only the new objects when the person just wants things added."#;

/// The full request text sent to the AI.
pub fn build_prompt(request: &str, plan: &Plan, gallery: &Gallery, history: &[Message]) -> String {
    let mut plan_json = serde_json::to_string(&plan.objects).unwrap_or_else(|_| "[]".into());
    if plan_json.len() > MAX_PLAN_CHARS {
        plan_json = "[] (the current plan is too large to include; treat it as unknown and use mode add)".into();
    }
    let mut gallery_lines = String::new();
    for it in gallery.items.iter().take(200) {
        if let Ok(j) = serde_json::to_string(&it.obj) {
            gallery_lines.push_str(&format!("- {} ({}): {}\n", it.name, it.category, j));
        }
    }
    let mut convo = String::new();
    for m in history.iter().rev().take(8).collect::<Vec<_>>().into_iter().rev() {
        let who = match m.who {
            Who::Person => "Person",
            Who::Assistant => "Assistant",
            Who::Note => continue,
        };
        let t: String = m.text.chars().take(1500).collect();
        convo.push_str(&format!("{who}: {t}\n"));
    }
    format!(
        "{RULES}\n\nThe person works in {}. Always write JSON values in millimetres: convert any sizes they give (feet, inches, metres).\n\nThe person's gallery of ready-made objects (use these sizes when they fit the request; positions in them are placeholders):\n{gallery_lines}\nCurrent plan objects:\n{plan_json}\n\nEarlier conversation:\n{}\nThe person's request:\n{request}\n",
        plan.units.label().to_lowercase(),
        if convo.is_empty() { "(none)\n".to_string() } else { convo }
    )
}

/// Pull the JSON object out of the reply text and read it as plan objects.
pub fn parse_reply(text: &str) -> Result<Reply, String> {
    let start = text.find('{').ok_or("The AI did not send back a plan.")?;
    let end = text.rfind('}').ok_or("The AI did not send back a plan.")?;
    if end <= start {
        return Err("The AI did not send back a plan.".into());
    }
    let r: RawReply =
        serde_json::from_str(&text[start..=end]).map_err(|e| format!("The AI's answer was not a plan this app can read ({e})."))?;
    if r.objects.len() > MAX_AI_OBJECTS {
        return Err("The AI sent back too many objects.".into());
    }
    let sent = r.objects.len();
    let objects: Vec<Obj> = r.objects.into_iter().filter_map(read_object).collect();
    if sent > 0 && objects.is_empty() {
        return Err("The AI's answer had no objects this app can read. Try asking again.".into());
    }
    Ok(Reply { message: r.message.chars().take(2000).collect(), mode: r.mode, unreadable: sent - objects.len(), objects })
}

/// Run the request on a background thread; the answer arrives on the returned channel.
pub fn start(backend: Backend, prompt: String) -> Receiver<Outcome> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let out = match backend {
            Backend::ApiKey => ask_api(&prompt).map(|t| (t, "Anthropic API")),
            _ => ask_claude_code(&prompt).map(|t| (t, "Claude Code")),
        }
        .and_then(|(t, via)| parse_reply(&t).map(|r| (r, via)));
        let _ = tx.send(out);
    });
    rx
}

fn read_capped(mut r: impl Read) -> String {
    let mut buf = Vec::new();
    let _ = r.by_ref().take(MAX_REPLY_BYTES as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// How Claude Code is started: print mode, with no built-in tools, no MCP servers and nothing kept
/// afterwards. Text hidden in a plan then has nothing to act with.
const CLAUDE_ARGS: [&str; 8] = [
    "-p",
    "Follow the instructions on standard input. Reply with only the JSON object.",
    "--tools",
    "",
    "--strict-mcp-config",
    "--no-session-persistence",
    "--output-format",
    "text",
];

/// Ask Claude Code in print mode. The prompt goes in on standard input (never through a shell),
/// and it runs in the temporary folder so it has no project files around it.
fn ask_claude_code(prompt: &str) -> Result<String, String> {
    let exe = find_claude().ok_or("Claude Code was not found on this computer.")?;
    let mut command = Command::new(exe);
    // Without this, Windows opens a console window for Claude Code while it works.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .args(CLAUDE_ARGS)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start Claude Code: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let p = prompt.to_string();
        std::thread::spawn(move || {
            let _ = stdin.write_all(p.as_bytes());
        });
    }
    let out = child.stdout.take().map(|o| std::thread::spawn(move || read_capped(o)));
    let err = child.stderr.take().map(|e| std::thread::spawn(move || read_capped(e)));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Claude Code took too long to answer.".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(format!("Claude Code stopped: {e}")),
        }
    };
    let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
    if !status.success() {
        let detail: String = if stderr.trim().is_empty() { stdout.clone() } else { stderr };
        let detail: String = detail.trim().chars().take(400).collect();
        if detail.contains("unknown option") {
            return Err(format!("This app needs a newer Claude Code: run `claude update`, then try again. ({detail})"));
        }
        return Err(format!("Claude Code could not answer: {detail}"));
    }
    Ok(stdout)
}

/// Ask the Anthropic Messages API with the key from ANTHROPIC_API_KEY (read here, never stored).
fn ask_api(prompt: &str) -> Result<String, String> {
    let key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| "No API key found (ANTHROPIC_API_KEY).")?;
    let model = std::env::var("FPLAN_MODEL").ok().filter(|m| !m.trim().is_empty()).unwrap_or_else(|| DEFAULT_MODEL.into());
    let body = json!({
        "model": model,
        "max_tokens": 16000,
        "messages": [{"role": "user", "content": prompt}],
    });
    let agent = ureq::AgentBuilder::new().timeout(TIMEOUT).build();
    let resp = agent
        .post("https://api.anthropic.com/v1/messages")
        .set("x-api-key", key.trim())
        .set("anthropic-version", "2023-06-01")
        .set("content-type", "application/json")
        .send_string(&body.to_string());
    let resp = match resp {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let text: String = read_capped(r.into_reader()).chars().take(300).collect();
            return Err(format!("The Anthropic API refused the request ({code}): {text}"));
        }
        Err(e) => return Err(format!("Could not reach the Anthropic API: {e}")),
    };
    let text = read_capped(resp.into_reader());
    let v: Value = serde_json::from_str(&text).map_err(|_| "The Anthropic API sent an unreadable answer.")?;
    api_text(&v)
}

/// The words in an answer from the Messages API, if it is complete.
fn api_text(v: &Value) -> Result<String, String> {
    if v.get("stop_reason").and_then(|s| s.as_str()) == Some("max_tokens") {
        return Err("The plan was too long for one answer and was cut off. Ask for something smaller, or for a few rooms at a time.".into());
    }
    let mut out = String::new();
    if let Some(parts) = v.get("content").and_then(|c| c.as_array()) {
        for p in parts {
            if let Some(t) = p.get("text").and_then(|t| t.as_str()) {
                out.push_str(t);
            }
        }
    }
    if out.is_empty() {
        return Err("The Anthropic API answer had no text.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_with_fences_and_bad_values_is_read_and_cleaned() {
        let text = "```json\n{\"message\":\"ok\",\"mode\":\"add\",\"objects\":[{\"type\":\"Room\",\"pos\":{\"x\":0,\"y\":0},\"size\":{\"x\":-5,\"y\":3000},\"wall\":200,\"name\":\"A\",\"show_area\":true}]}\n```";
        let r = parse_reply(text).expect("parses");
        assert_eq!(r.objects.len(), 1);
        if let Obj::Room(room) = &r.objects[0] {
            assert!(room.size.x > 0.0, "a negative width must be clamped to something drawable");
        } else {
            panic!("expected a room");
        }
    }

    #[test]
    fn small_omissions_are_filled_in_and_unreadable_objects_left_out() {
        let text = r#"{"mode":"replace","objects":[
            {"type":"Window","pos":{"x":2000,"y":0},"width":1200},
            {"type":"Room","pos":{"x":0,"y":0}},
            {"type":"Spaceship"}, 7]}"#;
        let r = parse_reply(text).expect("parses");
        assert_eq!((r.objects.len(), r.unreadable), (1, 3), "a room with no size is not guessed at");
        assert!(matches!(&r.objects[0], Obj::Window(w) if w.width == 1200.0 && w.double_glazed && w.panes == 2));
        assert!(parse_reply(r#"{"mode":"replace","objects":[{"type":"Spaceship"}]}"#).is_err(), "must not clear the plan");
    }

    #[test]
    fn an_answer_cut_off_at_the_limit_says_so() {
        let cut = json!({"stop_reason": "max_tokens", "content": [{"type": "text", "text": "{\"objects\":["}]});
        assert!(api_text(&cut).is_err_and(|e| e.contains("too long")));
        let whole = json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "{}"}]});
        assert_eq!(api_text(&whole).as_deref(), Ok("{}"));
    }

    #[test]
    fn claude_code_is_given_nothing_to_act_with() {
        assert!(CLAUDE_ARGS.windows(2).any(|a| a == ["--tools", ""]));
        assert!(CLAUDE_ARGS.contains(&"--strict-mcp-config"));
    }

    #[test]
    fn prose_without_json_is_refused() {
        assert!(parse_reply("Sorry, I cannot do that.").is_err());
    }
}
