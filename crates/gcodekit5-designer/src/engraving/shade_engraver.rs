//! Shade engraving: scan-line fill G-code for closed boundaries.
//!
//! The boundary is flattened to rings and filled with parallel scan lines spaced
//! `25.4 / PPI` mm apart. Spans between ring crossings are paired with the even-odd
//! rule, so holes stay empty. The laser uses one constant power for the whole fill.
//!
//! Depends on [`crate::model::DesignShade`].

use crate::model::{DesignShade, DesignerShape};

/// Maximum distance between the flattened polyline and the true curve, in mm.
const FLATTEN_TOLERANCE_MM: f32 = 0.01;

/// A closed polygon ring as `(x, y)` points in design space.
pub(super) type Ring = Vec<(f64, f64)>;

/// Flattens the shade boundary into rings, applying its render-time rotation.
fn boundary_rings(shade: &DesignShade) -> Vec<Ring> {
    use lyon::path::iterator::PathIterator;

    let (x1, y1, x2, y2) = shade.boundary.bounds();
    let (cx, cy) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
    let (sin, cos) = shade.boundary.rotation.to_radians().sin_cos();
    let place = |x: f32, y: f32| {
        let (dx, dy) = (x as f64 - cx, y as f64 - cy);
        (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
    };

    let mut rings: Vec<Ring> = Vec::new();
    for event in shade
        .boundary
        .render()
        .iter()
        .flattened(FLATTEN_TOLERANCE_MM)
    {
        match event {
            lyon::path::Event::Begin { at } => rings.push(vec![place(at.x, at.y)]),
            lyon::path::Event::Line { to, .. } => {
                if let Some(ring) = rings.last_mut() {
                    ring.push(place(to.x, to.y));
                }
            }
            _ => {}
        }
    }
    rings.retain(|ring| ring.len() >= 3);
    rings
}

/// Returns the sorted even-odd fill spans `(start, end)` along the scan axis at
/// scan coordinate `across`. Points are `(along, across)` pairs.
pub(super) fn scan_spans(rings: &[Ring], across: f64) -> Vec<(f64, f64)> {
    let mut crossings: Vec<f64> = Vec::new();
    for ring in rings {
        for (i, &(a0, b0)) in ring.iter().enumerate() {
            let (a1, b1) = ring[(i + 1) % ring.len()];
            // Half-open interval so a vertex on the scan line counts once.
            if (b0 <= across) != (b1 <= across) {
                let t = (across - b0) / (b1 - b0);
                crossings.push(a0 + t * (a1 - a0));
            }
        }
    }
    crossings.sort_by(f64::total_cmp);
    crossings
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .filter(|(start, end)| end - start > 1e-6)
        .collect()
}

/// Generates the G-code that engraves `shade` as a filled area.
///
/// # Arguments
/// * `shade` - the shade to engrave; its boundary may have holes and a rotation.
///
/// # Returns
/// G-code lines (without header or footer). Lines are spaced `25.4 / ppi` mm and
/// alternate direction; each span is a rapid to its start plus one `G1` burn move. A shade without area yields only a comment.
pub fn generate_shade_gcode(shade: &DesignShade) -> String {
    let vertical = shade.scan_direction == "vertical";
    // Work in (along, across) space; vertical scans swap the axes back on output.
    let rings: Vec<Ring> = boundary_rings(shade)
        .into_iter()
        .map(|ring| {
            ring.into_iter()
                .map(|(x, y)| if vertical { (y, x) } else { (x, y) })
                .collect()
        })
        .collect();

    let mut gcode = String::new();
    gcode.push_str("; GcodeKit5 Shade Engraving\n");
    gcode.push_str(&format!("; Feed Rate: {} \n", shade.feed_rate));
    gcode.push_str(&format!("; Power: {}% \n", shade.power_percent));
    gcode.push_str(&format!("; Resolution: {} PPI\n", shade.ppi));

    let (min_across, max_across) = rings
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(_, b)| {
            (lo.min(b), hi.max(b))
        });
    if rings.is_empty() || shade.ppi <= 0.0 || max_across <= min_across {
        gcode.push_str("; No content to engrave\n");
        return gcode;
    }

    let spacing = 25.4 / shade.ppi;
    let power = (shade.power_percent * 10.0).round().clamp(0.0, 1000.0) as u32;
    let along_word = if vertical { 'Y' } else { 'X' };
    let across_word = if vertical { 'X' } else { 'Y' };

    let mut forward = true;
    let mut first_line = true;
    let line_count = ((max_across - min_across) / spacing).floor() as usize;
    for i in 0..=line_count {
        // Centre the lines in the area so both edges get the same margin.
        let across = min_across + (i as f64 + 0.5) * spacing;
        if across > max_across {
            break;
        }
        let mut spans = scan_spans(&rings, across);
        if spans.is_empty() {
            continue;
        }
        if !forward {
            spans.reverse();
        }

        if first_line {
            gcode.push_str(&format!(
                "G0 {across_word}{across:.3} F{:.0}\n",
                shade.travel_rate
            ));
            first_line = false;
        } else {
            gcode.push_str(&format!("G0 {across_word}{across:.3}\n"));
        }
        // Every span starts with a rapid so gaps (holes) are never drawn as burn moves.
        for &(start, end) in &spans {
            let (from, to) = if forward { (start, end) } else { (end, start) };
            gcode.push_str(&format!("G0 {along_word}{from:.3}\n"));
            gcode.push_str(&format!(
                "G1 {along_word}{to:.3} S{power} F{:.0} M4\n",
                shade.feed_rate
            ));
        }
        forward = !forward;
    }
    gcode.push_str("M5\n");
    gcode
}
