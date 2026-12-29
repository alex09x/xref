# xref stat diff

Compare runs of [`live stat --json`](live-stat.md): the change of each counter
between two runs, or between the means of two sides when each side has several
runs, with the spread of the runs on each side. Two builds can then be compared
on instructions or cache misses, and the spread says whether a change is larger
than the difference between runs of one build. It reads the JSON files only and
needs no `--bin`.

## Usage

<!-- xref:usage stat diff -->
```text
xref stat diff [OPTIONS] <RUN>... [-- <B_RUN>...]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options stat diff -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<RUN>...` | Two runs (A B), or the runs of side A when side B follows `--`. |  |
| `[B_RUN]...` | The runs of side B. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--json` | Print the comparison as JSON. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

### Two sides of three runs

`a1.json` to `a3.json` and `b1.json` to `b3.json` are six one-second runs of
`xref live stat --pid PID -e instructions,cycles,branch-misses --json` on the
same ripgrep process, the one of the other examples filtering an endless stream
of lines. Nothing changed between the sides, and the output says so: each
change is within the spread of the runs, and the ranges overlap.

<!-- xref:run max=20 -->
```console
$ xref stat diff a1.json a2.json a3.json -- b1.json b2.json b3.json
```

```text output
stat diff: A 3 runs, B 3 runs
event                         A mean              B mean     change   spread A   spread B  ranges
instructions           6,510,344,314       6,605,904,281    +1.468%     3.858%     2.350%  overlap
cycles                 2,809,370,220       2,807,261,134    -0.075%     0.792%     2.149%  overlap
branch-misses              8,673,575           8,799,629    +1.453%     3.593%     2.474%  overlap
```
<!-- /xref -->

## Reading the output

- `A mean` and `B mean` are the means of each side's totals (all threads of a
  run); `change` is B against A in percent.
- `spread` is the range of a side's runs, max minus min, over its mean; one run
  on a side has none (`n/a`).
- `ranges` is `separate` when every run of one side is below every run of the
  other, so the change is not the difference between runs of one side;
  `overlap` when the ranges meet; `single run` when a side has one run.
- A multiplexed counter is compared by its scaled estimate, and a warning names
  the run. Runs that differ in scope (`--pid` or `--tid`) or in counting the
  kernel are compared too, with a warning.
- `--json` prints the comparison with each side's runs, mean, min, max and
  spread.

## Limits

- Totals are compared, not threads: thread IDs differ from run to run.
- A counter missing from some run is left out, with a warning.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.19 (the remapped Linux x86-64 release build of 4d7c2486, made with the flags of scripts/package-release.sh) on Linux x86-64. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
