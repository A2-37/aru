//! Which pinned windows on a Mac need their copy shown (mirror.rs), worked
//! out from the list of windows on screen.

use super::geom::Rect;

/// A window on screen, from the front backwards.
#[derive(Clone, Debug)]
pub struct Seen {
    pub number: u32,
    pub pid: i32,
    /// 0 for ordinary windows; menus, the Dock and floating panels are higher.
    pub layer: i64,
    pub visible: bool,
    pub titled: bool,
    pub rect: Rect,
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    // Neighbours side by side can share an edge.
    let across = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let down = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    across > 2 && down > 2
}

/// Where the copy of a window belongs: over it, when something is in front.
/// None while it's in full view, or not on screen at all.
pub fn needed(stack: &[Seen], number: u32) -> Option<Rect> {
    let at = stack.iter().position(|w| w.number == number)?;
    let pinned = &stack[at];
    // The app's own sheets and pop-overs have no title: they belong on top. And
    // on a captured window macOS puts a small window of its own, its sharing sign.
    let covers = |w: &Seen| w.layer == 0 && w.visible && w.rect.w >= 60 && w.rect.h >= 40 && (w.titled || w.pid != pinned.pid) && overlap(&w.rect, &pinned.rect);
    stack[..at].iter().any(covers).then_some(pinned.rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(number: u32, pid: i32, x: i32) -> Seen {
        Seen { number, pid, layer: 0, visible: true, titled: true, rect: Rect { x, y: 0, w: 100, h: 100 } }
    }

    #[test]
    fn only_a_covered_window_needs_its_copy() {
        let pinned = win(1, 10, 0);
        let here = Some(pinned.rect);
        assert_eq!(needed(&[win(2, 20, 50), pinned.clone()], 1), here);
        assert_eq!(needed(&[pinned.clone(), win(2, 20, 50)], 1), None, "it's in front");
        assert_eq!(needed(&[win(2, 20, 99), pinned.clone()], 1), None, "side by side");
        assert_eq!(needed(&[win(2, 20, 50)], 1), None, "minimised or on another Space");
        assert_eq!(needed(&[win(3, 10, 20), pinned.clone()], 1), here, "another window of the same app");
        for not in [Seen { layer: 25, ..win(2, 20, 0) }, Seen { visible: false, ..win(2, 20, 0) }, Seen { rect: Rect { x: 8, y: 4, w: 52, h: 20 }, ..win(2, 10, 0) }, Seen { titled: false, ..win(2, 10, 0) }] {
            assert_eq!(needed(&[not.clone(), pinned.clone()], 1), None, "{not:?}");
        }
    }
}
