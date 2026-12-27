//! How the window hopper names a Mac window between listing it and bringing it
//! forward. Its place in the list isn't enough: another can close meanwhile.

/// "pid:number:place:title". The number is the window server's own, or 0.
pub fn write(pid: i32, number: u32, place: usize, title: &str) -> String {
    format!("{pid}:{number}:{place}:{title}")
}

pub fn pid(id: &str) -> Option<i32> {
    id.split(':').next()?.parse().ok()
}

/// Which of the app's `open` windows (number, title) it is now.
pub fn find(id: &str, open: &[(u32, String)]) -> Option<usize> {
    let mut parts = id.splitn(4, ':').skip(1);
    let number: u32 = parts.next()?.parse().ok()?;
    let place: usize = parts.next()?.parse().ok()?;
    let title = parts.next()?;
    if number != 0 {
        return open.iter().position(|w| w.0 == number);
    }
    // Without a number: in the same place with the same title, or the only
    // one with it.
    let named = |w: &(u32, String)| w.1 == title;
    if open.get(place).is_some_and(named) {
        return Some(place);
    }
    let mut all = (0..open.len()).filter(|i| named(&open[*i]));
    all.next().filter(|_| all.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_same_window_after_another_closed() {
        let w = |n: u32, t: &str| (n, t.to_string());
        let b = write(12, 71, 1, "B: notes");
        assert_eq!(pid(&b), Some(12));
        assert_eq!(find(&b, &[w(71, "B, renamed"), w(72, "C")]), Some(0));
        assert_eq!(find(&b, &[w(72, "C"), w(73, "B: notes")]), None, "it has closed");
        let b = write(12, 0, 1, "B: notes");
        assert_eq!(find(&b, &[w(0, "B: notes"), w(0, "C")]), Some(0));
        assert_eq!(find(&b, &[w(0, "A"), w(0, "C")]), None);
    }
}
