# Introduction

This guide is for people who change TOKSIM. The user manual (the README, in
English and Japanese, also shown in the program with F1) describes how to
operate the site; this book describes how the program is put together, how it
is tested and how a release is made.

The rule of thumb for every change: the plant model lives in `toksim-core`
and knows nothing about screens, sound or the network; everything a person sees
or hears lives in `toksim`. Every change keeps `cargo fmt`, clippy (pedantic,
warnings as errors), the test suite, the translation check and the coverage gate
green.
