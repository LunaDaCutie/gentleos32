// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/mod.rs - The apps of GentleOS/32 (was apps/ in C)
//
// Each app is a static named app_<name>, which gui/main.c lists for the
// launcher. Its init function opens the window and its state.

#![allow(non_upper_case_globals)]

pub mod about;
pub mod blackjack;
pub mod calc;
pub mod calendar;
pub mod card;
pub mod clock;
pub mod demos;
pub mod files;
pub mod fonts;
pub mod freecell;
pub mod game2048;
pub mod keys;
pub mod klondike;
pub mod launcher;
pub mod life;
pub mod logview;
pub mod mahjong;
pub mod mines;
pub mod notepad;
pub mod pairs;
pub mod paint;
pub mod pictures;
pub mod player;
pub mod pong;
pub mod racer;
pub mod settings;
pub mod shade;
pub mod sheet;
pub mod installer;
pub mod slides;
pub mod snake;
pub mod sounds;
pub mod sudoku;
pub mod tetris;
pub mod write;
pub mod wallpaper;
