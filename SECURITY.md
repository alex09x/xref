# Security policy

## Supported versions

Fixes go into the latest release. Older releases are not patched, so update before you report.

## Reporting a vulnerability

Email <alex@prod.codes> and put "xref security" in the subject. Please keep the details out of
public issues, discussions and pull requests until a fixed release is out.

Include the output of `xref --version`, your operating system, the command you ran and what an
attacker gains from it. A small file that shows the problem helps most. If the binary is not
yours to share, describe it in the first email and do not attach it.

The advisory credits you unless you ask it not to.

## What counts

xref reads files that may be hostile. Reports about these are especially useful:

- a crafted input that makes xref write outside the output directory you gave it, or run code
  from the file (`xref run` interprets one function and never executes the input binary);
- an `xref mcp` client that reads a file other than the one the server was started with, or
  reaches a live process without `--allow-live-pid`;
- another user of the machine reading what xref keeps in its cache directory, which can be
  decrypted code, or making xref use an entry they wrote;
- the installers accepting an archive that does not match its published SHA-256 sum;
- a small input that exhausts memory or hangs `xref mcp`.

Wrong output with no effect on security is an ordinary bug and belongs in the
[bug report form](https://github.com/alex09x/xref/issues/new/choose). If you are not sure which
one it is, email first.
