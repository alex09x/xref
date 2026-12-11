# XRef - the terminal preview (docs/terminal/xref-refs-c.png and .gif), recorded with vhs
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Run `vhs xref.tape` in a directory that holds xref.stripped, the home page's target (sha256
# 3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d, see docs/index.html), with the
# xref release on PATH. The 2026-12-11 recording used xref 0.13.5 (aarch64-apple-darwin).
Output xref-refs-c.gif
Set Shell "bash"
Set FontSize 18
Set Width 1400
Set Height 990
Set Padding 28
Set Theme "Catppuccin Mocha"
Set TypingSpeed 35ms
Hide
Type "export PS1='$ ' BASH_SILENCE_DEPRECATION_WARNING=1; clear"
Enter
Sleep 300ms
Show
Sleep 400ms
Type "xref -b xref.stripped refs 'no .eh_frame section'"
Sleep 300ms
Enter
Sleep 1800ms
Type "xref -b xref.stripped c 0x9f520 --from 0xa0cb0 --to 0xa0d20"
Sleep 300ms
Enter
Sleep 3s
Screenshot xref-refs-c.png
Sleep 1500ms
