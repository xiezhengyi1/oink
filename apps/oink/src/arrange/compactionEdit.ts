import type { ArrangementSnapshot } from '../api/layoutProfiles';
import type { Screen } from './geometry';
import { RENDER_SCALE } from './adapter';

/** Convert a uniform computer translation/resize to Placement changes. Native
 * geometry (including the result of a user's screen drag) stays untouched. */
export function snapshotFromScreens(before: ArrangementSnapshot, old: Screen[], next: Screen[], independently = false): ArrangementSnapshot {
    const placements = before.placements.map(p => {
        const n = before.native.find(n => n.device === p.device)!;
        const changed = next.some(s => s.device === p.device && old.some(o => o.id === s.id && (s.x !== o.x || s.y !== o.y || s.w !== o.w || s.h !== o.h)));
        if (!changed) return p;
        if (independently) {
            const first = old.find(screen => screen.device === p.device);
            const display = (id: string) => n.screens.find(s => `${s.screen.device}:${s.screen.display}` === id);
            const anchor = first && display(first.id);
            const target = first && next.find(s => s.id === first.id);
            if (!anchor || !target) return p;
            const scale = target.w / RENDER_SCALE / anchor.size.w;
            const origin = { x: target.x / RENDER_SCALE - anchor.origin.x * scale,
                y: target.y / RENDER_SCALE - anchor.origin.y * scale };
            const screen_overrides = next.filter(s => s.device === p.device).flatMap(s => {
                const native = display(s.id);
                if (!native) return [];
                const rect = { x: (s.x / RENDER_SCALE - origin.x) / scale, y: (s.y / RENDER_SCALE - origin.y) / scale,
                    w: s.w / RENDER_SCALE / scale, h: s.h / RENDER_SCALE / scale };
                const same = [rect.x - native.origin.x, rect.y - native.origin.y,
                    rect.w - native.size.w, rect.h - native.size.h].every(delta => Math.abs(delta * scale) <= 1e-9);
                return same ? [] : [{ display: native.screen.display, rect }];
            });
            return { ...p, origin, scale, screen_overrides };
        }
        const primary = n.screens.find(s => s.screen.display === n.primary.display)!;
        const primaryId = `${n.primary.device}:${n.primary.display}`;
        const from = old.find(s => s.id === primaryId), to = next.find(s => s.id === primaryId);
        if (!from || !to) return p;
        const scale = from.w === to.w ? p.scale : p.scale * to.w / from.w;
        const base = p.screen_overrides?.find(s => s.display === n.primary.display)?.rect ?? primary.origin;
        // Rebuild the native-zero anchor from the destination. Adding a large
        // displacement to the old origin loses the exact contacted edge again.
        const origin = {
            x: to.x === from.x && scale === p.scale ? p.origin.x : to.x / RENDER_SCALE - base.x * scale,
            y: to.y === from.y && scale === p.scale ? p.origin.y : to.y / RENDER_SCALE - base.y * scale,
        };
        return { ...p, origin, scale };
    });
    return { ...before, placements };
}
