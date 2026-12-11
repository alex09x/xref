# XRef - terminal demo "string-to-code", recorded with vhs (charmbracelet); setup.sh prepares /tmp/xref-demo
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# From a string to the code that uses it, in a stripped Rust binary: refs, then that part of the function as pseudo-C.
Output xref-string-to-code.gif
Require xref
Set Shell bash
Set FontSize 16
Set Width 1400
Set Height 920
Set Padding 24
Set Theme "Catppuccin Mocha"
Set TypingSpeed 45ms
Set WaitTimeout 60s

Hide
Type "cd /tmp/xref-demo; export PS1='\W $ ' BASH_SILENCE_DEPRECATION_WARNING=1; clear" Enter
Sleep 1s
Show

Type "xref -V" Enter
Wait+Screen /xref 0\.[0-9]+\.[0-9]+/
Sleep 700ms
Type "xref -b xref.stripped refs 'no .eh_frame section'" Enter
Wait+Screen /1 hits/
Sleep 1.2s
Type "xref -b xref.stripped c 0x9f520 --from 0xa0cb0 --to 0xa0d20" Enter
Wait+Screen /truncated at 0xa0d20/
Sleep 3s
Screenshot xref-string-to-code.png
Sleep 1s
