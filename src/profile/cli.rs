/*
 * XRef — sampling profile command arguments
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::config::{self, Callers, Config, Event};
use clap::{Args, Subcommand, ValueEnum};
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Debug, Args)]
pub struct LiveProfileArgs {
    /// Target process ID; with --comm or --argv-match it may be left out to wait for the first match.
    #[arg(long, required_unless_present_any = ["comm", "argv_match"])]
    pub pid: Option<u32>,
    /// Also sample every process a sampled process forks (fork without exec), as it starts.
    #[arg(long, visible_alias = "follow-fork")]
    pub follow_children: bool,
    /// Also sample processes of the same executable with this name (`/proc/PID/comm`) as they start.
    #[arg(long)]
    pub comm: Option<String>,
    /// Also sample processes of the same executable whose command line contains this text.
    #[arg(long)]
    pub argv_match: Option<String>,
    /// Capture duration, e.g. 10s or 200ms.
    #[arg(long, default_value = "10s", value_parser = config::parse_duration)]
    pub duration: Duration,
    /// Capture duration in milliseconds.
    #[arg(long, conflicts_with = "duration")]
    pub duration_ms: Option<u64>,
    /// Requested samples per second per thread; defaults to 4000.
    #[arg(long, visible_alias = "hz", conflicts_with = "period")]
    pub freq: Option<u64>,
    /// Hardware events per sample instead of a frequency.
    #[arg(long, conflicts_with = "freq")]
    pub period: Option<u64>,
    /// Hardware event that drives sampling; repeat it to sample up to four events in one session, each
    /// with its own sampler per thread (the first leads the report, the others add columns).
    #[arg(long = "event", value_enum, default_value = "cycles")]
    pub events: Vec<Event>,
    /// Sample only this thread ID (repeatable); all threads by default.
    #[arg(long = "tid")]
    pub tids: Vec<u32>,
    /// How call chains are recorded: DWARF stack copies unwound with `.eh_frame`, LBR, frame pointers, or none.
    #[arg(long, visible_alias = "callgraph", value_enum, default_value_t = Callers::Dwarf)]
    pub callers: Callers,
    /// Report only samples whose call chain includes this function or address (repeatable).
    #[arg(long = "within")]
    pub within: Vec<String>,
    /// Code address whose uprobe hits open recording windows; without it the whole duration is recorded.
    #[arg(long, value_parser = crate::cli::parse_number)]
    pub trigger_probe: Option<u64>,
    /// Length of each trigger window, e.g. 200ms (the default).
    #[arg(long, value_parser = config::parse_duration, requires = "trigger_probe")]
    pub window: Option<Duration>,
    /// Length of each trigger window in milliseconds.
    #[arg(long, requires = "trigger_probe", conflicts_with = "window")]
    pub window_ms: Option<u64>,
    /// Record up to this many separate post-trigger windows.
    #[arg(long, requires = "trigger_probe")]
    pub max_windows: Option<usize>,
    /// Named tracefs fetch, e.g. op=+40(%sp):u64, for trigger filtering.
    #[arg(long = "trigger-fetch", requires = "trigger_probe")]
    pub trigger_fetch: Vec<String>,
    /// Numeric predicate over a named trigger fetch.
    #[arg(long = "trigger-filter", requires = "trigger_probe")]
    pub trigger_filter: Vec<String>,
    /// Print the capture statistics and the report as JSON.
    #[arg(long)]
    pub json: bool,
    /// Also write folded stacks (flame-graph input) to this new file.
    #[arg(long)]
    pub folded: Option<PathBuf>,
    /// Keep the `.xprof` recording at this new path; without it a temporary recording is deleted after the report.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Stop recording after this many samples.
    #[arg(long, default_value_t = 10_000_000)]
    pub max_samples: u64,
    /// User stack bytes copied with each sample for DWARF unwinding.
    #[arg(long, default_value_t = 2048)]
    pub stack_bytes: u32,
    /// Include kernel-mode samples; requires suitable perf permissions.
    #[arg(long)]
    pub include_kernel: bool,
}

impl LiveProfileArgs {
    pub fn config(&self) -> Config {
        Config {
            event: self.events.first().copied().unwrap_or_default(),
            extra_events: self.events.iter().skip(1).copied().collect(),
            frequency_hz: self.period.is_none().then_some(self.freq.unwrap_or(4000)),
            period: self.period,
            duration: self.duration_ms.map_or(self.duration, Duration::from_millis),
            max_samples: self.max_samples,
            stack_bytes: self.stack_bytes,
            tids: self.tids.clone(),
            include_kernel: self.include_kernel,
            callers: self.callers,
            trigger_probe: self.trigger_probe,
            trigger_window: self
                .window_ms
                .map(Duration::from_millis)
                .or(self.window)
                .unwrap_or(Duration::from_millis(200)),
            max_windows: self.max_windows.or_else(|| {
                (self.window_ms.is_some() || !self.trigger_fetch.is_empty() || !self.trigger_filter.is_empty())
                    .then_some(1)
            }),
            trigger_fetch: self.trigger_fetch.clone(),
            trigger_filter: self.trigger_filter.clone(),
            follow: config::Follow {
                children: self.follow_children,
                comm: self.comm.clone(),
                argv: self.argv_match.clone(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum GroupBy {
    #[default]
    Function,
    Block,
    Line,
    CallerPath,
    Instruction,
    /// Each thread with its samples and the functions they were in.
    Thread,
    /// The call instructions that entered the `--of` functions, with the inline chain and the constant
    /// arguments at each.
    Callsite,
    /// The frame that called the `--of` function, inline frames counted.
    Caller,
}

/// What the shares of `profile report` are of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum Share {
    /// The samples left after `--exclude`.
    #[default]
    Remaining,
    /// Every sample read, the excluded ones too.
    Total,
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum PercentScale {
    Both,
    Function,
    Profile,
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum DiffGroup {
    Function,
}

fn parse_delta(value: &str) -> Result<f64, String> {
    let value = value.strip_suffix('%').unwrap_or(value).parse::<f64>().map_err(|_| "invalid percentage")?;
    if !value.is_finite() || !(0.0..=100.0).contains(&value) {
        return Err("delta must be a percentage between 0 and 100".into());
    }
    Ok(value)
}

/// The samples a report or a comparison reads, by time.
#[derive(Clone, Debug, Default, Args)]
pub struct TimeArgs {
    /// Keep the samples from this time on, in seconds from the first sample (12, 2.5 or 500ms).
    #[arg(long, value_parser = super::time_range::parse_seconds)]
    pub from: Option<u64>,
    /// Keep the samples before this time, in seconds from the first sample.
    #[arg(long, value_parser = super::time_range::parse_seconds)]
    pub to: Option<u64>,
    /// Keep the samples from this time on the recording's clock, in seconds as `perf script` prints them.
    #[arg(long, value_parser = super::time_range::parse_seconds, conflicts_with_all = ["from", "to"])]
    pub time_from: Option<u64>,
    /// Keep the samples before this time on the recording's clock.
    #[arg(long, value_parser = super::time_range::parse_seconds, conflicts_with_all = ["from", "to"])]
    pub time_to: Option<u64>,
    /// File of time windows on the recording's clock, one per line: FROM TO [LABEL]; one result per window
    /// (in `profile report`, one for all with --merge-windows).
    #[arg(long, conflicts_with_all = ["from", "to", "time_from", "time_to"])]
    pub windows: Option<PathBuf>,
    /// Read the windows from the lines of the --windows file (a log) this pattern matches, as
    /// `slow step name={label} end={end} took_ms={duration_ms}`; in `profile diff`, of the
    /// --windows-before and --windows-after logs too.
    #[arg(long)]
    pub log_pattern: Option<String>,
}

impl TimeArgs {
    /// The one span `--from/--to` or `--time-from/--time-to` give.
    pub fn range(&self) -> Result<Option<super::time_range::TimeRange>, String> {
        super::time_range::TimeRange::from_flags(self.from, self.to)?.map_or_else(
            || super::time_range::TimeRange::clock_flags(self.time_from, self.time_to),
            |range| Ok(Some(range)),
        )
    }

    /// Every span asked for: the windows of `--windows`, or the one span of the flags.
    pub fn ranges(&self) -> Result<Vec<super::time_range::TimeRange>, String> {
        match &self.windows {
            Some(path) => super::windows_file::read(path, self.log_pattern.as_deref()),
            None if self.log_pattern.is_some() => Err("--log-pattern reads the log --windows names".into()),
            None => Ok(self.range()?.into_iter().collect()),
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum ProfileCommand {
    /// Summarize an existing .xprof recording.
    Report {
        /// The `.xprof` recording.
        profile: PathBuf,
        /// Number of rows to print.
        #[arg(long, default_value_t = 30)]
        top: usize,
        /// What a row aggregates: function, basic block, source line, caller path, instruction, thread
        /// (each thread with its hottest functions), callsite (the calls into the `--of` functions), or
        /// caller (the frame that called the `--of` function). With `--of`, line, caller and caller-path
        /// read the samples through that function: its own lines, its callers, the chains above it.
        #[arg(long, value_enum, default_value_t = GroupBy::Function)]
        by: GroupBy,
        /// In a recording of several events, the event that ranks the rows, as its `event` line names
        /// it (cycles, instructions, cache-misses). It leads the report: its column comes first, `--top`
        /// keeps its hottest rows, and the views of one event (block, instruction, thread) read it. By
        /// default the first event recorded leads.
        #[arg(long, value_name = "EVENT")]
        sort: Option<String>,
        /// The function `--by callsite`, `line`, `caller` and `caller-path` look at: a name, a glob
        /// (`'mem*'`, `'*memmove*'`) or a regex between slashes, of the binary or a library; repeatable.
        #[arg(long = "of", value_name = "FUNCTION")]
        of: Vec<String>,
        /// Leave out the samples a frame of which (inline frames counted) matches: a name, a glob or a
        /// regex between slashes; repeatable. The report gives the share left out.
        #[arg(long = "exclude", value_name = "PATTERN")]
        exclude: Vec<String>,
        /// What the shares are of: the samples left after `--exclude`, or every sample read.
        #[arg(long, value_enum, default_value_t = Share::Remaining)]
        share: Share,
        /// With `--by caller-path --of FUNCTION`: how many frames above it each chain keeps.
        #[arg(long, default_value_t = 2)]
        depth: usize,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
        /// Also write folded stacks (flame-graph input) to this file.
        #[arg(long)]
        folded: Option<PathBuf>,
        /// Keep samples whose call chain includes this function or address.
        #[arg(long = "within")]
        within: Vec<String>,
        /// Select one captured trigger window (numbered from one).
        #[arg(long, conflicts_with_all = ["merge_windows", "from", "to", "time_from", "time_to", "windows"])]
        window: Option<usize>,
        /// Report the union of all captured windows; with --windows, the windows of the file read as one
        /// report, every --by view included, after a line with what of the run they cover.
        #[arg(long, conflicts_with_all = ["from", "to", "time_from", "time_to"])]
        merge_windows: bool,
        /// With --windows and --merge-windows: one merged report per window label.
        #[arg(long, requires = "merge_windows")]
        by_label: bool,
        #[command(flatten)]
        time: TimeArgs,
    },
    /// Annotate assembly or pseudo-C for one function.
    Annotate {
        /// The `.xprof` recording.
        profile: PathBuf,
        /// Function address or symbol name.
        function: String,
        /// Annotate pseudo-C lines instead of assembly.
        #[arg(long)]
        c: bool,
        /// Print the annotation as JSON.
        #[arg(long)]
        json: bool,
        /// Omit rows with fewer samples than this threshold.
        #[arg(long, default_value_t = 0)]
        min_samples: u64,
        /// Which shares to print: of the function, of the whole profile, or both.
        #[arg(long, value_enum, default_value_t = PercentScale::Both)]
        percent: PercentScale,
    },
    /// Compare two recorded profiles normalized by their sample counts.
    Diff {
        /// The earlier `.xprof` recording.
        before: PathBuf,
        /// The later `.xprof` recording; without it, time windows of BEFORE are compared with the rest of it.
        after: Option<PathBuf>,
        /// Binary AFTER was recorded from, when it is another build: functions are then paired by the
        /// symbol names one function holds in each build, and the hottest left by their code (heuristic).
        #[arg(long)]
        other: Option<PathBuf>,
        /// Number of rows to print, at most 128.
        #[arg(long, default_value_t = 30)]
        top: usize,
        /// Print the comparison as JSON.
        #[arg(long)]
        json: bool,
        /// What a row aggregates.
        #[arg(long, value_enum, default_value_t = DiffGroup::Function)]
        by: DiffGroup,
        /// Omit rows whose share changed by fewer percentage points than this.
        #[arg(long, default_value = "0", value_parser = parse_delta)]
        min_delta: f64,
        /// Leave out the samples a frame of which matches, on both sides (repeatable).
        #[arg(long = "exclude", value_name = "PATTERN")]
        exclude: Vec<String>,
        #[command(flatten)]
        time: TimeArgs,
        /// Compare with the samples of BEFORE from this time on its clock, instead of all of them (or the rest of
        /// the one recording).
        #[arg(long, value_parser = super::time_range::parse_seconds)]
        before_from: Option<u64>,
        /// Compare with the samples of BEFORE before this time on its clock.
        #[arg(long, value_parser = super::time_range::parse_seconds)]
        before_to: Option<u64>,
        /// The windows of BEFORE, on its clock: a list (FROM TO LABEL) or its log read with
        /// --log-pattern. With --windows-after, the two recordings are compared over the windows whose
        /// labels both have (the same blocks of one workload), each side over its own.
        #[arg(long, requires_all = ["after", "windows_after"], conflicts_with_all = ["from", "to", "time_from", "time_to", "windows", "before_from", "before_to"])]
        windows_before: Option<PathBuf>,
        /// The windows of AFTER, on its clock, read like --windows-before.
        #[arg(long, requires = "windows_before")]
        windows_after: Option<PathBuf>,
    },
    /// Convert perf.data or perf-script text to a .xprof recording.
    Import {
        /// `perf.data` file or `perf script` text.
        input: PathBuf,
        /// Path of the new `.xprof` recording.
        #[arg(long)]
        out: PathBuf,
        /// Runtime address of the lowest image virtual address, when no maps are given.
        #[arg(long)]
        base: Option<String>,
        /// Saved `/proc/PID/maps` of the recorded process.
        #[arg(long)]
        maps: Option<PathBuf>,
        /// Executable path as it appears in the maps or perf MMAP records.
        #[arg(long)]
        target_path: Option<PathBuf>,
        /// Process ID to select from the recording: every thread of it.
        #[arg(long)]
        pid: Option<u32>,
        /// Keep only this thread of the process (repeatable); all threads by default.
        #[arg(long = "tid")]
        tids: Vec<u32>,
        #[command(flatten)]
        cut: super::import_cut::CutArgs,
    },
}
