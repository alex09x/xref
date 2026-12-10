/*
 * XRef — tests of `profile import` keeping only the samples within time windows, and its limit
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::cli::{DiffGroup, GroupBy, ProfileCommand, TimeArgs};
use super::codec::ProfileReader;
use super::import_cut::{CutArgs, MAX_SAMPLES};
use super::types::Record;
use std::path::Path;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
/// The spans on the recording clock a header says an import kept.
type Spans = Option<Vec<(u64, u64)>>;

/// `perf script` text of a program's MMAP2 and four samples of two threads, 10 µs apart from
/// 10.000020 s.
const TEXT: &str = "\
mtbin  100/100  10.000010: PERF_RECORD_MMAP2 100/100: [0x5000(0x1000) @ 0x1000 fc:00 7 9]: r-xp /srv/app/mtbin\n\
mtbin  100/100  10.000020: \n\t5010 serial_step (/srv/app/mtbin)\n\n\
mtbin  100/101  10.000030: \n\t5020 worker_step (/srv/app/mtbin)\n\n\
mtbin  100/100  10.000040: \n\t5010 serial_step (/srv/app/mtbin)\n\n\
mtbin  100/101  10.000050: \n\t5020 worker_step (/srv/app/mtbin)\n\n";

/// Two functions, at 0x1000..0x1018 and 0x1018..0x1030, mapped at 0x5000.
fn image() -> crate::image::Image {
    let mut image = crate::image::Image {
        segments: vec![crate::image::Segment { va: 0x1000, offset: 0x1000, size: 0x1000 }],
        functions: vec![0x1000..0x1018, 0x1018..0x1030],
        data: vec![0x90; 0x2000],
        ..crate::image::Image::default()
    };
    image.metadata.load_segments.push(crate::image_format::LoadSegment {
        va: 0x1000,
        file_offset: 0x1000,
        file_size: 0x1000,
        mem_size: 0x1000,
        executable: true,
        writable: false,
    });
    image
}

struct Fixture {
    dir: tempfile::TempDir,
    image: crate::image::Image,
}

impl Fixture {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("script.txt"), TEXT)?;
        Ok(Self { dir, image: image() })
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }

    fn run(&self, command: ProfileCommand) -> Result<String> {
        let mut output = Vec::new();
        super::offline_cli::run(&self.image, &self.path("mtbin"), command, &mut output)?;
        Ok(String::from_utf8(output)?)
    }

    /// Import the text into `name`, keeping what `cut` says.
    fn import(&self, name: &str, cut: CutArgs) -> Result<String> {
        self.run(ProfileCommand::Import {
            input: self.path("script.txt"),
            out: self.path(name),
            base: None,
            maps: None,
            target_path: None,
            pid: Some(100),
            tids: Vec::new(),
            cut,
        })
    }
}

fn cut(from: u64, to: u64) -> CutArgs {
    CutArgs { time_from: Some(from), time_to: Some(to), max_samples: MAX_SAMPLES, ..CutArgs::default() }
}

/// The timestamps of the samples of a recording, and the spans its header says were kept.
fn samples(path: &Path) -> Result<(Vec<u64>, Spans)> {
    let mut reader = ProfileReader::new(std::fs::File::open(path)?)?;
    let mut times = Vec::new();
    while let Some(record) = reader.read_record()? {
        if let Record::Sample(sample) = record {
            times.push(sample.timestamp_ns);
        }
    }
    Ok((times, reader.header.kept_spans))
}

#[test]
fn keeps_only_the_samples_between_two_times() -> Result {
    let fixture = Fixture::new()?;
    let text = fixture.import("one.xprof", cut(10_000_025_000, 10_000_035_000))?;
    assert!(
        text.ends_with(": kept 1 sample within 1 time span on the recording clock; left out 3 outside them\n"),
        "{text}"
    );
    let (times, spans) = samples(&fixture.path("one.xprof"))?;
    assert_eq!(times, [10_000_030_000]);
    assert_eq!(spans, Some(vec![(10_000_025_000, 10_000_035_000)]));
    let report = fixture.run(ProfileCommand::Report {
        profile: fixture.path("one.xprof"),
        top: 30,
        by: GroupBy::Function,
        json: false,
        folded: None,
        within: Vec::new(),
        window: None,
        merge_windows: false,
        by_label: false,
        of: Vec::new(),
        exclude: Vec::new(),
        share: super::cli::Share::Remaining,
        sort: None,
        depth: 2,
        time: TimeArgs::default(),
    })?;
    assert!(report.contains("import_kept_only_the_samples_within_time_spans"), "{report}");
    // Windows the samples are all outside of: the error gives the samples' own span.
    let outside = fixture.import("none.xprof", cut(1_000_000_000, 2_000_000_000)).map_err(|error| error.to_string());
    let expected = "no samples of the process within the 1 time span asked for; its samples run from 10.000020 s to \
                    10.000050 s on the recording clock";
    assert!(outside.as_ref().is_err_and(|error| error == expected), "{outside:?}");
    assert!(!fixture.path("none.xprof").exists());
    Ok(())
}

#[test]
fn keeps_the_windows_of_a_list_widened_by_the_margin() -> Result {
    let fixture = Fixture::new()?;
    std::fs::write(fixture.path("windows.txt"), "10.000025 10.000035 a\n10.000045 10.000055 b\n")?;
    let listed = |margin| CutArgs {
        windows: Some(fixture.path("windows.txt")),
        margin: Some(margin),
        max_samples: MAX_SAMPLES,
        ..CutArgs::default()
    };
    fixture.import("narrow.xprof", listed(2_000))?;
    let (times, spans) = samples(&fixture.path("narrow.xprof"))?;
    assert_eq!(times, [10_000_030_000, 10_000_050_000]);
    assert_eq!(spans.map(|spans| spans.len()), Some(2));
    // A wider margin joins the two windows into one span.
    fixture.import("wide.xprof", listed(6_000))?;
    let (times, spans) = samples(&fixture.path("wide.xprof"))?;
    assert_eq!(times, [10_000_020_000, 10_000_030_000, 10_000_040_000, 10_000_050_000]);
    assert_eq!(spans, Some(vec![(10_000_019_000, 10_000_061_000)]));
    // The rest of the run in a comparison is then what of the spans lies outside the windows.
    let diff = fixture.run(ProfileCommand::Diff {
        before: fixture.path("narrow.xprof"),
        after: None,
        other: None,
        top: 30,
        json: false,
        by: DiffGroup::Function,
        min_delta: 0.0,
        exclude: Vec::new(),
        time: TimeArgs { time_from: Some(10_000_025_000), time_to: Some(10_000_035_000), ..TimeArgs::default() },
        before_from: None,
        before_to: None,
        windows_before: None,
        windows_after: None,
    })?;
    assert!(
        diff.contains(
            "before: rest of the run: only the samples within 2 time spans were imported; the rest is what of them \
             lies outside the windows"
        ),
        "{diff}"
    );
    Ok(())
}

#[test]
fn stops_at_the_sample_limit_and_names_the_ways_past_it() -> Result {
    let fixture = Fixture::new()?;
    let limited = CutArgs { max_samples: 3, ..CutArgs::default() };
    let refused = fixture.import("all.xprof", limited).map_err(|error| error.to_string());
    assert!(
        refused.as_ref().is_err_and(|error| error
            == "the recording has more than 3 samples to import: raise --max-samples, or keep only time windows with \
                --time-from/--time-to or --windows"),
        "{refused:?}"
    );
    let margin_alone = CutArgs { margin: Some(1), max_samples: MAX_SAMPLES, ..CutArgs::default() };
    assert!(fixture.import("margin.xprof", margin_alone).is_err_and(|error| error.to_string().contains("--margin")));
    Ok(())
}

#[test]
fn import_flags_parse_and_conflict() -> Result {
    #[derive(clap::Parser)]
    struct Offline {
        #[command(subcommand)]
        command: ProfileCommand,
    }
    use clap::Parser;
    let base = ["xref", "import", "perf.data", "--out", "run.xprof", "--pid", "7"];
    let parsed = Offline::try_parse_from(base.iter().chain(&["--windows", "w.txt", "--margin", "500ms"]))?;
    assert!(matches!(
        parsed.command,
        ProfileCommand::Import { cut: CutArgs { margin: Some(500_000_000), max_samples: MAX_SAMPLES, .. }, .. }
    ));
    let raised = Offline::try_parse_from(base.iter().chain(&["--max-samples", "40000000"]))?;
    assert!(matches!(raised.command, ProfileCommand::Import { cut: CutArgs { max_samples: 40_000_000, .. }, .. }));
    for refused in [
        &["--windows", "w.txt", "--time-from", "1"][..],
        &["--log-pattern", "a={start} b={end}"],
        &["--max-samples", "0"],
        &["--from", "1"],
    ] {
        assert!(Offline::try_parse_from(base.iter().chain(refused)).is_err(), "{refused:?}");
    }
    Ok(())
}
