/*
 * XRef — serde type shapes: names placed by the field identifier and by presence
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{Keys, Positions};
use crate::schema::model::{Confidence, Type};

/// The names the field identifier places, with those presence pins where it places none.
pub(super) fn with_pinned(
    built: &mut Type,
    mut placed: Vec<Option<String>>,
    pinned: &[Option<String>],
) -> Vec<Option<String>> {
    for (at, name) in pinned.iter().enumerate() {
        let Some(name) = name else { continue };
        match &placed[at] {
            None if !placed.contains(&Some(name.clone())) => placed[at] = Some(name.clone()),
            Some(there) if there == name => {}
            _ => built.doubt(
                Confidence::Inferred,
                format!("presence puts {name} at {at}, which the field identifier does not: left where the identifier puts it"),
            ),
        }
    }
    placed
}

/// The names placed at the index the field identifier gives them.
pub(super) fn identified(keys: &Keys, count: usize) -> Vec<Option<String>> {
    let mut placed = vec![None; count];
    for (name, at) in keys.names.iter().zip(&keys.at) {
        if let Some(slot) = at.and_then(|at| placed.get_mut(at)) {
            *slot = Some(name.clone());
        }
    }
    placed
}

/// The one way presence pins names to positions: a position that defaults holds a name that
/// defaults, so when the counts leave one choice on either side, it is that one.
pub(super) fn pinned(keys: &Keys, positions: &Positions) -> Vec<Option<String>> {
    let mut placed = vec![None; positions.count];
    let strict: Vec<&String> = keys.names.iter().filter(|name| keys.required.contains(*name)).collect();
    if !keys.complete || !positions.known || strict.len() != positions.required.len() {
        return placed;
    }
    let lenient: Vec<&String> = keys.names.iter().filter(|name| !keys.required.contains(*name)).collect();
    let defaults: Vec<usize> = (0..positions.count).filter(|at| !positions.required.contains(at)).collect();
    if let ([name], [at]) = (strict.as_slice(), positions.required.iter().collect::<Vec<_>>().as_slice()) {
        placed[**at] = Some((*name).clone());
    }
    if let ([name], [at]) = (lenient.as_slice(), defaults.as_slice()) {
        placed[*at] = Some((*name).clone());
    }
    placed
}
