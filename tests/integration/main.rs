// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Consolidated integration test binary; standalone binaries (`ansi`, `notices`, `conpty`,
//! `editor_keyboard` and `showroom`) stay separate for CI and mutation selectors.

#[path = "../common/mod.rs"]
mod common;
mod element_support;
mod mermaid_support;
mod mermaid_tags;
#[path = "../common/tdf.rs"]
mod tdf_fixture;

#[cfg(feature = "cli")]
mod cli_support;
#[cfg(feature = "cli")]
mod live;

mod binary_art;
mod boxes;
mod contracts;
mod drawing;
mod element_files;
mod elements;
mod flowchart_subgraph;
mod flowchart_text;
mod frame_ranges;
mod generator;
mod layers;
mod lettering;
mod mermaid_architecture;
mod mermaid_axis_labels;
mod mermaid_block;
mod mermaid_block_routes;
mod mermaid_characters;
mod mermaid_charts;
mod mermaid_charts_edges;
mod mermaid_charts_refused;
mod mermaid_diagrams;
mod mermaid_front_matter;
mod mermaid_gantt;
mod mermaid_git_graph;
mod mermaid_journey;
mod mermaid_labels;
mod mermaid_layout;
mod mermaid_mindmap;
mod mermaid_narrow_width;
mod mermaid_node_metadata;
mod mermaid_node_metadata_refused;
mod mermaid_pie;
mod mermaid_timeline;
mod model;
mod motion;
mod palette;
mod readme;
mod rexpaint;
mod scenes;
mod sequence;
mod shapes;
mod state_composite;
mod thedraw;
mod video;

#[cfg(feature = "cli")]
mod claude_hook;
#[cfg(feature = "cli")]
mod cli;
#[cfg(feature = "cli")]
mod commands;
#[cfg(feature = "cli")]
mod mcp;
#[cfg(feature = "cli")]
mod mcp_live;
#[cfg(feature = "cli")]
mod mcp_live_admission;
#[cfg(feature = "cli")]
mod mermaid_budget;
#[cfg(feature = "cli")]
mod video_files;
