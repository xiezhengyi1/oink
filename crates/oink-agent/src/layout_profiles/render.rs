//! One arrangement description for durable catalog content and ephemeral previews.
//! Conversion is pure: neither rendering nor validation publishes owner facts.
use super::{model, types::*};
use crate::api::{DeviceKey, Placement, ScreenKey};
use oink_display::layout::{Layout, OwnerLayoutPreferences};
use oink_foundation::{DeviceId, Point, Rect, Size};
use std::collections::{BTreeMap, BTreeSet};

pub type Owners = BTreeMap<DeviceId, OwnerLayoutPreferences>;

pub fn capture(layout: &Layout, owners: &Owners) -> ArrangementSnapshot {
    let mut snapshot = ArrangementSnapshot {
        placements: Vec::new(),
        disabled: Vec::new(),
        screen_shared: Vec::new(),
        native: Vec::new(),
        topology: layout.settings.clone(),
        active_profile_id: String::new(),
    };
    for id in layout.screens.iter().map(|s| s.id.device).collect::<BTreeSet<_>>() {
        let device = DeviceKey(id);
        let Some(placement) = Placement::from_layout(layout, device) else {
            continue;
        };
        snapshot.placements.push(placement);
        let owner = owners.get(&id).cloned().unwrap_or_default();
        snapshot.screen_shared.push(DeviceSharing {
            device,
            shared: if layout
                .screens
                .iter()
                .any(|s| s.id.device == id && s.device_visibility_known)
            {
                !layout.screens.iter().any(|s| s.id.device == id && s.device_hidden)
            } else {
                owner.screen_shared
            },
        });
        let screens = layout.screens.iter().filter(|s| s.id.device == id).collect::<Vec<_>>();
        let primary = screens.iter().find(|s| s.primary).unwrap_or(&screens[0]);
        snapshot.native.push(NativeState {
            device,
            token: String::new(),
            primary: ScreenKey::from(&primary.id),
            screens: screens
                .iter()
                .map(|s| NativeScreen {
                    screen: ScreenKey::from(&s.id),
                    origin: Point::new(s.local.x, s.local.y),
                    size: Size::new(s.local.w, s.local.h),
                })
                .collect(),
        });
        snapshot.disabled.extend(screens.into_iter().map(|s| Disabled {
            screen: ScreenKey::from(&s.id),
            disabled: if s.screen_visibility_known {
                s.screen_hidden
            } else {
                !owner.screens.get(&s.id.display).is_none_or(|p| p.enabled)
            },
        }));
    }
    model::canonicalize(&mut snapshot);
    snapshot
}

/// Both the live arrangement and a preview reach the projection renderer here.
/// A preview can reposition native origins, but cannot invent a display or mode.
pub fn render(snapshot: &ArrangementSnapshot, base: &Layout, owners: &Owners) -> Result<(Layout, Owners)> {
    model::validate_snapshot(snapshot)?;
    let invalid = || ProfileError::new(ErrorCode::InvalidGeometry, "Stale or invalid arrangement preview");
    let live = capture(base, owners);
    if snapshot.native.len() != live.native.len() {
        return Err(invalid());
    }
    for n in &snapshot.native {
        let current = live.native.iter().find(|c| c.device == n.device).ok_or_else(invalid)?;
        if n.primary != current.primary
            || n.screens.len() != current.screens.len()
            || n.screens
                .iter()
                .any(|s| !current.screens.iter().any(|c| c.screen == s.screen && c.size == s.size))
        {
            return Err(invalid());
        }
        if !model::same_native(n, current) {
            oink_display::arrangement::validate_rectangles(&model::native_rects(n)).map_err(|_| invalid())?;
        }
    }
    let mut layout = base.clone();
    let owners = owners.clone();
    layout.settings = snapshot.topology.clone();
    for n in &snapshot.native {
        let p = snapshot
            .placements
            .iter()
            .find(|p| p.device == n.device)
            .ok_or_else(invalid)?;
        for native in &n.screens {
            let s = layout
                .screens
                .iter_mut()
                .find(|s| ScreenKey::from(&s.id) == native.screen)
                .ok_or_else(invalid)?;
            s.device_hidden = !model::screen_shared(snapshot, n.device);
            s.device_visibility_known = true;
            s.screen_hidden = snapshot
                .disabled
                .iter()
                .find(|bit| bit.screen == native.screen)
                .ok_or_else(invalid)?
                .disabled;
            s.screen_visibility_known = true;
            s.local = Rect::new(native.origin.x, native.origin.y, native.size.w, native.size.h);
            s.rect = p.canvas_rect(&s.id.display, s.local);
            s.mapped = p.screen_overrides.iter().any(|entry| entry.display == s.id.display);
            // Visibility is global layout content. Leave owner preferences
            // unchanged; gains and other owner-only fields remain there.
        }
    }
    Ok((layout, owners))
}

pub fn valid_preview(snapshot: &ArrangementSnapshot) -> bool {
    model::validate_snapshot(snapshot).is_ok()
        && snapshot.placements.iter().all(|p| {
            snapshot
                .native
                .iter()
                .filter(|n| n.device == p.device)
                .flat_map(|n| &n.screens)
                .all(|s| {
                    let r = p.canvas_rect(&s.screen.display, Rect::new(s.origin.x, s.origin.y, s.size.w, s.size.h));
                    r.x.abs() <= 1_000_000.0 / 686.0
                        && r.y.abs() <= 1_000_000.0 / 686.0
                        && r.w <= 4000.0 / 686.0
                        && r.h <= 4000.0 / 686.0
                })
        })
}
