//! Command line. Every switch but --x, --lang and --log-input is for a test or a measurement.

#[derive(Default, Debug, PartialEq)]
pub struct Args {
    /// Body centre, logical px right of the screen centre (the installed Mimi is at the centre).
    pub x: Option<f32>,
    /// 0 auto, 1 EN, 2 RU, 3 AZ; without it the saved choice.
    pub lang: Option<i32>,
    pub quit_after: Option<f64>,
    pub log_input: Option<String>,
    /// Open this page at start.
    pub open: Option<String>,
    /// Open and close this many times.
    pub cycle: Option<u32>,
    pub follow_loop: Option<f64>,
    pub no_sleep: bool,
    /// No raw mouse input, so that the owner's mouse cannot wake a rest measurement.
    pub no_input: bool,
    /// Where test pictures go (asked for by test messages).
    pub dump_png: Option<String>,
    /// Start in this colour, for a test picture; it is not saved.
    pub theme: Option<String>,
    /// As if Windows had "Animation effects" off.
    pub reduced_motion: bool,
    /// All windows far outside every monitor, for a measurement on the real desktop that shows nothing.
    pub off_screen: bool,
}

pub const USAGE: &str = "usage: mimi-native [--x px] [--lang 0..3] [--quit-after s] [--log-input file] [--open panel] [--cycle n] [--follow-loop rad/s] [--no-sleep] [--no-input] [--dump-png dir] [--theme id] [--reduced-motion] [--off-screen]";

pub fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args::default();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value\n{USAGE}"));
        let number = |v: String| v.parse::<f64>().ok().filter(|n| n.is_finite()).ok_or_else(|| format!("not a number: {v}"));
        match flag.as_str() {
            "--x" => a.x = Some(number(value()?)? as f32),
            "--lang" => a.lang = Some(number(value()?)?.clamp(0.0, 3.0) as i32),
            "--quit-after" => a.quit_after = Some(number(value()?)?.clamp(0.0, 1e6)),
            "--log-input" => a.log_input = Some(value()?),
            "--open" => {
                a.open = Some(value()?).filter(|p| crate::panels::index(p).is_some());
                if a.open.is_none() {
                    return Err(USAGE.into());
                }
            }
            "--cycle" => a.cycle = Some(number(value()?)?.clamp(0.0, 1e4) as u32),
            "--follow-loop" => a.follow_loop = Some(number(value()?)?),
            "--no-sleep" => a.no_sleep = true,
            "--no-input" => a.no_input = true,
            "--dump-png" => a.dump_png = Some(value()?),
            "--theme" => a.theme = Some(value()?),
            "--off-screen" => a.off_screen = true,
            "--reduced-motion" => a.reduced_motion = true,
            // The "Start with Windows" value of the registry passes it (mimi-1.2 greeting.rs): a normal start.
            mimi_core::greeting::AUTOSTART_ARG => {}
            _ => return Err(USAGE.into()),
        }
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) -> Result<Args, String> {
        parse(s.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn reads_values_and_rejects_bad_input() {
        let a = run("--x -500 --lang 9 --open home --cycle 20").unwrap();
        assert_eq!((a.x, a.lang, a.cycle), (Some(-500.0), Some(3), Some(20)));
        assert!(run("--x nan").is_err());
        assert!(run("--open no-such-panel").is_err());
        assert!(run("--quit-after").is_err());
        assert!(run("--nope").is_err());
        assert_eq!(run("--autostart"), Ok(Args::default()));
    }
}
