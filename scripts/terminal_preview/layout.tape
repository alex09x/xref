# XRef - terminal demo "layout", recorded with vhs (charmbracelet); setup.sh prepares /tmp/xref-demo
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# The fields a function reads and writes through a pointer argument, with its callees, and the functions that call it.
Output xref-layout.gif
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
Type "xref -b xref.stripped layout 0xa2270 --reg rsi --callees" Enter
Wait+Screen /5 fields/
Sleep 1.2s
Type "xref -b xref.stripped callers 0xa2270" Enter
Wait+Screen /address taken/
Sleep 3s
Screenshot xref-layout.png
Sleep 1s
