use std::{ffi::OsString, path::Path, process::Stdio, time::Duration};

use tokio::process::Command;

use super::Error;

/// Containers that hold their own data. Left out are playlists such as HLS and
/// `concat`, which can make ffmpeg read other files or addresses.
const VIDEO_FORMATS: &str = "mov,matroska,avi,mpegts,mpeg,asf,flv,ogg";

#[derive(Clone, Copy)]
pub(super) enum Input {
    Video,
    Gif,
}

/// The options for opening an untrusted file.
pub(super) fn input(path: &Path, kind: Input) -> Vec<OsString> {
    let formats = match kind {
        Input::Video => VIDEO_FORMATS,
        Input::Gif => "gif",
    };
    let mut url = OsString::from("file:");
    url.push(path);
    vec![
        "-protocol_whitelist".into(),
        "file".into(),
        "-format_whitelist".into(),
        formats.into(),
        "-i".into(),
        url,
    ]
}

pub(super) struct Args(Vec<OsString>);

impl Args {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    /// Options separated by spaces.
    pub fn opts(mut self, opts: &str) -> Self {
        self.0.extend(opts.split_whitespace().map(Into::into));
        self
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.0.push(arg.into());
        self
    }

    pub fn args(mut self, args: Vec<OsString>) -> Self {
        self.0.extend(args);
        self
    }
}

/// Runs ffmpeg or ffprobe at low priority, so that converting a video does not
/// slow the website down. Returns what it printed.
pub(super) async fn run(program: &str, args: Args, limit: Duration) -> Result<Vec<u8>, Error> {
    let mut command = if cfg!(unix) {
        let mut nice = Command::new("nice");
        nice.args(["-n", "19", program]);
        nice
    } else {
        Command::new(program)
    };
    command
        .args(["-hide_banner", "-v", "error"])
        .args(args.0)
        .stdin(Stdio::null())
        // libsvtav1 prints its settings whatever the log level is
        .env("SVT_LOG", "1")
        .kill_on_drop(true);

    let output = tokio::time::timeout(limit, command.output())
        .await
        .map_err(|_| Error::Broken(format!("{program} took longer than {limit:?}")))?;
    let output = match output {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(Error::NoFfmpeg),
        Err(error) => return Err(error.into()),
    };
    if output.status.success() {
        return Ok(output.stdout);
    }
    // what `nice` answers when it does not find the program
    if cfg!(unix) && output.status.code() == Some(127) {
        return Err(Error::NoFfmpeg);
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let last = message.lines().rfind(|line| !line.trim().is_empty());
    Err(Error::Broken(
        last.unwrap_or("ffmpeg failed").trim().to_owned(),
    ))
}
