//! The project file: our rules in KiCad's words, so that its own check asks the
//! same of the board.

use nihilo_ir::*;
use serde_json::{Value, json};

/// What KiCad may complain about. What our rules do not ask for is a warning or,
/// where it concerns KiCad's libraries, nothing at all.
const SEVERITIES: &[(&str, &str)] = &[
    ("annular_width", "error"),
    ("clearance", "error"),
    ("connection_width", "error"),
    ("copper_edge_clearance", "error"),
    ("copper_sliver", "warning"),
    ("courtyards_overlap", "error"),
    ("diff_pair_gap_out_of_range", "error"),
    ("diff_pair_uncoupled_length_too_long", "error"),
    ("drill_out_of_range", "error"),
    ("duplicate_footprints", "warning"),
    ("extra_footprint", "warning"),
    ("footprint", "error"),
    ("footprint_type_mismatch", "ignore"),
    ("hole_clearance", "error"),
    ("hole_near_hole", "error"),
    ("invalid_outline", "error"),
    ("isolated_copper", "error"),
    ("item_on_disabled_layer", "error"),
    ("items_not_allowed", "error"),
    ("length_out_of_range", "error"),
    ("lib_footprint_issues", "ignore"),
    ("lib_footprint_mismatch", "ignore"),
    ("malformed_courtyard", "error"),
    ("microvia_drill_out_of_range", "error"),
    ("missing_courtyard", "ignore"),
    ("missing_footprint", "warning"),
    ("net_conflict", "warning"),
    ("npth_inside_courtyard", "ignore"),
    ("padstack", "error"),
    ("pth_inside_courtyard", "ignore"),
    ("shorting_items", "error"),
    ("silk_edge_clearance", "error"),
    ("silk_over_copper", "error"),
    ("silk_overlap", "warning"),
    ("skew_out_of_range", "error"),
    ("solder_mask_bridge", "error"),
    ("starved_thermal", "warning"),
    ("text_height", "error"),
    ("text_thickness", "error"),
    ("through_hole_pad_without_hole", "error"),
    ("too_many_vias", "error"),
    ("track_dangling", "warning"),
    ("track_width", "error"),
    ("tracks_crossing", "error"),
    ("unconnected_items", "error"),
    ("unresolved_variable", "error"),
    ("via_dangling", "warning"),
    ("zones_intersect", "error"),
];

/// Half of what a neck may lack. Areas are drawn with corners instead of arcs, and
/// that much comes and goes.
pub const NECK_MM: f64 = 0.002;

/// Web of solder mask that the factory still makes in this colour.
pub fn mask_web_mm(color: &str) -> f64 {
    if matches!(color, "white" | "black") { 0.13 } else { 0.1 }
}

pub fn project(d: &Design, file: &str) -> Value {
    let r = &d.board.rules;
    let severities: serde_json::Map<String, Value> = SEVERITIES.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    let class = |name: &str, width: f64| {
        json!({
            "bus_width": 12, "clearance": r.clearance_mm, "diff_pair_gap": 0.25, "diff_pair_via_gap": 0.25, "diff_pair_width": 0.2,
            "line_style": 0, "microvia_diameter": 0.3, "microvia_drill": 0.1, "name": name,
            "pcb_color": "rgba(0, 0, 0, 0.000)", "schematic_color": "rgba(0, 0, 0, 0.000)",
            "track_width": width, "via_diameter": r.via_mm, "via_drill": r.via_drill_mm, "wire_width": 6
        })
    };
    let supplies = d.nets.iter().filter(|n| n.kind == NetKind::Power);
    let supplies: Vec<Value> = supplies.map(|n| json!({ "netclass": "Supply", "pattern": n.name })).collect();
    json!({
        "board": {
            "design_settings": {
                "defaults": {
                    "board_outline_line_width": 0.15,
                    "copper_line_width": r.track_mm,
                    "courtyard_line_width": 0.05,
                    "fab_line_width": 0.1,
                    "silk_line_width": r.silk_width_mm,
                    "silk_text_size_h": r.silk_text_mm,
                    "silk_text_size_v": r.silk_text_mm,
                    "silk_text_thickness": r.silk_width_mm,
                    "zones": { "min_clearance": r.clearance_mm }
                },
                "drc_exclusions": [],
                "meta": { "version": 2 },
                "rule_severities": severities,
                "rules": {
                    "max_error": 0.005,
                    "min_clearance": r.clearance_mm,
                    "min_connection": r.track_mm - 2.0 * NECK_MM,
                    "min_copper_edge_clearance": r.edge_mm,
                    "min_hole_clearance": r.hole_clearance_mm,
                    "min_hole_to_hole": r.hole_to_hole_mm,
                    "min_microvia_diameter": 0.2,
                    "min_microvia_drill": 0.1,
                    "min_resolved_spokes": 1,
                    "min_silk_clearance": 0.0,
                    "min_text_height": r.silk_text_mm,
                    "min_text_thickness": r.silk_width_mm,
                    "min_through_hole_diameter": r.via_drill_mm,
                    "min_track_width": r.track_mm,
                    "min_via_annular_width": (r.via_mm - r.via_drill_mm) / 2.0,
                    "min_via_diameter": r.via_mm,
                    "solder_mask_to_copper_clearance": 0.0,
                    "use_height_for_length_calcs": true
                },
                "track_widths": [0.0, r.track_mm, r.power_track_mm],
                "via_dimensions": [{ "diameter": 0.0, "drill": 0.0 }, { "diameter": r.via_mm, "drill": r.via_drill_mm }]
            }
        },
        "boards": [],
        "libraries": { "pinned_footprint_libs": [], "pinned_symbol_libs": [] },
        "meta": { "filename": file, "version": 1 },
        "net_settings": {
            "classes": [class("Default", r.track_mm), class("Supply", r.power_track_mm)],
            "meta": { "version": 3 },
            "net_colors": null,
            "netclass_assignments": null,
            "netclass_patterns": supplies
        },
        "pcbnew": { "page_layout_descr_file": "" },
        "sheets": [],
        "text_variables": {}
    })
}
