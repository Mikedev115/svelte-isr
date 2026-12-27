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

/// For a single picture: more threads are not faster, and each holds pictures
/// of its own, which is most of the memory for a 4K video.
pub(super) const FEW_THREADS: &str = "-threads 2 -filter_threads 1";

/// The options for opening an untrusted file. A small file can unpack to
/// gigabytes, so `max_pixels` applies to each picture before it is decoded.
pub(super) fn input(path: &Path, kind: Input, max_pixels: u64) -> Vec<OsString> {
    let formats = match kind {
        Input::Video => VIDEO_FORMATS,
        Input::Gif => "gif",
    };
    let mut url = OsString::from("file:");
    url.push(path);
    vec![
        "-max_pixels".into(),
        max_pixels.to_string().into(),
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

/// How far a job stands back, as for `nice`. All of them let the website go first.
#[derive(Clone, Copy)]
pub(super) enum Priority {
    /// Someone waits for the answer to an upload.
    Upload = 10,
    Background = 19,
}

/// Runs ffmpeg or ffprobe at low priority, so that converting a video does not
/// slow the website down. Returns what it printed.
pub(super) async fn run(
    program: &str,
    priority: Priority,
    args: Args,
    limit: Duration,
) -> Result<Vec<u8>, Error> {
    let mut command = if cfg!(unix) {
        let mut nice = Command::new("nice");
        nice.args(["-n", &(priority as u8).to_string(), program]);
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
    // `-max_pixels`, in the words of ffmpeg and of dav1d
    if message.contains("exceeds specified max pixel count") || message.contains("exceeds limit") {
        return Err(Error::TooLarge);
    }
    let last = message.lines().rfind(|line| !line.trim().is_empty());
    Err(Error::Broken(last.unwrap_or("ffmpeg failed").trim().to_owned()))
}
