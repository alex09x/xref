# XRef - terminal demo "ripgrep", recorded with vhs (charmbracelet); setup.sh prepares /tmp/xref-demo
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# A 6.6 MB stripped static ripgrep in milliseconds: what is inside, where a message is used, and who calls that function.
Output xref-ripgrep.gif
Require xref
Set Shell bash
Set FontSize 16
Set Width 1400
Set Height 600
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
Type "xref -b rg stats" Enter
Wait+Screen /source files/
Sleep 1.2s
Type "xref -b rg refs 'regex parse error'" Enter
Wait+Screen /4 hits/
Sleep 1.2s
Type "xref -b rg callers 0x3bea30" Enter
Wait+Screen /address taken/
Sleep 3s
Screenshot xref-ripgrep.png
Sleep 1s
